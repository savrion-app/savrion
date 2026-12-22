// Checks what NEW-KEY.cmd and SIGN.cmd do, with keys made here for this test only. Never the release key. No window opens: the
// file window is only built, and the typing happens in a console that Windows keeps out of sight. On GitHub, where nobody looks,
// the file window does open, to see that it is in front.
//   node packaging/test-owner.mjs        (on Windows with python; elsewhere it leaves out what only Windows has)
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
/// The double-click files, the console and the windows are of Windows. The rest is checked everywhere.
const skip = process.platform !== 'win32' && 'only on Windows'
const WORD = 'pretend Password 42', WRONG = 'another Password 17'

/// A checkout with only what signing reads: its version, and the real source.rs with the first key made up.
function checkout(name, version, first) {
  const root = join(top, name), update = join(root, 'apps/desktop/src/update')
  mkdirSync(update, { recursive: true }); mkdirSync(join(root, 'packaging'))
  const from = join(import.meta.dirname, '..'), read = (f) => readFileSync(join(from, f), 'utf8')
  for (const f of ['owner.mjs', 'pick.ps1', 'NEW-KEY.cmd']) copyFileSync(join(import.meta.dirname, f), join(root, 'packaging', f))
  writeFileSync(join(root, 'packaging/release.mjs'), read('packaging/release.mjs').replace(/const OLD = '[0-9a-f]{128}'/, () => `const OLD = '${first}'`))
  writeFileSync(join(root, 'Cargo.toml'), `[workspace.package]\nversion = "${version}"\n`)
  writeFileSync(join(update, 'source.rs'), read('apps/desktop/src/update/source.rs').replace(/"[0-9a-f]{128}"/, () => `"${first}"`).replace(/(const LIST: &str = )"[.\w]+"/, '$1".txt"'))
  return root
}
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
  assert.ok(r.good, r.said)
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
  const root = checkout('node key', '0.1.2', old.half), d = releaseFolder('node key release', '0.1.2'), file = join(folder('node stick'), 'key.txt')
  writeFileSync(file, createPrivateKey({ key: readFileSync(old.file), passphrase: WORD }).export({ type: 'pkcs8', format: 'pem', cipher: 'aes-256-cbc', passphrase: WORD }))
  const r = node(root, 'owner.mjs', ['sign', d], file)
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

test('before the new key: one key signs, one kind of list, as always', () => {
  const root = checkout('before', '0.1.2', old.half), d = releaseFolder('before release', '0.1.2')
  assert.equal(node(root, 'release.mjs', ['which']).said, '0.1.2 key\n')
  const r = node(root, 'owner.mjs', ['sign', d], old.file)
  assert.ok(r.good, r.said); assert.ok(signedBy(d, old.half, 'windows-x64.txt'))
  assert.deepEqual(readdirSync(join(d, 'signed')).sort(), ['Savrion-0.1.2-setup.exe', 'Savrion-macos-arm64.tar.gz', 'macos-arm64.txt', 'windows-x64.txt'])
})

test('SIGN.cmd asks for the old key and then the new one, and every file gets both lists', { skip }, () => {
  const root = during('during', '0.1.3'), d = releaseFolder('Savrion 0.1.3', '0.1.3')
  const r = node(root, 'owner.mjs', ['ready', d]); assert.ok(r.good, r.said); assert.match(r.said, /signs Savrion 0\.1\.3 with the OLD key and the NEW key/)
  assert.match(readFileSync(join(d, 'SIGN.cmd'), 'utf8'), /\r\ntitle SIGN Savrion 0\.1\.3\r\n/)
  const [first, second, stop] = [['The password of the OLD key', WORD], ['The password of the NEW key', WORD], ['Press any key', '']]
  // The second password is wrong: nothing stays, also not what the first key signed.
  const wrong = typed(join(d, 'SIGN.cmd'), both, [first, [second[0], WRONG], stop])
  assert.match(wrong.at(-1), /1 of 2: your OLD key.*2 of 2: your NEW key.*doesn’t open this key.*NOT SIGNED\./)
  assert.deepEqual(readdirSync(d).sort(), ['SIGN.cmd', 'news.txt', 'sign-in'])
  const good = typed(join(d, 'SIGN.cmd'), both, [first, second, stop])
  assert.match(good.at(-1), / SIGNED\. Savrion 0\.1\.3 is signed for 2 of 6 systems, with both keys/); assert.ok(!good.at(-1).includes('NOT SIGNED'))
  for (const s of [...wrong, ...good]) { quiet(s, old.file); quiet(s, fresh.file) }
  assert.deepEqual(readdirSync(join(d, 'signed')).sort(), ['Savrion-0.1.3-setup.exe', 'Savrion-macos-arm64.tar.gz', 'macos-arm64.2.txt', 'macos-arm64.txt', 'windows-x64.2.txt', 'windows-x64.txt'])
  assert.ok(signedBy(d, old.half, 'windows-x64.txt')); assert.ok(!signedBy(d, fresh.half, 'windows-x64.txt'))
  assert.ok(signedBy(d, fresh.half, 'windows-x64.2.txt')); assert.ok(!signedBy(d, old.half, 'windows-x64.2.txt'))
  assert.deepEqual(readdirSync(d).sort(), ['SIGN.cmd', 'news.txt', 'sign-in', 'signed'])
  const again = node(root, 'owner.mjs', ['sign', d], both)
  assert.ok(!again.good); assert.match(again.last, /^NOT SIGNED\. .*earlier time/)
})

test('the wrong key, another file or no file: NOT SIGNED, and nothing is left', () => {
  const root = during('wrong', '0.1.3'), d = releaseFolder('wrong release', '0.1.3')
  for (const [files, why] of [
    [`${fresh.file}|${old.file}`, /this is the NEW key, and the OLD key was asked/], [`${old.file}|${old.file}`, /this is the OLD key, and the NEW key was asked/],
    [`${old.file}|${stranger.file}`, /isn’t in KEYS/], [`${old.file}|${join(old.d, shared)}`, /isn’t a key/], [old.file, /No file was chosen for your NEW key/], ['', /No file was chosen for your OLD key/],
  ]) {
    const r = node(root, 'owner.mjs', ['sign', d], files)
    assert.ok(!r.good); assert.match(r.said, why); assert.match(r.last, /^NOT SIGNED\./)
    assert.deepEqual(readdirSync(d).sort(), ['news.txt', 'sign-in'])
  }
})

test('without the double-click file: one key at a time, and it says when a key is still missing', () => {
  const root = during('by hand', '0.1.3'), d = releaseFolder('by hand release', '0.1.3'), out = join(d, 'signed')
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
  const root = during('later', '0.3.0'), d = releaseFolder('later release', '0.3.0'), f = join(root, 'packaging/release.mjs')
  writeFileSync(f, readFileSync(f, 'utf8').replace(/const OLD = '[0-9a-f]{128}'/, "const OLD = ''"))
  const r = node(root, 'owner.mjs', ['sign', d], fresh.file)
  assert.ok(r.good, r.said); assert.ok(signedBy(d, fresh.half, 'windows-x64.2.txt')); assert.ok(!existsSync(join(d, 'signed/windows-x64.txt')))
})

test('trust takes only a real key, once, and leaves nothing of the old key in the program', () => {
  const root = checkout('trust', '0.1.3', old.half), before = source(root)
  for (const bad of ['', fresh.half.slice(1), 'ab'.repeat(64), (fresh.half[0] === '1' ? '2' : '1') + fresh.half.slice(1), old.half]) {
    assert.ok(!node(root, 'release.mjs', ['trust', bad]).good, bad); assert.equal(source(root), before)
  }
  assert.ok(node(root, 'release.mjs', ['trust', fresh.half]).good)
  assert.equal(source(root), before.replace(old.half, fresh.half).replace('LIST: &str = ".txt"', 'LIST: &str = ".2.txt"')); assert.ok(!source(root).includes(old.half))
  assert.match(node(root, 'release.mjs', ['trust', stranger.half]).said, /doesn’t have the first key anymore/)
  assert.equal(node(root, 'release.mjs', ['which']).said, '0.1.3 OLD key, NEW key\n')
})

test('a key and a name of the list that don’t belong together stop before a password is asked', () => {
  for (const [i, change] of [(s) => s.replace(old.half, fresh.half), (s) => s.replace('".txt"', '".2.txt"'), (s) => s.replace(`"${old.half}",`, `"${old.half}", "${fresh.half}",`)].entries()) {
    const root = checkout(`bad${i}`, '0.1.3', old.half), after = change(source(root))
    assert.notEqual(after, source(root)); writeFileSync(join(root, 'apps/desktop/src/update/source.rs'), after)
    assert.match(node(root, 'release.mjs', ['which']).said, /^Stopped: KEYS and LIST/)
  }
  // And the real one can be read.
  assert.match(node(join(import.meta.dirname, '..'), 'release.mjs', ['which']).said, /^\d+\.\d+\.\d+ (key|OLD key, NEW key|NEW key)\n$/)
})

test('the other tests of release.mjs also hold after a new key', () => {
  const root = during('others', '0.1.3')
  for (const f of ['test-release-all.mjs', 'test-release-path.mjs']) {
    copyFileSync(join(import.meta.dirname, f), join(root, 'packaging', f))
    const env = { ...process.env }; delete env.NODE_TEST_CONTEXT
    const r = spawnSync(process.execPath, [join(root, 'packaging', f)], { encoding: 'utf8', windowsHide: true, env })
    assert.equal(r.status, 0, r.stdout + r.stderr)
  }
})

test('the window shows every file, names the version and stays in front', { skip }, () => {
  const look = (what) => spawnSync('powershell', ['-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-File', join(import.meta.dirname, 'pick.ps1'), '-What', what, '-Title', 'SAVRION 0.1.3: choose the file of your OLD key', '-Try'], { encoding: 'utf8', windowsHide: true }).stdout
  assert.equal(look('file'), 'OpenFileDialog|SAVRION 0.1.3: choose the file of your OLD key|All files (*.*)|*.*|True')
  assert.equal(look('folder'), 'FolderBrowserDialog|SAVRION 0.1.3: choose the file of your OLD key||True')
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
    const r = spawnSync('python', ['-I', '-c', code, 'powershell', '-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-File', join(import.meta.dirname, 'pick.ps1'), '-What', what, '-Title', 'SAVRION 0.1.3: a test'], { encoding: 'utf8', windowsHide: true })
    assert.equal(r.status, 0, what + ': ' + r.stderr)
    // Closed without a choice: it says nothing.
    assert.equal(r.stdout.replace(/\s+/g, ' ').trim(), "True True b''", what)
  }
})
