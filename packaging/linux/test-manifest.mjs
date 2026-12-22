// node --test packaging/linux/test-manifest.mjs   (no Linux, network or key needed)
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { gzipSync } from 'node:zlib'
import { FILE, manifest, tarNames } from './manifest.mjs'

const cargoToml = '[workspace]\nmembers = []\n\n[workspace.package]\nversion = "0.3.1"\nedition = "2024"\n'

/// A small tar: one 512-byte header per entry (name, size in octal, "ustar\0" or GNU magic), then the padded bytes.
function tar(entries, magic = 'ustar\0') {
  const parts = []
  for (const [name, body = ''] of entries) {
    const header = Buffer.alloc(512)
    header.write(name, 0, 'latin1')
    header.write(body.length.toString(8).padStart(11, '0'), 124, 'latin1')
    header.write(magic, 257, 'latin1')
    const data = Buffer.alloc(Math.ceil(body.length / 512) * 512)
    data.write(body, 0, 'latin1')
    parts.push(header, data)
  }
  return Buffer.concat([...parts, Buffer.alloc(1024)])
}
const whole = [['Savrion/'], ['Savrion/savrion', 'window'], ['Savrion/savrion-engine', 'engine'], ['Savrion/savrion-dictation', 'speech'], ['Savrion/LICENSE.txt', 'x'.repeat(700)]]
const bytes = gzipSync(tar(whole))
const good = { archive: `out/${FILE}`, bytes, cargoToml, news: '- Faster\n\n* Linux build\n' }

test('has the windows-x64.txt keys in the same order', () => {
  const body = manifest(good)
  const parsed = JSON.parse(body)
  assert.deepEqual(Object.keys(parsed), ['what', 'version', 'file', 'size', 'sha256', 'news'])
  assert.deepEqual(parsed, {
    what: 'savrion linux-x64', version: '0.3.1', file: FILE, size: bytes.length,
    sha256: createHash('sha256').update(bytes).digest('hex'), news: ['Faster', 'Linux build'],
  })
  assert.equal(body.toString(), JSON.stringify(parsed), 'one line, no trailing newline, as signed')
})

test('reads names past file bodies, in GNU and POSIX archives', () => {
  const names = whole.map(([n]) => n)
  assert.deepEqual(tarNames(tar(whole)), names)
  assert.deepEqual(tarNames(tar(whole, 'ustar  \0')), names)
})

test('refuses a wrong name, a plain file, a missing program or files outside Savrion/', () => {
  assert.throws(() => manifest({ ...good, archive: 'Savrion-macos-x64.tar.gz' }), /Expected Savrion-linux-x64/)
  assert.throws(() => manifest({ ...good, bytes: Buffer.from('plain') }), /not gzip/)
  assert.throws(() => manifest({ ...good, bytes: gzipSync(tar(whole.slice(0, 2))) }), /no Savrion\/savrion-engine/)
  assert.throws(() => manifest({ ...good, bytes: gzipSync(tar(whole.slice(0, 3))) }), /no Savrion\/savrion-dictation/)
  assert.throws(() => manifest({ ...good, bytes: gzipSync(tar([...whole, ['evil', 'x']])) }), /belongs in Savrion/)
})

test('news and version follow the release.mjs rules', () => {
  assert.throws(() => manifest({ ...good, news: '\n \n' }), /1 to 12/)
  assert.throws(() => manifest({ ...good, cargoToml: '[package]\nversion = "1.0.0"\n' }), /three-part/)
})
