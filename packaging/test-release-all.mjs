// Checks `release.mjs sign-all` with a key made here for this test only. Never the release key. Opens no window.
//   node packaging/test-release-all.mjs
import { execFileSync } from 'node:child_process'
import { createHash, createPublicKey, verify } from 'node:crypto'
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import assert from 'node:assert/strict'

const script = join(import.meta.dirname, 'release.mjs')
// How the names of the lists end that this checkout makes.
const LIST = /const LIST: &str = "([.\w]+)";/.exec(readFileSync(join(import.meta.dirname, '../apps/desktop/src/update/source.rs'), 'utf8'))[1]
const version = /^\[workspace\.package\]\n([^[]*)/m.exec(readFileSync(join(import.meta.dirname, '../Cargo.toml'), 'utf8').replaceAll('\r', ''))[1].match(/version\s*=\s*"([^"]+)"/)[1]
const top = mkdtempSync(join(tmpdir(), 'savrion-sign-all-'))
const env = { ...process.env, SAVRION_KEY_PASSWORD: 'a test password only' }
const run = (...args) => execFileSync(process.execPath, [script, ...args], { env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true })
const fails = (...args) => { try { run(...args) } catch (e) { return e.stderr } assert.fail('expected a stop') }
const key = run('key', join(top, 'key.pem')).trim().split('\n').at(-1).trim()
const news = join(top, 'news.txt'); writeFileSync(news, '- Faster\n- Mac and Linux update themselves\n')
process.on('exit', () => rmSync(top, { recursive: true, force: true }))

/// A Windows program with only a version in it.
function exe() {
  const b = Buffer.alloc(64); b.write('MZ'); b.write('bd04effe', 16, 'hex')
  const [major, minor, patch] = version.split('.').map(Number)
  b.writeUInt16LE(minor, 24); b.writeUInt16LE(major, 26); b.writeUInt16LE(patch, 30)
  return b
}
const gz = (text) => Buffer.concat([Buffer.from([0x1f, 0x8b]), Buffer.from(text.padEnd(32))])
const appimage = () => { const b = Buffer.alloc(64); b.writeUInt32BE(0x7f454c46, 0); b.write('AI', 8); b[10] = 2; return b }
const deb = () => Buffer.from('!<arch>\ndebian-binary   0           0     0     100644  4         `\n2.0\n')
const files = () => ({
  [`Savrion-${version}-setup.exe`]: exe(),
  'Savrion-macos-arm64.tar.gz': gz('arm'),
  'Savrion-macos-x64.tar.gz': gz('intel'),
  'Savrion-linux-x64.tar.gz': gz('linux'),
  'Savrion-linux-x64.AppImage': appimage(),
  'Savrion-linux-x64.deb': deb(),
})
function folder(name, all = files()) {
  const d = join(top, name); mkdirSync(d)
  for (const [n, b] of Object.entries(all)) writeFileSync(join(d, n), b)
  return d
}
const publicKey = createPublicKey({ key: { kty: 'EC', crv: 'P-256', x: Buffer.from(key.slice(0, 64), 'hex').toString('base64url'), y: Buffer.from(key.slice(64), 'hex').toString('base64url') }, format: 'jwk' })

test('every platform gets its file and a list signed with the same key', () => {
  const from = folder('all'), out = join(top, 'out')
  const said = run('sign-all', from, join(top, 'key.pem'), news, '--public', key, '--out', out)
  assert.match(said, /Signed windows-x64, macos-arm64, macos-x64, linux-x64, linux-x64-appimage, linux-x64-deb\./)
  const lists = { 'windows-x64': `Savrion-${version}-setup.exe`, 'macos-arm64': 'Savrion-macos-arm64.tar.gz', 'macos-x64': 'Savrion-macos-x64.tar.gz', 'linux-x64': 'Savrion-linux-x64.tar.gz', 'linux-x64-appimage': 'Savrion-linux-x64.AppImage', 'linux-x64-deb': 'Savrion-linux-x64.deb' }
  assert.equal(readdirSync(out).length, 12)
  for (const [platform, file] of Object.entries(lists)) {
    const text = readFileSync(join(out, platform + LIST))
    // As update/release.rs reads it: 128 hex characters, a newline, and the signed JSON.
    assert.equal(text[128], 10)
    const rest = text.subarray(129), body = JSON.parse(rest)
    assert.ok(verify('sha256', rest, { key: publicKey, dsaEncoding: 'ieee-p1363' }, Buffer.from(text.toString('ascii', 0, 128), 'hex')), platform)
    const bytes = readFileSync(join(out, file))
    assert.deepEqual(bytes, readFileSync(join(from, file)))
    assert.deepEqual(Object.keys(body), ['what', 'version', 'file', 'size', 'sha256', 'news'])
    assert.deepEqual(body, { what: `savrion ${platform}`, version, file, size: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex'), news: ['Faster', 'Mac and Linux update themselves'] })
  }
})

test('a missing platform is named, and the rest is signed', () => {
  const only = Object.fromEntries(Object.entries(files()).filter(([n]) => n.includes('macos')))
  const said = run('sign-all', folder('mac', only), join(top, 'key.pem'), news, '--public', key, '--out', join(top, 'out-mac'))
  assert.match(said, /Signed macos-arm64, macos-x64\. Not found, so not signed: windows-x64, linux-x64, linux-x64-appimage, linux-x64-deb\./)
})

test('the unsigned list of the Mac build must agree', () => {
  const d = folder('agree', { 'Savrion-macos-arm64.tar.gz': gz('arm') })
  const bytes = gz('arm'), body = JSON.stringify({ what: 'savrion macos-arm64', version, file: 'Savrion-macos-arm64.tar.gz', size: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex'), news: ['Faster', 'Mac and Linux update themselves'] })
  writeFileSync(join(d, 'macos-arm64.unsigned.json'), body)
  run('sign-all', d, join(top, 'key.pem'), news, '--public', key, '--out', join(top, 'out-agree'))
  writeFileSync(join(d, 'macos-arm64.unsigned.json'), body.replace('Faster', 'Slower'))
  assert.match(fails('sign-all', d, join(top, 'key.pem'), news, '--public', key, '--out', join(top, 'out-differs')), /differs/)
})

test('it stops on a wrong file, another version, another key or a used folder', () => {
  assert.match(fails('sign-all', folder('fake', { 'Savrion-linux-x64.AppImage': gz('not an AppImage') }), join(top, 'key.pem'), news, '--public', key, '--out', join(top, 'o1')), /isn’t what its name says/)
  assert.match(fails('sign-all', folder('fake-deb', { 'Savrion-linux-x64.deb': gz('not a deb') }), join(top, 'key.pem'), news, '--public', key, '--out', join(top, 'o1d')), /isn’t what its name says/)
  assert.match(fails('sign-all', folder('stray-deb', { ...files(), 'Savrion-0.0.1.deb': deb() }), join(top, 'key.pem'), news, '--public', key, '--out', join(top, 'o2d')), /isn’t a file of version/)
  assert.match(fails('sign-all', folder('stray', { ...files(), 'Savrion-0.0.1-setup.exe': exe() }), join(top, 'key.pem'), news, '--public', key, '--out', join(top, 'o2')), /isn’t a file of version/)
  assert.match(fails('sign-all', folder('empty', {}), join(top, 'key.pem'), news, '--public', key, '--out', join(top, 'o3')), /has none of the files/)
  assert.match(fails('sign-all', folder('k', files()), join(top, 'key.pem'), news, '--public', 'ab'.repeat(64), '--out', join(top, 'o4')), /isn’t in KEYS/)
  const used = join(top, 'used'); mkdirSync(used); writeFileSync(join(used, 'x'), '')
  assert.match(fails('sign-all', folder('u', files()), join(top, 'key.pem'), news, '--public', key, '--out', used), /in use/)
})
