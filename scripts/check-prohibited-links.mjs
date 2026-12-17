#!/usr/bin/env node
// Scan built app bundles/executables (or any file/directory) for the links
// that App Store review flagged as connected to a U.S.-embargoed territory.
// Run after building to make sure the plugin ATR table was sanitized before a
// release artifact was produced.
import { lstatSync, readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { pathToFileURL } from 'node:url'

/** Hosts whose links App Store review flagged in the embedded client. */
export const RESTRICTED_HOSTS = Object.freeze(['ezpay.ir', 'mci.ir', 'irancell.ir'])

function collectFiles(target, files) {
  const stat = lstatSync(target)
  // Bundle symlinks point at files that are scanned through their real path.
  if (stat.isSymbolicLink()) return
  if (stat.isDirectory()) {
    for (const entry of readdirSync(target)) {
      collectFiles(path.join(target, entry), files)
    }
  } else if (stat.isFile()) {
    files.push(target)
  }
}

/**
 * @param {string[]} targets Files or directories to inspect.
 * @returns {{ file: string, hosts: string[] }[]}
 */
export function findProhibitedLinks(targets) {
  const files = []
  for (const target of targets) collectFiles(target, files)

  const hits = []
  for (const file of files) {
    const contents = readFileSync(file).toString('latin1').toLowerCase()
    const hosts = RESTRICTED_HOSTS.filter((host) => contents.includes(host))
    if (hosts.length) hits.push({ file, hosts })
  }
  return hits
}

function main() {
  const targets = process.argv.slice(2)
  if (!targets.length) {
    throw new Error('Usage: node scripts/check-prohibited-links.mjs <file-or-directory> [...]')
  }

  const hits = findProhibitedLinks(targets)
  if (hits.length) {
    console.error('Prohibited links were found in the built artifact:')
    for (const hit of hits) console.error(`  ${hit.file}: ${hit.hosts.join(', ')}`)
    process.exitCode = 1
    return
  }
  console.log(`No prohibited links found in ${targets.join(', ')}`)
}

if (process.argv[1] && pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url) {
  try {
    main()
  } catch (error) {
    console.error(error.message)
    process.exitCode = 1
  }
}
