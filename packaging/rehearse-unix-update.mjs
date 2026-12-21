// The whole self-update of Savrion on macOS or Linux with the real programs, on a disposable GitHub runner:
// download → check → install → restart, and the refusal of lists and files that aren't what the key signed.
//   node packaging/rehearse-unix-update.mjs <platform> <old package> <new package> <engine>
//     <platform>     macos-arm64, macos-x64, linux-x64 (the .tar.gz folder) or linux-x64-appimage
//     <old package>  what is installed first: the .tar.gz of that platform, or the AppImage
//     <new package>  the same of a newer version; Cargo.toml must say that newer version, as for a release
//     <engine>       a savrion-engine of either version, only to stop the engines of this test (`--stop`)
//   node packaging/rehearse-unix-update.mjs --self-test
// Everything is in one new temporary folder: the installed copy, its data, keys made in this run, and a server on 127.0.0.1.
// The window stays hidden (--tray, SAVRION_POS) and the agent is the pretend one. Only processes of that folder are ended.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { createHash, createPrivateKey, randomBytes, sign } from 'node:crypto'
import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, openSync, readFileSync, readdirSync, rmSync, utimesSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { join, resolve } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

const here = import.meta.dirname, root = join(here, '..')
const FILES = {
  'macos-arm64': 'Savrion-macos-arm64.tar.gz', 'macos-x64': 'Savrion-macos-x64.tar.gz',
  'linux-x64': 'Savrion-linux-x64.tar.gz', 'linux-x64-appimage': 'Savrion-linux-x64.AppImage',
}
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex')
function args(list) {
  assert(list.length === 4 && FILES[list[0]], 'Use --self-test, or <platform> <old package> <new package> <engine>')
  return { platform: list[0], old: resolve(list[1]), next: resolve(list[2]), engine: resolve(list[3]) }
}
function disposable(env, platform) {
  assert(env.GITHUB_ACTIONS === 'true' && env.RUNNER_ENVIRONMENT === 'github-hosted', 'This runs only on a disposable GitHub-hosted runner.')
  assert.equal(platform.startsWith('macos') ? 'darwin' : 'linux', process.platform, 'This platform is for another system')
}
/// What `ps` says of the processes of this test: those whose command names its folder (or, for an AppImage that FUSE
/// mounted, that mount of Savrion).
function ours(ps, top, mount = false) {
  return ps.split('\n').map((l) => /^\s*(\d+)\s+(.*)$/.exec(l))
    .filter((m) => m && (m[2].includes(top) || (mount && m[2].includes('/.mount_Savrio')))).map((m) => ({ pid: Number(m[1]), command: m[2] }))
}
/// A list as Savrion reads it (update/release.rs), signed with a test key: the signature in hex, then the JSON.
function list(fields, pem, password) {
  const rest = Buffer.from(JSON.stringify(fields))
  const signature = sign('sha256', rest, { key: createPrivateKey({ key: pem, passphrase: password }), dsaEncoding: 'ieee-p1363' })
  return Buffer.concat([Buffer.from(signature.toString('hex') + '\n'), rest])
}

if (process.argv[2] === '--self-test') {
  assert.throws(() => args([])); assert.throws(() => args(['windows-x64', 'a', 'b', 'c'])); assert.equal(args(['linux-x64', 'a', 'b', 'c']).platform, 'linux-x64')
  assert.throws(() => disposable({}, 'linux-x64'))
  assert.throws(() => disposable({ GITHUB_ACTIONS: 'true', RUNNER_ENVIRONMENT: 'self-hosted' }, 'linux-x64'))
  assert.deepEqual(ours('  12 /tmp/sav-a/Savrion/savrion --tray\n 13 /usr/bin/other\n14 /tmp/sav-b/savrion', '/tmp/sav-a'), [{ pid: 12, command: '/tmp/sav-a/Savrion/savrion --tray' }])
  const { generateKeyPairSync, verify } = await import('node:crypto')
  const { privateKey, publicKey } = generateKeyPairSync('ec', { namedCurve: 'P-256' })
  const pem = privateKey.export({ type: 'pkcs8', format: 'pem', cipher: 'aes-256-cbc', passphrase: 'only a self test' })
  const made = list({ what: 'savrion linux-x64' }, pem, 'only a self test'), end = made.indexOf(10)
  assert(verify('sha256', made.subarray(end + 1), { key: publicKey, dsaEncoding: 'ieee-p1363' }, Buffer.from(made.subarray(0, end).toString(), 'hex')))
  console.log('Unix update rehearsal guard checks passed. Nothing was started.')
  process.exit(0)
}

const { platform, old, next, engine } = args(process.argv.slice(2))
disposable(process.env, platform)
const mac = platform.startsWith('macos'), appimage = platform === 'linux-x64-appimage', file = FILES[platform]
const version = /\[workspace\.package\][^[]*?\nversion = "(.+?)"/.exec(readFileSync(join(root, 'Cargo.toml'), 'utf8').replace(/\r/g, ''))?.[1]
assert(version, 'Cargo.toml has no version')
// A short path: macOS limits the length of the engine's socket path.
const top = mkdtempSync(mac ? '/private/tmp/sav-' : '/tmp/sav-'), home = join(top, 'home'), tmp = join(top, 'tmp'), web = join(top, 'web'), keys = join(top, 'keys')
for (const d of [home, tmp, web, keys]) mkdirSync(d, { mode: 0o700 })
const place = join(top, mac ? 'Applications' : 'apps'); mkdirSync(place)
/// The installed copy, as install.sh or a user puts it, and the program in it.
const target = join(place, mac ? 'Savrion.app' : appimage ? 'Savrion.AppImage' : 'Savrion')
const program = mac ? join(target, 'Contents/MacOS/savrion') : appimage ? target : join(target, 'savrion')
const step = async (name, f) => { const t = Date.now(); await f(); console.log(`ok  ${name} (${((Date.now() - t) / 1000).toFixed(1)} s)`) }
const until = async (f, what, ms = 90_000) => { for (const t = Date.now(); ; await sleep(200)) { const v = await f(); if (v) return v; if (Date.now() - t > ms) throw new Error('Waited too long for: ' + what) } }
const run = (cmd, a, opts = {}) => execFileSync(cmd, a, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], ...opts })
// FUSE when the runner has it, as on a desktop; otherwise the runtime unpacks the AppImage into TMPDIR, in this test's folder.
const fuse = appimage && existsSync('/dev/fuse') && ['/usr/bin/fusermount3', '/bin/fusermount3', '/usr/bin/fusermount', '/bin/fusermount'].some(existsSync)
if (appimage) console.log(`    AppImage runs ${fuse ? 'mounted with FUSE' : 'unpacked (no FUSE)'}`)
const processes = () => ours(run('ps', ['-axo', 'pid=,command=']), top, fuse).filter((p) => p.pid !== process.pid)

/// The installed copy: what it is now, by the bytes that matter.
function fingerprint() {
  if (mac) return [sha(readFileSync(program)), sha(readFileSync(join(target, 'Contents/MacOS/savrion-engine'))), readFileSync(join(target, 'Contents/Info.plist'), 'utf8')].join()
  if (appimage) return sha(readFileSync(target))
  return ['savrion', 'savrion-engine'].map((f) => sha(readFileSync(join(target, f)))).join()
}
/// Unpacks a package into an empty folder; returns what takes the place of the installed copy.
function unpack(pkg, into) {
  mkdirSync(into)
  if (appimage) { const f = join(into, 'Savrion.AppImage'); copyFileSync(pkg, f); chmodSync(f, 0o755); return f }
  run('tar', ['-xzf', pkg, '-C', into])
  const name = mac ? 'Savrion.app' : 'Savrion'
  assert(existsSync(join(into, name)), `${pkg} holds ${readdirSync(into).join(', ')}`)
  return join(into, name)
}
const oldCopy = unpack(old, join(top, 'old')), newCopy = unpack(next, join(top, 'new'))
const install = () => { rmSync(target, { recursive: true, force: true }); cpSync(oldCopy, target, { recursive: true, verbatimSymlinks: true }) }
install()
const before = fingerprint()
const after = (() => { rmSync(target, { recursive: true }); cpSync(newCopy, target, { recursive: true, verbatimSymlinks: true }); const f = fingerprint(); install(); return f })()
assert.notEqual(before, after, 'the two packages are the same')

// ---- keys made here, and the lists
const password = randomBytes(18).toString('hex')
const node = (...a) => run(process.execPath, [join(here, 'release.mjs'), ...a], { env: { ...process.env, SAVRION_KEY_PASSWORD: password } })
const key = node('key', join(keys, 'test.pem')).trim().split('\n').at(-1).trim(), other = node('key', join(keys, 'other.pem')).trim().split('\n').at(-1).trim()
assert.match(key, /^[0-9a-f]{128}$/); assert.notEqual(key, other)
assert(!readFileSync(join(root, 'apps/desktop/src/update/source.rs'), 'utf8').includes(key), 'the test key is not a real one')
const news = join(top, 'news.txt'); writeFileSync(news, `- Savrion ${version}, rehearsed with a test key.\n`)
const files = join(top, 'files'); mkdirSync(files); copyFileSync(next, join(files, file))
const signAll = (name, pem, pub) => node('sign-all', files, join(keys, pem), news, '--public', pub, '--out', join(web, name))
signAll('good', 'test.pem', key); signAll('stranger', 'other.pem', other)
const good = readFileSync(join(web, 'good', `${platform}.txt`)), fields = JSON.parse(good.subarray(good.indexOf(10) + 1))
assert.equal(fields.version, version); assert.equal(fields.what, `savrion ${platform}`)
const variant = (name, listBytes, change) => {
  mkdirSync(join(web, name)); writeFileSync(join(web, name, `${platform}.txt`), listBytes)
  const b = readFileSync(join(web, 'good', file)); change?.(b); writeFileSync(join(web, name, file), b)
}
// Signed, then changed: the signature is of another list.
variant('forged', Buffer.from(good.toString('latin1').replace(`"${version}"`, '"9.9.9"'), 'latin1'))
// Signed well, and then the file was changed on the server, but not its size.
variant('changed', good, (b) => { b[b.length - 9] ^= 1 })
// Signed by the right key, but for another system.
variant('elsewhere', list({ ...fields, what: mac ? 'savrion linux-x64' : 'savrion macos-arm64' }, readFileSync(join(keys, 'test.pem')), password))

let mode = 'good'; const asked = []
const server = createServer((q, a) => {
  asked.push(q.url)
  if (![`/${platform}.txt`, `/${file}`].includes(q.url)) return a.writeHead(404).end()
  const bytes = readFileSync(join(web, mode, q.url.slice(1))); a.writeHead(200, { 'content-length': bytes.length }).end(bytes)
})
await new Promise((r) => server.listen(0, '127.0.0.1', r))
const updates = `http://127.0.0.1:${server.address().port}/ ${key} 300`

// ---- the program, hidden, with its own data
// curl as Savrion finds it: the real one, and a line in curl.txt for each call and how it ended.
const tools = join(top, 'bin'), curlLog = join(top, 'curl.txt'); mkdirSync(tools)
writeFileSync(join(tools, 'curl'), `#!/bin/sh\necho "start $*" >> '${curlLog}'\n/usr/bin/curl "$@"\ns=$?\necho "exit $s" >> '${curlLog}'\nexit $s\n`, { mode: 0o755 })
const curls = () => { try { return readFileSync(curlLog, 'utf8').trim() } catch { return '' } }
// Linux: a private session bus and software drawing, as packaging/linux/smoke_x11.py starts WebKitGTK on a virtual screen.
let bus = null, busAddress = ''
if (!mac && existsSync('/usr/bin/dbus-daemon')) {
  busAddress = 'unix:path=' + join(top, 'bus')
  bus = spawn('/usr/bin/dbus-daemon', ['--session', '--nofork', '--nopidfile', '--address=' + busAddress], { stdio: 'ignore' })
  await until(() => existsSync(join(top, 'bus')), 'the session bus', 10_000)
}
// A window manager on the virtual screen, so that a window can be closed as a user closes it (Linux).
let wm = null
if (!mac && existsSync('/usr/bin/openbox')) wm = spawn('/usr/bin/openbox', [], { stdio: 'ignore', env: { ...process.env, HOME: home } })
let n = 0, app, flags = ['--tray']
function env(data) {
  return {
    HOME: home, TMPDIR: tmp + '/', PATH: `${tools}:/usr/bin:/bin:/usr/sbin:/sbin`, LANG: 'C.UTF-8',
    ...(mac ? {} : { DISPLAY: process.env.DISPLAY, XAUTHORITY: process.env.XAUTHORITY ?? '', XDG_RUNTIME_DIR: tmp, GDK_BACKEND: 'x11', LIBGL_ALWAYS_SOFTWARE: '1', ...(busAddress ? { DBUS_SESSION_BUS_ADDRESS: busAddress } : {}) }),
    ...(appimage && !fuse ? { APPIMAGE_EXTRACT_AND_RUN: '1' } : {}),
    SAVRION_DATA: data, SAVRION_POS: '-6000,60', SAVRION_UPDATES: updates, SAVRION_FAKE_SPEED: '20',
    GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_NOSYSTEM: '1', GIT_TERMINAL_PROMPT: '0',
  }
}
function start(how = flags) {
  const data = join(top, `data${++n}`); mkdirSync(data, { mode: 0o700 })
  const log = openSync(join(top, `window${n}.txt`), 'a')
  const child = spawn(program, [...how, '--fake'], { cwd: home, env: env(data), stdio: ['ignore', log, log] })
  app = { child, data, log: join(top, `window${n}.txt`) }
  return app
}
const alive = (c) => c.exitCode === null && c.signalCode === null
/// Ends what this test started: its engines first, as setup does, then everything else that runs from its folder.
async function stop() {
  for (const d of readdirSync(top).filter((d) => /^data\d+$/.test(d))) {
    try { run(engine, ['--stop'], { env: env(join(top, d)), timeout: 30_000 }) } catch { /* none ran */ }
  }
  for (let i = 0; i < 20 && processes().length; i++) { for (const { pid } of processes()) try { process.kill(pid, i < 10 ? 'SIGTERM' : 'SIGKILL') } catch { /* gone */ } await sleep(300) }
}
const state = (data) => { try { return JSON.parse(readFileSync(join(data, 'update/state.json'), 'utf8')) } catch { return null } }
const leftovers = () => readdirSync(place).filter((f) => f.startsWith('.'))
function tell(why) {
  const say = (f) => { try { return readFileSync(f, 'utf8').slice(-3000) } catch { return '-' } }
  console.log(`--- ${why}\nasked: ${asked.join(' ')}\nupdate folder: ${app && existsSync(join(app.data, 'update')) ? readdirSync(join(app.data, 'update')).join(' ') : '-'}`)
  console.log(`state: ${app && JSON.stringify(state(app.data))}\nbeside: ${leftovers().join(' ')}\nprocesses:\n${processes().map((p) => `${p.pid} ${p.command}`).join('\n')}`)
  for (const f of ['engine.log', 'outside.txt']) if (app && existsSync(join(app.data, f))) console.log(`${f}:\n${say(join(app.data, f))}`)
  if (app) console.log(`window:\n${say(app.log)}`)
  console.log(`curl:\n${curls() || 'never called'}`)
  if (app) console.log(`data folder: ${readdirSync(app.data).join(' ')}`)
}
/// Opens the window of a Savrion that runs in the tray, as a second start does (linux_reopen.rs).
const reopen = (a) => { const f = join(a.data, 'window.lock'), now = new Date(); utimesSync(f, now, now) }
/// Closes the window as a user does, so that it goes to the tray. Linux: the window manager. macOS: System Events.
function hide(a) {
  if (mac) return run('/usr/bin/osascript', ['-e', `tell application "System Events" to tell (first process whose unix id is ${a.child.pid}) to click (first button of window 1 whose subrole is "AXCloseButton")`])
  return run('/usr/bin/wmctrl', ['-c', 'Savrion'], { env: { ...process.env } })
}
/// Whether it asked for the list within `ms`.
const looks = async (ms) => { try { await until(() => asked.includes(`/${platform}.txt`), 'a look', ms); return true } catch { return false } }

try {
  await step('how a hidden start looks for updates', async () => {
    mode = 'stranger'; asked.length = 0
    let a = start(['--tray']); const tray = await looks(30_000)
    console.log(`    started in the tray: ${tray ? 'it looked by itself' : 'it did not look within 30 s'}; curl: ${curls() || 'never called'}`)
    console.log(`    its data folder then: ${readdirSync(a.data).join(' ')}`)
    if (!tray && !mac) {
      reopen(a); const shown = await looks(45_000)
      console.log(`    after its window was opened from the tray: ${shown ? 'it looked' : 'it still did not look'}; curl: ${curls() || 'never called'}`)
      if (shown) { flags = ['--tray', 'reopen'] }
    }
    await stop()
    if (!tray && flags[1] !== 'reopen') {
      asked.length = 0; a = start([]); const visible = await looks(60_000)
      console.log(`    started with its window open: ${visible ? 'it looked by itself' : 'it did not look within 60 s'}; curl: ${curls() || 'never called'}`)
      await stop()
      if (!visible) { tell('no look at all'); throw new Error('Savrion never looked for an update') }
      flags = []
    }
    flags = flags.filter((f) => f !== 'reopen').concat(flags.includes('reopen') ? ['reopen'] : [])
    console.log(`    the rest runs with: ${flags.includes('reopen') ? 'a start in the tray, then the window opened' : flags.length ? 'a start in the tray' : 'the window open'}`)
  })
  const opened = (a) => { if (flags.includes('reopen')) setTimeout(() => reopen(a), 2000) ; return a }
  const begin = () => opened(start(flags.filter((f) => f !== 'reopen')))
  for (const [m, why] of [['stranger', 'signed by another key'], ['forged', 'changed after it was signed'], ['elsewhere', 'signed for another system'], ['changed', 'naming a file that was changed on the server']]) {
    await step(`a list ${why} is refused, and nothing changes`, async () => {
      mode = m; asked.length = 0; const a = begin()
      await until(() => asked.includes(`/${platform}.txt`), 'it looks by itself')
      if (m === 'changed') await until(() => asked.includes(`/${file}`), 'the download')
      await sleep(5000)
      assert(alive(a.child), 'the app still runs')
      assert.deepEqual(asked.filter((u) => u !== `/${platform}.txt`), m === 'changed' ? [`/${file}`] : [], 'it fetched nothing else')
      const folder = join(a.data, 'update')
      assert.deepEqual(existsSync(folder) ? readdirSync(folder).filter((f) => f !== 'state.json') : [], [], 'nothing of it is kept')
      assert.equal(state(a.data)?.tried ?? null, null, 'no install was tried')
      assert.equal(fingerprint(), before); assert.deepEqual(leftovers(), [])
      await stop()
    }).catch((e) => { tell(m); throw e })
  }
  await step(`the old version downloads ${version}, checks it, installs it and starts it again`, async () => {
    mode = 'good'; asked.length = 0; const a = begin(), t = Date.now()
    await until(() => asked.includes(`/${file}`), 'the download')
    if (!flags.length || flags.includes('reopen')) {
      // Its window is open, and it installs once the window has been away a while: close it as a user does.
      await until(() => existsSync(join(a.data, 'update/ready.txt')), 'the download is checked and kept')
      await sleep(1000); hide(a); console.log('    the window was closed to the tray')
    }
    await until(() => !alive(a.child), 'the old version ends for the update', 120_000)
    console.log(`    the old version ended ${((Date.now() - t) / 1000).toFixed(1)} s after it started (${a.child.exitCode ?? a.child.signalCode})`)
    await until(() => { try { return fingerprint() === after && !leftovers().length } catch { return false } }, 'the new version in place, and nothing beside it', 120_000)
    if (mac) {
      run('/usr/bin/codesign', ['--verify', '--deep', '--strict', target])
      assert.throws(() => run('/usr/bin/xattr', ['-p', 'com.apple.quarantine', target]), 'no quarantine flag on the new copy')
    }
    // Started again: its next start says that the new version came. On macOS it may run without this test's data folder.
    const again = () => processes().some((p) => (p.command === program || p.command.startsWith(program + ' ')) && !p.command.includes('--finish-update') && p.pid !== a.child.pid)
    const came = await until(() => state(a.data)?.done ?? (mac && again() && 'running'), 'the new version runs', 120_000)
    console.log(`    started again ${((Date.now() - t) / 1000).toFixed(1)} s after the old one: ${JSON.stringify(came)}`)
    if (came === 'running') {
      // macOS opens it again through `open`, which doesn't pass this test's data folder on. So this test opens it once more.
      console.log('    it runs again, but not with this test\'s data folder: started once more with it')
      await stop(); app = { ...a, child: spawn(program, ['--tray', '--fake'], { cwd: home, env: env(a.data), stdio: 'ignore' }) }
    }
    const done = await until(() => state(a.data)?.done, 'it says that the update came')
    assert.equal(done.version, version); assert.equal(state(a.data).tried ?? null, null)
    assert.deepEqual(asked.filter((u) => u === `/${file}`), [`/${file}`], 'downloaded once')
    await stop()
  }).catch((e) => { tell('good'); throw e })
  await step(`${version} finds no newer version in the same list`, async () => {
    asked.length = 0; const a = begin()
    await until(() => asked.includes(`/${platform}.txt`), 'it looks')
    await sleep(5000)
    assert(alive(a.child)); assert.deepEqual(asked, [`/${platform}.txt`]); assert.equal(fingerprint(), after)
    await stop()
  }).catch((e) => { tell('newest'); throw e })
  console.log(`The ${platform} update works.`)
} finally {
  server.close(); server.closeAllConnections()
  await stop(); wm?.kill(); bus?.kill()
}
