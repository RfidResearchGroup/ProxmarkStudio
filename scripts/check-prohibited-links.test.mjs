import assert from 'node:assert/strict'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'

import { findProhibitedLinks } from './check-prohibited-links.mjs'

test('finds restricted links in binary contents regardless of case', () => {
  const root = mkdtempSync(path.join(os.tmpdir(), 'prohibited-links-'))
  try {
    const binary = path.join(root, 'app-binary')
    writeFileSync(binary, Buffer.from('prefix\0https://EZPAY.IR/\0middle\0https://mci.ir/\0suffix', 'latin1'))
    assert.deepEqual(findProhibitedLinks([binary]), [
      { file: binary, hosts: ['ezpay.ir', 'mci.ir'] },
    ])
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

test('walks app bundles and passes when no restricted link is present', () => {
  const root = mkdtempSync(path.join(os.tmpdir(), 'prohibited-links-bundle-'))
  try {
    mkdirSync(path.join(root, 'Contents', 'MacOS'), { recursive: true })
    writeFileSync(path.join(root, 'Contents', 'MacOS', 'app'), 'clean binary\0https://example.com/\0', 'latin1')
    writeFileSync(path.join(root, 'Contents', 'Info.plist'), 'clean metadata\n', 'utf8')

    assert.deepEqual(findProhibitedLinks([root]), [])

    writeFileSync(
      path.join(root, 'Contents', 'MacOS', 'app'),
      'clean binary\0http://www.irancell.ir/Portal/home/?21744/About%20Irancell\0',
      'latin1',
    )
    assert.deepEqual(findProhibitedLinks([root]), [
      { file: path.join(root, 'Contents', 'MacOS', 'app'), hosts: ['irancell.ir'] },
    ])
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})
