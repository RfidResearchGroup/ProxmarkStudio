// Tests for the signing-request builder.  Run with `node --test scripts/`.
import test from 'node:test'
import assert from 'node:assert/strict'

import { buildPayload, renderComment, signPayload, validateRepo, validateTag } from './request-signing.mjs'

const KEY = '0123456789abcdef'.repeat(4)
const ISSUED_AT = '2026-11-29T09:00:00Z'
const NONCE = '00112233445566778899aabbccddeeff'
const EXPECTED_LINE =
  '{"channel":"stable","issued_at":"2026-11-29T09:00:00Z","nonce":"00112233445566778899aabbccddeeff",' +
  '"release_id":461425688,"repo":"RfidResearchGroup/ProxmarkStudio","schema":1,"tag":"v0.0.20","version":"0.0.20"}'
// Must match the fixture asserted by the signing repository's Python gate tests.
const EXPECTED_SIGNATURE = 'e2acc524a34428a09436ec88dbe11734038d8a9082518c476731c79e09aa946e'

test('tag validation accepts release tags', () => {
  assert.deepEqual(validateTag('v0.0.20'), { tag: 'v0.0.20', version: '0.0.20' })
  assert.deepEqual(validateTag('v1.2.3-rc.1'), { tag: 'v1.2.3-rc.1', version: '1.2.3-rc.1' })
})

test('tag validation rejects anything that is not a release tag', () => {
  for (const tag of ['0.0.20', 'v1.2', 'v1.2.3; rm -rf /', 'v1.2.3\n', 'v1.2.3 && echo', '', null]) {
    assert.throws(() => validateTag(tag), /release tag/)
  }
})

test('repository validation rejects path tricks', () => {
  assert.equal(validateRepo('RfidResearchGroup/ProxmarkStudio'), 'RfidResearchGroup/ProxmarkStudio')
  for (const repo of ['owner', 'owner/repo/extra', '../owner/repo', 'owner/repo\n']) {
    assert.throws(() => validateRepo(repo), /repository/)
  }
})

test('payload is canonical and matches the signer fixture', () => {
  const line = buildPayload({
    repo: 'RfidResearchGroup/ProxmarkStudio',
    releaseId: 461425688,
    tag: 'v0.0.20',
    version: '0.0.20',
    channel: 'stable',
    issuedAt: ISSUED_AT,
    nonce: NONCE,
  })
  assert.equal(line, EXPECTED_LINE)
  assert.equal(signPayload(line, KEY), EXPECTED_SIGNATURE)
})

test('signature changes when any byte changes', () => {
  const line = buildPayload({
    repo: 'RfidResearchGroup/ProxmarkStudio',
    releaseId: 461425688,
    tag: 'v0.0.20',
    version: '0.0.20',
    channel: 'stable',
    issuedAt: ISSUED_AT,
    nonce: NONCE,
  })
  assert.notEqual(signPayload(line, KEY), signPayload(line.replace('v0.0.20', 'v0.0.21'), KEY))
})

test('payload builder rejects invalid release ids and channels', () => {
  const base = {
    repo: 'RfidResearchGroup/ProxmarkStudio',
    releaseId: 461425688,
    tag: 'v0.0.20',
    version: '0.0.20',
    channel: 'stable',
    issuedAt: ISSUED_AT,
    nonce: NONCE,
  }
  assert.throws(() => buildPayload({ ...base, releaseId: 0 }))
  assert.throws(() => buildPayload({ ...base, releaseId: 1.5 }))
  assert.throws(() => buildPayload({ ...base, channel: 'latest' }))
})

test('comment layout is exactly what the gate parses', () => {
  const body = renderComment({
    repo: 'RfidResearchGroup/ProxmarkStudio',
    tag: 'v0.0.20',
    releaseId: 461425688,
    payloadLine: EXPECTED_LINE,
    signature: EXPECTED_SIGNATURE,
  })
  const lines = body.split('\n')
  assert.equal(lines[0], `<!-- proxmark-release-signing v1 sig=${EXPECTED_SIGNATURE} -->`)
  assert.equal(lines[1], EXPECTED_LINE)
})

test('signature keys must be hex and long enough', () => {
  assert.throws(() => signPayload('x', 'abc'))
  assert.throws(() => signPayload('x', 'z'.repeat(64)))
})
