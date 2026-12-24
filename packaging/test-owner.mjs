// Checks what NEW-KEY.cmd and SIGN.cmd do, with keys made here for this test only. Never the release key. No window opens: the
// file window is only built, and the typing happens in a console that Windows keeps out of sight. On GitHub, where nobody looks,
// the file window does open, to see that it is in front.
//   node packaging/test-owner.mjs        (on Windows with python; elsewhere it leaves out what only Windows has)
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash, createPrivateKey, createPublicKey, verify } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, unlinkSync, writeFileSync } from 'node:fs'
import { rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test, { after } from 'node:test'
import { checkout as madeUp, commit, released, releaseFolder as builtFolder, serve } from './made-up-release.mjs'

// With a space, a letter outside ASCII and a percent sign, as a real folder can have.
const top = mkdtempSync(join(tmpdir(), 'savrion owner é 5% '))
// Not rmSync: see owner.mjs.
after(async () => { await server.end(); await rm(top, { recursive: true, force: true }) })
/// The double-click files, the console and the windows are of Windows. The rest is checked everywhere.
const skip = process.platform !== 'win32' && 'only on Windows'
const WORD = 'pretend Password 42', WRONG = 'another Password 17'

/// What is out now, for the question whether this version is newer.
const site = join(top, 'site'), server = (mkdirSync(site), await serve(site)); released(site, '0.1.2')
const checkout = (name, version, first) => madeUp(join(top, name), version, first, server.at), releaseFolder = (name, root) => builtFolder(root, join(top, name))
const source = (root) => readFileSync(join(root, 'apps/desktop/src/update/source.rs'), 'utf8')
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

function signedBy(dir, half, name) {
  const list = readFileSync(join(dir, 'signed', name)), rest = list.subarray(129), body = JSON.parse(rest)
  const key = createPublicKey({ key: { kty: 'EC', crv: 'P-256', x: Buffer.from(half.slice(0, 64), 'hex').toString('base64url'), y: Buffer.from(half.slice(64), 'hex').toString('base64url') }, format: 'jwk' })
  assert.equal(body.sha256, createHash('sha256').update(readFileSync(join(dir, 'signed', body.file))).digest('hex'))
  return verify('sha256', rest, { key, dsaEncoding: 'ieee-p1363' }, Buffer.from(list.toString('ascii', 0, 128), 'hex'))
}

const plain = checkout('plain', '0.1.2', 'ab'.repeat(64))
const make = (name) => { const d = folder(name), r = node(plain, 'owner.mjs', ['new-key'], d); assert.ok(r.good, r.said); return { d, file: join(d, pem), half: readFileSync(join(d, shared), 'utf8').trim(), said: r.said } }
const old = make('old stick'), fresh = make('new stick'), stranger = make('stranger')
/// A checkout after `trust`, as the coordinator does it before the build.
function during(name, version) {
  const root = checkout(name, version, old.half), r = node(root, 'release.mjs', ['trust', fresh.half])
  assert.ok(r.good, r.said); commit(root)
  return root
}
const both = `${old.file}|${fresh.file}`

test('a new key: locked with the password, and only its public half is shown', () => {
  const text = readFileSync(fresh.file, 'utf8')
  assert.match(text, /^-----BEGIN ENCRYPTED PRIVATE KEY-----/)
  assert.throws(() => createPrivateKey(text)); assert.throws(() => createPrivateKey({ key: text, passphrase: WRONG }))
  assert.equal(halfOf(createPrivateKey({ key: text, passphrase: WORD })), fresh.half)
  // 2,000,000 rounds on the password, as the file says it, and a new salt for every key.
  const inside = (t) => Buffer.from(t.replace(/-----.*-----|\s/g, ''), 'base64').toString('hex'), before = /0410([0-9a-f]{32})02031e8480300c06082a864886f70d02090500/
  assert.match(inside(text), before); assert.notEqual(before.exec(inside(text))[1], before.exec(inside(readFileSync(old.file, 'utf8')))[1])
  assert.ok(fresh.said.includes(fresh.half)); assert.match(fresh.said, /\nMADE\. /); quiet(fresh.said, fresh.file)
  assert.deepEqual(readdirSync(fresh.d).sort(), [shared, pem].sort())
  assert.notEqual(old.half, fresh.half)
})

test('a key as Node writes it, such as the first one, still opens', () => {
  const root = during('node key', '0.2.0'), d = releaseFolder('node key release', root), file = join(folder('node stick'), 'key.txt')
  writeFileSync(file, createPrivateKey({ key: readFileSync(old.file), passphrase: WORD }).export({ type: 'pkcs8', format: 'pem', cipher: 'aes-256-cbc', passphrase: WORD }))
  const r = node(root, 'owner.mjs', ['sign', d], `${file}|${fresh.file}`)
  assert.ok(r.good, r.said); assert.ok(signedBy(d, old.half, 'windows-x64.txt'))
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

test('typed in a real console, the password is never on the screen', { skip }, () => {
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

test('a release that isn’t whole gets no SIGN.cmd, and one that changed later isn’t signed', () => {
  // `trust` was forgotten: this version would still ask for the first key.
  const before = checkout('before', '0.2.1', old.half), b = releaseFolder('before release', before)
  assert.equal(node(before, 'release.mjs', ['which']).said, '0.2.1 key\n')
  for (const what of ['ready', 'sign']) { const r = node(before, 'owner.mjs', [what, b], old.file); assert.ok(!r.good); assert.match(r.said, /still trusts the first key/); assert.match(r.last, /^NOT SIGNED\./) }
  const root = during('whole', '0.2.0'), d = releaseFolder('whole release', root), file = join(d, 'sign-in/Savrion-macos-x64.tar.gz'), bytes = readFileSync(file)
  assert.ok(node(root, 'owner.mjs', ['ready', d]).good); assert.ok(existsSync(join(d, 'SIGN.cmd')))
  unlinkSync(file)
  const late = node(root, 'owner.mjs', ['sign', d], both); assert.ok(!late.good); assert.match(late.said, /sign-in has no Savrion-macos-x64\.tar\.gz\./); assert.match(late.last, /^NOT SIGNED\. .*changed after it was made ready/)
  assert.deepEqual(readdirSync(d).sort(), ['SIGN.cmd', 'builds', 'news.txt', 'sign-in'])
  // The double-click file of before goes too.
  const again = node(root, 'owner.mjs', ['ready', d]); assert.ok(!again.good); assert.match(again.last, /^NOT SIGNED\. .*there is no SIGN\.cmd/); assert.ok(!existsSync(join(d, 'SIGN.cmd')))
  writeFileSync(file, bytes); assert.ok(node(root, 'owner.mjs', ['ready', d]).good)
})

test('SIGN.cmd asks for the old key and then the new one, and every file gets both lists', { skip }, () => {
  const root = during('during', '0.2.0'), d = releaseFolder('Savrion 0.2.0', root)
  const r = node(root, 'owner.mjs', ['ready', d]); assert.ok(r.good, r.said); assert.match(r.said, /signs Savrion 0\.2\.0 with the OLD key and the NEW key/)
  assert.match(readFileSync(join(d, 'SIGN.cmd'), 'utf8'), /\r\ntitle SIGN Savrion 0\.2\.0\r\n/)
  const [first, second, stop] = [['The password of the OLD key', WORD], ['The password of the NEW key', WORD], ['Press any key', '']]
  // The second password is wrong: nothing stays, also not what the first key signed.
  const wrong = typed(join(d, 'SIGN.cmd'), both, [first, [second[0], WRONG], stop])
  assert.match(wrong.at(-1), /1 of 2: your OLD key.*2 of 2: your NEW key.*doesn’t open this key.*NOT SIGNED\./)
  assert.deepEqual(readdirSync(d).sort(), ['SIGN.cmd', 'builds', 'news.txt', 'sign-in'])
  const good = typed(join(d, 'SIGN.cmd'), both, [first, second, stop])
  assert.match(good.at(-1), / SIGNED\. Savrion 0\.2\.0 is signed for 6 of 6 systems, with both keys/); assert.ok(!good.at(-1).includes('NOT SIGNED'))
  for (const s of [...wrong, ...good]) { quiet(s, old.file); quiet(s, fresh.file) }
  assert.equal(readdirSync(join(d, 'signed')).length, 18)
  assert.ok(signedBy(d, old.half, 'windows-x64.txt')); assert.ok(!signedBy(d, fresh.half, 'windows-x64.txt'))
  assert.ok(signedBy(d, fresh.half, 'windows-x64.2.txt')); assert.ok(!signedBy(d, old.half, 'windows-x64.2.txt'))
  assert.deepEqual(readdirSync(d).sort(), ['SIGN.cmd', 'builds', 'news.txt', 'sign-in', 'signed'])
  const again = node(root, 'owner.mjs', ['sign', d], both)
  assert.ok(!again.good); assert.match(again.last, /^NOT SIGNED\. .*earlier time/)
})

// The owner chose to keep the first key in 0.2.0.
test('0.2.0 with the first key: SIGN.cmd asks once, and every file gets one list', { skip }, () => {
  const root = checkout('one key', '0.2.0', old.half), d = releaseFolder('one key release', root)
  const r = node(root, 'owner.mjs', ['ready', d]); assert.ok(r.good, r.said); assert.match(r.said, /SIGN\.cmd signs Savrion 0\.2\.0 with the key\./)
  const ask = 'The password of the key', stop = ['Press any key', '']
  const wrong = typed(join(d, 'SIGN.cmd'), old.file, [[ask, WRONG], stop])
  assert.match(wrong.at(-1), /doesn’t open this key.*NOT SIGNED\./); assert.deepEqual(readdirSync(d).sort(), ['SIGN.cmd', 'builds', 'news.txt', 'sign-in'])
  const other = typed(join(d, 'SIGN.cmd'), fresh.file, [[ask, WORD], stop])
  assert.match(other.at(-1), /isn’t in KEYS.*NOT SIGNED\./); assert.deepEqual(readdirSync(d).sort(), ['SIGN.cmd', 'builds', 'news.txt', 'sign-in'])
  const good = typed(join(d, 'SIGN.cmd'), old.file, [[ask, WORD], stop]), last = good.at(-1)
  assert.match(last, / SIGNED\. Savrion 0\.2\.0 is signed for 6 of 6 systems, with your key\./); assert.ok(!last.includes('NOT SIGNED')); assert.equal(last.split(ask).length, 2, 'asked once'); assert.doesNotMatch(last, /OLD|NEW/)
  for (const s of [...wrong, ...other, ...good]) { quiet(s, old.file); quiet(s, fresh.file) }
  assert.deepEqual(readdirSync(join(d, 'signed')).filter((f) => f.endsWith('.txt')).sort(), ['linux-x64-appimage.txt', 'linux-x64-deb.txt', 'linux-x64.txt', 'macos-arm64.txt', 'macos-x64.txt', 'windows-x64.txt'])
  assert.equal(readdirSync(join(d, 'signed')).length, 12); for (const f of readdirSync(join(d, 'signed')).filter((f) => f.endsWith('.txt'))) assert.ok(signedBy(d, old.half, f), f)
})
test('0.2.0 with the first key: what changed after it was made ready isn’t signed', () => {
  const root = checkout('one key later', '0.2.0', old.half), d = releaseFolder('one key later release', root), ready = () => node(root, 'owner.mjs', ['ready', d])
  assert.ok(ready().good)
  for (const [file, why] of [['sign-in/Savrion-macos-x64.tar.gz', /isn’t the same file as builds/], ['news.txt', /news\.txt needs 1 to 12 lines/]]) {
    const bytes = readFileSync(join(d, file)); writeFileSync(join(d, file), file === 'news.txt' ? '' : Buffer.concat([bytes, Buffer.from('x')]))
    const late = node(root, 'owner.mjs', ['sign', d], old.file); assert.ok(!late.good); assert.match(late.said, why); assert.match(late.last, /^NOT SIGNED\. .*changed after it was made ready/)
    assert.ok(!existsSync(join(d, 'signed'))); writeFileSync(join(d, file), bytes)
  }
  for (const [pick, why] of [[fresh.file, /isn’t in KEYS/], [join(old.d, shared), /isn’t a key/], ['', /No file was chosen for your key/]]) {
    const r = node(root, 'owner.mjs', ['sign', d], pick); assert.ok(!r.good); assert.match(r.said, why); assert.match(r.last, /^NOT SIGNED\./); assert.deepEqual(readdirSync(d).sort(), ['SIGN.cmd', 'builds', 'news.txt', 'sign-in'])
  }
  assert.ok(node(root, 'owner.mjs', ['sign', d], old.file).good)
})

test('the wrong key, another file or no file: NOT SIGNED, and nothing is left', () => {
  const root = during('wrong', '0.2.0'), d = releaseFolder('wrong release', root)
  for (const [files, why] of [
    [`${fresh.file}|${old.file}`, /this is the NEW key, and the OLD key was asked/], [`${old.file}|${old.file}`, /this is the OLD key, and the NEW key was asked/],
    [`${old.file}|${stranger.file}`, /isn’t in KEYS/], [`${old.file}|${join(old.d, shared)}`, /isn’t a key/], [old.file, /No file was chosen for your NEW key/], ['', /No file was chosen for your OLD key/],
  ]) {
    const r = node(root, 'owner.mjs', ['sign', d], files)
    assert.ok(!r.good); assert.match(r.said, why); assert.match(r.last, /^NOT SIGNED\./)
    assert.deepEqual(readdirSync(d).sort(), ['builds', 'news.txt', 'sign-in'])
  }
})

test('without the double-click file: one key at a time, and it says when a key is still missing', () => {
  const root = during('by hand', '0.2.0'), d = releaseFolder('by hand release', root), out = join(d, 'signed')
  const go = (key, ...more) => node(root, 'release.mjs', ['sign-all', join(d, 'sign-in'), key.file, join(d, 'news.txt'), '--out', out, ...more])
  assert.match(go(old).said, /two keys sign this release/)
  assert.match(go(fresh, '--key', 'NEW').said, /Not ready: sign it with the OLD key too/)
  assert.match(go(fresh, '--key', 'NEW').said, /in use/)
  // Other news than the first time would give two lists that differ.
  writeFileSync(join(d, 'news.txt'), 'Slower\n'); assert.match(go(old, '--key', 'OLD').said, /in use/); writeFileSync(join(d, 'news.txt'), 'Faster\n')
  assert.match(go(old, '--key', 'OLD').said, /Attach every file/)
  assert.deepEqual(readFileSync(join(out, 'windows-x64.txt')).subarray(129), readFileSync(join(out, 'windows-x64.2.txt')).subarray(129))
})

test('the old key can stop, and then only the new list is made', () => {
  const root = during('later', '0.3.0'), f = join(root, 'packaging/release.mjs')
  writeFileSync(f, readFileSync(f, 'utf8').replace(/const OLD = '[0-9a-f]{128}'/, "const OLD = ''")); commit(root)
  const d = releaseFolder('later release', root)
  const r = node(root, 'owner.mjs', ['sign', d], fresh.file)
  assert.ok(r.good, r.said); assert.ok(signedBy(d, fresh.half, 'windows-x64.2.txt')); assert.ok(!existsSync(join(d, 'signed/windows-x64.txt')))
})

test('trust takes only a real key, once, and leaves nothing of the old key in the program', () => {
  const root = checkout('trust', '0.2.0', old.half), before = source(root)
  for (const bad of ['', fresh.half.slice(1), 'ab'.repeat(64), (fresh.half[0] === '1' ? '2' : '1') + fresh.half.slice(1), old.half]) {
    assert.ok(!node(root, 'release.mjs', ['trust', bad]).good, bad); assert.equal(source(root), before)
  }
  assert.ok(node(root, 'release.mjs', ['trust', fresh.half]).good)
  assert.equal(source(root), before.replace(old.half, fresh.half).replace('LIST: &str = ".txt"', 'LIST: &str = ".2.txt"')); assert.ok(!source(root).includes(old.half))
  assert.match(node(root, 'release.mjs', ['trust', stranger.half]).said, /doesn’t have the first key anymore/)
  assert.equal(node(root, 'release.mjs', ['which']).said, '0.2.0 OLD key, NEW key\n')
})

test('a key and a name of the list that don’t belong together stop before a password is asked', () => {
  for (const [i, change] of [(s) => s.replace(old.half, fresh.half), (s) => s.replace('".txt"', '".2.txt"'), (s) => s.replace(`"${old.half}",`, `"${old.half}", "${fresh.half}",`)].entries()) {
    const root = checkout(`bad${i}`, '0.2.0', old.half), after = change(source(root))
    assert.notEqual(after, source(root)); writeFileSync(join(root, 'apps/desktop/src/update/source.rs'), after)
    assert.match(node(root, 'release.mjs', ['which']).said, /^Stopped: KEYS and LIST/)
  }
  // And the real one can be read.
  assert.match(node(join(import.meta.dirname, '..'), 'release.mjs', ['which']).said, /^\d+\.\d+\.\d+ (key|OLD key, NEW key|NEW key)\n$/)
})

test('the other tests of release.mjs also hold after a new key', () => {
  const root = during('others', '0.2.0')
  for (const f of ['test-release-all.mjs', 'test-release-path.mjs']) {
    copyFileSync(join(import.meta.dirname, f), join(root, 'packaging', f))
    const env = { ...process.env }; delete env.NODE_TEST_CONTEXT
    const r = spawnSync(process.execPath, [join(root, 'packaging', f)], { encoding: 'utf8', windowsHide: true, env })
    assert.equal(r.status, 0, r.stdout + r.stderr)
  }
})

test('the window shows every file, names the version and stays in front', { skip }, () => {
  const look = (what) => spawnSync('powershell', ['-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-File', join(import.meta.dirname, 'pick.ps1'), '-What', what, '-Title', 'SAVRION 0.2.0: choose the file of your OLD key', '-Try'], { encoding: 'utf8', windowsHide: true }).stdout
  assert.equal(look('file'), 'OpenFileDialog|SAVRION 0.2.0: choose the file of your OLD key|All files (*.*)|*.*|True')
  assert.equal(look('folder'), 'FolderBrowserDialog|SAVRION 0.2.0: choose the file of your OLD key||True')
})

test('the real window is in front of all others', { skip: skip || (!process.env.GITHUB_ACTIONS && 'only on GitHub: it opens a window') }, () => {
  const code = `
import ctypes, subprocess, sys, time
from ctypes import wintypes as w
u = ctypes.WinDLL('user32')
u.GetWindowLongW.argtypes = [w.HWND, ctypes.c_int]; u.GetWindow.argtypes = [w.HWND, w.UINT]; u.GetWindow.restype = w.HWND
u.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
u.GetWindowThreadProcessId.argtypes = [w.HWND, ctypes.POINTER(w.DWORD)]
each = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
p = subprocess.Popen(sys.argv[1:], stdout=subprocess.PIPE, creationflags=0x08000000)
def find():
    found = []
    def one(h, _):
        pid, name = w.DWORD(), ctypes.create_unicode_buffer(99)
        u.GetWindowThreadProcessId(h, ctypes.byref(pid)); u.GetClassNameW(w.HWND(h), name, 99)
        if pid.value == p.pid and name.value == '#32770' and u.IsWindowVisible(w.HWND(h)): found.append(h)
        return True
    u.EnumWindows(each(one), 0)
    return found[0] if found else None
end = time.time() + 60; h = None
while not h and time.time() < end and p.poll() is None: time.sleep(0.2); h = find()
if not h: p.kill(); sys.exit('no window')
time.sleep(1)
# WS_EX_TOPMOST of the window, and of its owner.
print(bool(u.GetWindowLongW(h, -20) & 8), bool(u.GetWindowLongW(u.GetWindow(h, 4), -20) & 8), flush=True)
while p.poll() is None and time.time() < end: u.PostMessageW(h, 0x10, 0, 0); time.sleep(0.5)
if p.poll() is None: p.kill(); sys.exit('it stayed open')
print(p.stdout.read())
`
  for (const what of ['file', 'folder']) {
    const r = spawnSync('python', ['-I', '-c', code, 'powershell', '-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-File', join(import.meta.dirname, 'pick.ps1'), '-What', what, '-Title', 'SAVRION 0.2.0: a test'], { encoding: 'utf8', windowsHide: true })
    assert.equal(r.status, 0, what + ': ' + r.stderr)
    // Closed without a choice: it says nothing.
    assert.equal(r.stdout.replace(/\s+/g, ' ').trim(), "True True b''", what)
  }
})
