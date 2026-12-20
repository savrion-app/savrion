// node --test packaging/mac/test-manifest.mjs   (no Mac, network or key needed)
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { gzipSync } from 'node:zlib'
import { manifest, newsLines, workspaceVersion } from './manifest.mjs'

const cargoToml = '[workspace]\nmembers = []\n\n[workspace.package]\nversion = "0.3.1"\nedition = "2024"\n'
const plist = '<plist version="1.0"><dict>\n  <key>CFBundleShortVersionString</key><string>0.3.1</string>\n</dict></plist>\n'
const bytes = gzipSync(Buffer.from('pretend archive'))
const good = { arch: 'arm64', archive: 'out/Savrion-macos-arm64.tar.gz', bytes, plist, cargoToml, news: '- Faster\n\n* Mac build\n' }

test('has the windows-x64.txt keys in the same order', () => {
  const body = manifest(good)
  const parsed = JSON.parse(body)
  assert.deepEqual(Object.keys(parsed), ['what', 'version', 'file', 'size', 'sha256', 'news'])
  assert.deepEqual(parsed, {
    what: 'savrion macos-arm64', version: '0.3.1', file: 'Savrion-macos-arm64.tar.gz', size: bytes.length,
    sha256: createHash('sha256').update(bytes).digest('hex'), news: ['Faster', 'Mac build'],
  })
  assert.equal(body.toString(), JSON.stringify(parsed), 'one line, no trailing newline, as signed')
})

test('x64 gets its own name', () => {
  assert.equal(JSON.parse(manifest({ ...good, arch: 'x64', archive: 'Savrion-macos-x64.tar.gz' })).what, 'savrion macos-x64')
})

test('refuses a wrong architecture, file name, archive or version', () => {
  assert.throws(() => manifest({ ...good, arch: 'universal' }), /arm64 or x64/)
  assert.throws(() => manifest({ ...good, archive: 'Savrion-macos-x64.tar.gz' }), /Expected Savrion-macos-arm64/)
  assert.throws(() => manifest({ ...good, bytes: Buffer.from('plain') }), /not gzip/)
  assert.throws(() => manifest({ ...good, plist: plist.replace('0.3.1', '0.3.0') }), /Info.plist says 0.3.0/)
  assert.throws(() => manifest({ ...good, plist: '<plist/>' }), /Info.plist says undefined/)
})

test('news follows the release.mjs rules', () => {
  assert.throws(() => newsLines('\n \n'), /1 to 12/)
  assert.throws(() => newsLines(Array(13).fill('x').join('\n')), /1 to 12/)
  assert.throws(() => newsLines('x'.repeat(201)), /1 to 12/)
  assert.deepEqual(newsLines('x'.repeat(200)), ['x'.repeat(200)])
})

test('reads only the workspace version', () => {
  assert.equal(workspaceVersion(cargoToml.replaceAll('\n', '\r\n')), '0.3.1')
  assert.throws(() => workspaceVersion('[package]\nversion = "1.0.0"\n'), /three-part/)
})
