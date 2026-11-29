#!/usr/bin/env node
// Post an HMAC-signed release-signing request to the private signer repository.
//
// The request is a single machine-readable comment.  The body is built from
// validated values only: the tag is checked with a fixed grammar before it is
// used anywhere, the release id comes from the GitHub API (not from the tag),
// and the payload is canonical JSON so the signer can verify byte-for-byte.
// Nothing here is interpolated into a shell.
//
// Run with `--dry-run` to print the comment body instead of posting it.

import { createHmac, randomBytes } from 'node:crypto'
import { pathToFileURL } from 'node:url'

const API_ROOT = 'https://api.github.com'
const TAG_PATTERN = /^v(?:0|[1-9]\d{0,8})\.(?:0|[1-9]\d{0,8})\.(?:0|[1-9]\d{0,8})(?:-[0-9A-Za-z]{1,32}(?:\.[0-9A-Za-z]{1,32}){0,8})?$/
const REPO_PATTERN = /^[A-Za-z0-9_.-]{1,39}\/[A-Za-z0-9_.-]{1,100}$/
const LABEL_PATTERN = /^[A-Za-z0-9 _.-]{1,50}$/
const MAX_RELEASE_ID = Number.MAX_SAFE_INTEGER

export function validateTag(tag) {
  if (typeof tag !== 'string' || !TAG_PATTERN.test(tag)) {
    throw new Error('release tag does not match the expected vMAJOR.MINOR.PATCH form')
  }
  return { tag, version: tag.slice(1) }
}

export function validateRepo(repo) {
  if (typeof repo !== 'string' || !REPO_PATTERN.test(repo)) throw new Error('repository name is not valid')
  return repo
}

export function buildPayload({ repo, releaseId, tag, version, channel, issuedAt, nonce }) {
  if (!Number.isSafeInteger(releaseId) || releaseId <= 0) throw new Error('release id is not valid')
  if (channel !== 'stable' && channel !== 'nightly') throw new Error('channel is not supported')
  // Keys are inserted in sorted order so JSON.stringify output is canonical.
  const payload = {
    channel,
    issued_at: issuedAt,
    nonce,
    release_id: releaseId,
    repo,
    schema: 1,
    tag,
    version,
  }
  const line = JSON.stringify(payload)
  const sorted = JSON.stringify(Object.fromEntries(Object.entries(payload).sort(([a], [b]) => (a < b ? -1 : 1))))
  if (line !== sorted) throw new Error('signing payload is not canonical')
  return line
}

export function signPayload(line, keyHex) {
  if (typeof keyHex !== 'string' || !/^[0-9a-f]{64,128}$/.test(keyHex)) {
    throw new Error('RELEASE_TRIGGER_HMAC_KEY must be a hex string of at least 32 bytes')
  }
  return createHmac('sha256', Buffer.from(keyHex, 'hex')).update(line, 'utf8').digest('hex')
}

export function renderComment({ repo, tag, releaseId, payloadLine, signature }) {
  const releaseUrl = `https://github.com/${repo}/releases/tag/${encodeURIComponent(tag)}`
  return [
    `<!-- proxmark-release-signing v1 sig=${signature} -->`,
    payloadLine,
    '',
    `Signed-asset request for [${tag}](${releaseUrl}) (release id ${releaseId}).`,
    '',
    '_Automated message from the Proxmark Studio release workflow._',
  ].join('\n')
}

function requireEnv(name) {
  const value = process.env[name]
  if (!value) throw new Error(`required environment variable ${name} is not set`)
  return value
}

async function api(token, path, { method = 'GET', body } = {}) {
  const headers = {
    Authorization: `Bearer ${token}`,
    Accept: 'application/vnd.github+json',
    'X-GitHub-Api-Version': '2022-11-28',
    'User-Agent': 'proxmark-studio-release',
  }
  if (body !== undefined) headers['Content-Type'] = 'application/json'
  const response = await fetch(`${API_ROOT}${path}`, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  if (!response.ok) {
    const detail = (await response.text()).slice(0, 2000)
    throw new Error(`GitHub API ${method} ${path} failed with HTTP ${response.status}: ${detail}`)
  }
  return response.json()
}

async function getRelease(token, repo, tag) {
  const transient = new Set([429, 500, 502, 503, 504])
  for (let attempt = 0; attempt < 4; attempt += 1) {
    try {
      return await api(token, `/repos/${repo}/releases/tags/${encodeURIComponent(tag)}`)
    } catch (error) {
      const match = /HTTP (\d{3})/.exec(String(error.message))
      if (!match || !transient.has(Number(match[1])) || attempt === 3) throw error
      await new Promise((resolve) => setTimeout(resolve, 2000 * (attempt + 1)))
    }
  }
  throw new Error('unreachable')
}

function findTriggerIssue(issues, label) {
  if (!Array.isArray(issues)) throw new Error('issue list is not an array')
  const candidates = issues.filter((issue) => issue && !issue.pull_request && issue.state === 'open')
  if (candidates.length === 0) {
    throw new Error(`no open issue labelled ${label} in the signing repository; run docs/setup`)
  }
  if (candidates.length > 1) {
    throw new Error(`expected exactly one open issue labelled ${label}, found ${candidates.length}`)
  }
  const number = candidates[0].number
  if (!Number.isSafeInteger(number) || number <= 0) throw new Error('trigger issue number is not valid')
  return number
}

function parseDryRunArgs(argv) {
  const options = { dryRun: false, tag: '', releaseId: 0 }
  for (const arg of argv) {
    if (arg === '--dry-run') options.dryRun = true
    else if (arg.startsWith('--tag=')) options.tag = arg.slice('--tag='.length)
    else if (arg.startsWith('--release-id=')) options.releaseId = Number(arg.slice('--release-id='.length))
  }
  return options
}

export async function main(argv = process.argv.slice(2), env = process.env) {
  const options = parseDryRunArgs(argv)
  const keyHex = env.RELEASE_TRIGGER_HMAC_KEY
  if (!keyHex) throw new Error('RELEASE_TRIGGER_HMAC_KEY is not set')

  let repo
  let tag
  let releaseId
  let channel = 'stable'
  if (options.dryRun) {
    tag = validateTag(options.tag).tag
    repo = validateRepo(env.DRY_RUN_REPO || 'RfidResearchGroup/ProxmarkStudio')
    releaseId = options.releaseId
    if (!Number.isSafeInteger(releaseId) || releaseId <= 0) throw new Error('--release-id is required for a dry run')
  } else {
    repo = validateRepo(requireEnv('GITHUB_REPOSITORY'))
    tag = validateTag((env.TAG || requireEnv('GITHUB_REF_NAME')).trim()).tag
    const mainToken = requireEnv('MAIN_REPO_TOKEN')
    const release = await getRelease(mainToken, repo, tag)
    if (!release || typeof release !== 'object') throw new Error('release lookup returned no object')
    if (release.tag_name !== tag) throw new Error('release tag does not match the workflow ref')
    if (release.draft === true) throw new Error('refusing to request signing for a draft release')
    if (!Number.isSafeInteger(release.id) || release.id <= 0) throw new Error('release id is not valid')
    releaseId = release.id
    channel = release.prerelease === true ? 'nightly' : 'stable'
  }

  const version = tag.slice(1)
  const issuedAt = env.REQUEST_ISSUED_AT || new Date().toISOString().replace(/\.\d{3}Z$/, 'Z')
  const nonce = env.REQUEST_NONCE || randomBytes(16).toString('hex')
  const payloadLine = buildPayload({ repo, releaseId, tag, version, channel, issuedAt, nonce })
  const signature = signPayload(payloadLine, keyHex)
  const body = renderComment({ repo, tag, releaseId, payloadLine, signature })

  if (options.dryRun) {
    process.stdout.write(body + '\n')
    return
  }

  const releaserToken = requireEnv('RELEASER_TOKEN')
  const releaserRepo = validateRepo(env.RELEASER_REPO || 'ForestWeave/ProxmarkStudioReleaser')
  const label = env.TRIGGER_LABEL || 'release-signing'
  if (!LABEL_PATTERN.test(label)) throw new Error('TRIGGER_LABEL is not valid')
  const query = new URLSearchParams({ labels: label, state: 'open', per_page: '100' })
  const issues = await api(releaserToken, `/repos/${releaserRepo}/issues?${query.toString()}`)
  const issueNumber = findTriggerIssue(issues, label)
  const comment = await api(releaserToken, `/repos/${releaserRepo}/issues/${issueNumber}/comments`, {
    method: 'POST',
    body: { body },
  })
  if (!comment || typeof comment.html_url !== 'string') throw new Error('comment creation returned no url')
  process.stdout.write(`Posted signing request: ${comment.html_url}\n`)
}

const invokedDirectly = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href
if (invokedDirectly) {
  main().catch((error) => {
    process.stderr.write(`::error::${error.message}\n`)
    process.exitCode = 1
  })
}
