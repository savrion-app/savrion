// Checks what NEW-KEY.cmd and SIGN.cmd do, with keys made here for this test only. Never the release key. No window opens: the
// file window is only built, and the typing happens in a console that Windows keeps out of sight.
//   node packaging/test-owner.mjs        (Windows, with python)
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash, createPrivateKey, createPublicKey, verify } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test, { after } from 'node:test'

// With a space, a letter outside ASCII and a percent sign, as a real folder can have.
const top = mkdtempSync(join(tmpdir(), 'savrion owner é 5% '))
// Not rmSync: see owner.mjs.
after(() => rm(top, { recursive: true, force: true }))
const WORD = 'pretend Password 42', WRONG = 'another Password 17'

/// A checkout with only what signing reads: its version and its keys.
function checkout(name, version, keys) {
  const root = join(top, name), update = join(root, 'apps/desktop/src/update')
  mkdirSync(update, { recursive: true }); mkdirSync(join(root, 'packaging'))
  for (const f of ['owner.mjs', 'release.mjs', 'pick.ps1', 'NEW-KEY.cmd']) copyFileSync(join(import.meta.dirname, f), join(root, 'packaging', f))
  writeFileSync(join(root, 'Cargo.toml'), `[workspace.package]\nversion = "${version}"\n`)
  writeFileSync(join(update, 'source.rs'), `const KEYS: &[(&str, Option<&str>)] = &[\n${keys.map(([k, last]) => `    (\n        "${k}",\n        ${last ? `Some("${last}")` : 'None'},\n    ),\n`).join('')}];\n`)
  return root
}
function node(root, script, args, pick, word = WORD) {
  const r = spawnSync(process.execPath, [join(root, 'packaging', script), ...args], { encoding: 'utf8', windowsHide: true, input: '', env: { ...process.env, SAVRION_KEY_PASSWORD: word, SAVRION_PICK: pick ?? '' } })
  return { good: r.status === 0, said: r.stdout + r.stderr, last: r.stdout.trim().split('\n\n').at(-1).trim() }
}
const folder = (name) => { const d = join(top, name); mkdirSync(d, { recursive: true }); return d }
const halfOf = (key) => { const { x, y } = createPublicKey(key).export({ format: 'jwk' }); return Buffer.concat([x, y].map((n) => Buffer.from(n, 'base64url'))).toString('hex') }
const pem = 'savrion-new-update-key.pem', shared = 'savrion-new-update-key-public.txt'

/// Starts a .cmd in a console without a window, types these lines when it asks, and gives what was on that screen, all the time.
function typed(cmd, pick, lines) {
  const code = `
import ctypes, json, os, subprocess, sys, time
from ctypes import wintypes as w
k = ctypes.WinDLL('kernel32', use_last_error=True)
k.CreateFileW.restype = w.HANDLE
k.CreateFileW.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, w.LPVOID, w.DWORD, w.DWORD, w.HANDLE]
class Key(ctypes.Structure): _fields_ = [('down', w.BOOL), ('repeat', w.WORD), ('vk', w.WORD), ('scan', w.WORD), ('char', w.WCHAR), ('state', w.DWORD)]
class Record(ctypes.Structure): _fields_ = [('type', w.WORD), ('key', Key)]
k.WriteConsoleInputW.argtypes = [w.HANDLE, ctypes.POINTER(Record), w.DWORD, ctypes.POINTER(w.DWORD)]
k.ReadConsoleOutputCharacterW.argtypes = [w.HANDLE, w.LPWSTR, w.DWORD, w.DWORD, ctypes.POINTER(w.DWORD)]
cmd, lines = sys.argv[1], json.loads(sys.stdin.read())
p = subprocess.Popen('cmd /d /s /c ""' + cmd + '""', creationflags=0x08000000, stdin=None, close_fds=True)
k.FreeConsole()
for _ in range(100):
    if k.AttachConsole(p.pid): break
    time.sleep(0.05)
else: sys.exit('no console')
into = k.CreateFileW('CONIN$', 0xC0000000, 3, None, 3, 0, None)
out = k.CreateFileW('CONOUT$', 0xC0000000, 3, None, 3, 0, None)
seen = []
def screen():
    text, n = ctypes.create_unicode_buffer(40000), w.DWORD()
    k.ReadConsoleOutputCharacterW(out, text, 30000, 0, ctypes.byref(n))
    s = ' '.join(text[:n.value].split())
    if not seen or seen[-1] != s: seen.append(s)
    return s
def write(text):
    for c in text:
        for down in (1, 0):
            r, n = Record(1, Key(down, 1, 13 if c == '\\r' else 0, 0, c, 0)), w.DWORD()
            k.WriteConsoleInputW(into, ctypes.byref(r), 1, ctypes.byref(n))
        time.sleep(0.01); screen()
end = time.time() + 60
for ask, answer in lines:
    while ask not in screen():
        if time.time() > end or p.poll() is not None: sys.exit('never asked: ' + ask + ' / ' + seen[-1])
        time.sleep(0.05)
    time.sleep(0.2); write(answer + '\\r')
while p.poll() is None and time.time() < end: time.sleep(0.05)
if p.poll() is None: p.kill(); sys.exit('still busy: ' + seen[-1])
sys.stdout.buffer.write(json.dumps(seen).encode())
`
  const env = { ...process.env, SAVRION_PICK: pick }
  delete env.SAVRION_KEY_PASSWORD
  const r = spawnSync('python', ['-I', '-c', code, cmd], { encoding: 'utf8', windowsHide: true, input: JSON.stringify(lines), env })
  assert.equal(r.status, 0, r.stderr)
  return JSON.parse(r.stdout)
}
/// Nothing of the secret, wherever it was said.
function quiet(said, file, word = WORD) {
  const text = readFileSync(file, 'utf8'), { d } = createPrivateKey({ key: text, passphrase: word }).export({ format: 'jwk' })
  for (const secret of [word, WRONG, d, Buffer.from(d, 'base64url').toString('hex'), text.split('\n')[1]]) assert.ok(!said.includes(secret))
  assert.ok(!/PRIVATE KEY/.test(said))
}

/// A Windows program with only a version in it, and a file for a Mac.
function releaseFolder(name, version) {
  const d = folder(name), b = Buffer.alloc(64); b.write('MZ'); b.write('bd04effe', 16, 'hex')
  const [major, minor, patch] = version.split('.').map(Number)
  b.writeUInt16LE(minor, 24); b.writeUInt16LE(major, 26); b.writeUInt16LE(patch, 30)
  mkdirSync(join(d, 'sign-in')); writeFileSync(join(d, `sign-in/Savrion-${version}-setup.exe`), b)
  writeFileSync(join(d, 'sign-in/Savrion-macos-arm64.tar.gz'), Buffer.concat([Buffer.from([0x1f, 0x8b]), Buffer.alloc(40)]))
  writeFileSync(join(d, 'news.txt'), 'Faster\n')
  return d
}
function signedBy(dir, half) {
  const list = readFileSync(join(dir, 'signed/windows-x64.txt')), rest = list.subarray(129), body = JSON.parse(rest)
  const key = createPublicKey({ key: { kty: 'EC', crv: 'P-256', x: Buffer.from(half.slice(0, 64), 'hex').toString('base64url'), y: Buffer.from(half.slice(64), 'hex').toString('base64url') }, format: 'jwk' })
  assert.equal(body.sha256, createHash('sha256').update(readFileSync(join(dir, 'signed', body.file))).digest('hex'))
  return verify('sha256', rest, { key, dsaEncoding: 'ieee-p1363' }, Buffer.from(list.toString('ascii', 0, 128), 'hex'))
}

const plain = checkout('plain', '0.1.2', [['ab'.repeat(64)]])
const make = (name) => { const d = folder(name), r = node(plain, 'owner.mjs', ['new-key'], d); assert.ok(r.good, r.said); return { d, file: join(d, pem), half: readFileSync(join(d, shared), 'utf8').trim(), said: r.said } }
const old = make('old stick'), fresh = make('new stick'), stranger = make('stranger')
const during = () => [[fresh.half], [old.half, '0.1.3']]

test('a new key: locked with the password, and only its public half is shown', () => {
  const text = readFileSync(fresh.file, 'utf8')
  assert.match(text, /^-----BEGIN ENCRYPTED PRIVATE KEY-----/)
  assert.throws(() => createPrivateKey(text)); assert.throws(() => createPrivateKey({ key: text, passphrase: WRONG }))
  assert.equal(halfOf(createPrivateKey({ key: text, passphrase: WORD })), fresh.half)
  assert.ok(fresh.said.includes(fresh.half)); assert.match(fresh.said, /\nMADE\. /); quiet(fresh.said, fresh.file)
  assert.deepEqual(readdirSync(fresh.d).sort(), [shared, pem].sort())
  assert.notEqual(old.half, fresh.half)
})

test('a key is never replaced, and every stop ends with NOT MADE', () => {
  const before = readFileSync(fresh.file)
  const again = node(plain, 'owner.mjs', ['new-key'], fresh.d)
  assert.ok(!again.good); assert.match(again.said, /never replaced/); assert.match(again.last, /^NOT MADE\./)
  assert.deepEqual(readFileSync(fresh.file), before)
  for (const [pick, word, why] of [['', WORD, /No folder/], [folder('short'), 'short', /12 letters/], [folder('OneDrive/Desktop'), WORD, /copied to the internet/], [plain, WORD, /outside of this repository/]]) {
    const r = node(plain, 'owner.mjs', ['new-key'], pick, word)
    assert.ok(!r.good); assert.match(r.said, why); assert.match(r.last, /^NOT MADE\./)
    if (pick) assert.ok(!existsSync(join(pick, pem)))
  }
})

test('typed in a real console, the password is never on the screen', () => {
  const cmd = join(plain, 'packaging/NEW-KEY.cmd'), first = 'A password for the key', second = 'The same once more', d = folder('typed')
  const wrong = typed(cmd, d, [[first, WORD], [second, WRONG], ['Press any key', '']])
  assert.match(wrong.at(-1), /two passwords were different.*NOT MADE\./); assert.deepEqual(readdirSync(d), [])
  const good = typed(cmd, d, [[first, WORD], [second, WORD], ['Press any key', '']])
  const half = readFileSync(join(d, shared), 'utf8').trim()
  assert.ok(good.at(-1).replaceAll(' ', '').includes(half)); assert.match(good.at(-1), / MADE\. /); assert.ok(!good.at(-1).includes('NOT MADE'))
  assert.equal(halfOf(createPrivateKey({ key: readFileSync(join(d, pem)), passphrase: WORD })), half)
  for (const s of [...wrong, ...good]) quiet(s, join(d, pem))
  // Not a part of it either: no letter that was typed came after the question.
  for (const s of good) assert.doesNotMatch(s, /you don’t see it\): [^T]/)
})

test('SIGN.cmd signs the first version with the new key with the old key, typed in a real console', () => {
  const root = checkout('during', '0.1.3', during()), d = releaseFolder('Savrion 0.1.3', '0.1.3')
  const r = node(root, 'owner.mjs', ['ready', d]); assert.ok(r.good, r.said); assert.match(r.said, /signs Savrion 0\.1\.3 with the OLD key/)
  const cmd = readFileSync(join(d, 'SIGN.cmd'), 'utf8')
  assert.match(cmd, /\r\ntitle SIGN Savrion 0\.1\.3\r\n/)
  const ask = 'The password of the key'
  const wrong = typed(join(d, 'SIGN.cmd'), old.file, [[ask, WRONG], ['Press any key', '']])
  assert.match(wrong.at(-1), /needs your OLD key.*doesn’t open this key.*NOT SIGNED\./)
  assert.deepEqual(readdirSync(d).sort(), ['SIGN.cmd', 'news.txt', 'sign-in'])
  const good = typed(join(d, 'SIGN.cmd'), old.file, [[ask, WORD], ['Press any key', '']])
  assert.match(good.at(-1), / SIGNED\. Savrion 0\.1\.3 is signed for 2 of 6 systems/); assert.ok(!good.at(-1).includes('NOT SIGNED'))
  for (const s of [...wrong, ...good]) quiet(s, old.file)
  assert.ok(signedBy(d, old.half)); assert.ok(!signedBy(d, fresh.half))
  assert.deepEqual(readdirSync(d).sort(), ['SIGN.cmd', 'news.txt', 'sign-in', 'signed'])
  const again = node(root, 'owner.mjs', ['sign', d], old.file)
  assert.ok(!again.good); assert.match(again.last, /^NOT SIGNED\. .*earlier time/)
})

test('the wrong key, another file or no file: NOT SIGNED, and nothing is left', () => {
  const root = checkout('wrong', '0.1.3', during()), d = releaseFolder('wrong release', '0.1.3')
  for (const [file, why] of [[fresh.file, /other key. Version 0\.1\.3 must be signed with the OLD key/], [stranger.file, /isn’t in KEYS/], [join(old.d, shared), /isn’t a key/], ['', /No file/], [join(top, 'gone.pem'), /NOT SIGNED/]]) {
    const r = node(root, 'owner.mjs', ['sign', d], file)
    assert.ok(!r.good); assert.match(r.said, why); assert.match(r.last, /^NOT SIGNED\./)
    assert.deepEqual(readdirSync(d).sort(), ['news.txt', 'sign-in'])
  }
})

test('the version after that takes only the new key, and says who is left behind', () => {
  const root = checkout('after', '0.1.4', during()), d = releaseFolder('after release', '0.1.4')
  const no = node(root, 'owner.mjs', ['sign', d], old.file)
  assert.ok(!no.good); assert.match(no.said, /must be signed with the NEW key/)
  const yes = node(root, 'owner.mjs', ['sign', d], fresh.file)
  assert.ok(yes.good, yes.said); assert.match(yes.said, /Copies older than 0\.1\.3 only know the old key/); assert.ok(signedBy(d, fresh.half))
})

test('mistakes in KEYS stop before a password is asked', () => {
  for (const [i, [version, keys]] of [
    ['0.1.3', [[fresh.half], [old.half]]], ['0.1.3', [[old.half, '0.1.3']]], ['0.1.3', [[fresh.half], [old.half, '0.1.4']]],
    ['0.1.3', [[fresh.half.slice(1)], [old.half, '0.1.3']]], ['0.1.3', [[old.half], [old.half, '0.1.3']]], ['0.1.3', []],
  ].entries()) {
    const r = node(checkout(`bad${i}`, version, keys), 'release.mjs', ['which'])
    assert.ok(!r.good, r.said); assert.match(r.said, /^Stopped: KEYS/)
  }
  // Either order is fine.
  assert.match(node(checkout('order', '0.1.3', during().reverse()), 'release.mjs', ['which']).said, /^0\.1\.3 OLD key/)
  // And the real one can be read.
  assert.match(node(join(import.meta.dirname, '..'), 'release.mjs', ['which']).said, /^\d+\.\d+\.\d+ (key|OLD key|NEW key)\n$/)
})

test('the window shows every file, names the version and stays in front', () => {
  const look = (what) => spawnSync('powershell', ['-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-File', join(import.meta.dirname, 'pick.ps1'), '-What', what, '-Title', 'SAVRION 0.1.3: choose the file of your OLD key', '-Try'], { encoding: 'utf8', windowsHide: true }).stdout
  assert.equal(look('file'), 'OpenFileDialog|SAVRION 0.1.3: choose the file of your OLD key|All files (*.*)|*.*|True')
  assert.equal(look('folder'), 'FolderBrowserDialog|SAVRION 0.1.3: choose the file of your OLD key||True')
})
