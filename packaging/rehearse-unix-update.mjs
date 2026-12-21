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
import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, openSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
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
let n = 0, app
function env(data) {
  return {
    HOME: home, TMPDIR: tmp + '/', PATH: '/usr/bin:/bin:/usr/sbin:/sbin', LANG: 'C.UTF-8',
    ...(mac ? {} : { DISPLAY: process.env.DISPLAY, XAUTHORITY: process.env.XAUTHORITY ?? '', XDG_RUNTIME_DIR: tmp }),
    ...(appimage && !fuse ? { APPIMAGE_EXTRACT_AND_RUN: '1' } : {}),
    SAVRION_DATA: data, SAVRION_POS: '-6000,60', SAVRION_UPDATES: updates, SAVRION_FAKE_SPEED: '20',
    GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_NOSYSTEM: '1', GIT_TERMINAL_PROMPT: '0',
  }
}
function start() {
  const data = join(top, `data${++n}`); mkdirSync(data, { mode: 0o700 })
  const log = openSync(join(top, `window${n}.txt`), 'a')
  const child = spawn(program, ['--tray', '--fake'], { cwd: home, env: env(data), stdio: ['ignore', log, log] })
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
}

try {
  for (const [m, why] of [['stranger', 'signed by another key'], ['forged', 'changed after it was signed'], ['elsewhere', 'signed for another system'], ['changed', 'naming a file that was changed on the server']]) {
    await step(`a list ${why} is refused, and nothing changes`, async () => {
      mode = m; asked.length = 0; const a = start()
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
    mode = 'good'; asked.length = 0; const a = start(), t = Date.now()
    await until(() => asked.includes(`/${file}`), 'the download')
    await until(() => !alive(a.child), 'the old version ends for the update', 120_000)
    console.log(`    the old version ended ${((Date.now() - t) / 1000).toFixed(1)} s after it started (${a.child.exitCode ?? a.child.signalCode})`)
    await until(() => { try { return fingerprint() === after && !leftovers().length } catch { return false } }, 'the new version in place, and nothing beside it', 120_000)
    if (mac) {
      run('/usr/bin/codesign', ['--verify', '--deep', '--strict', target])
      assert.throws(() => run('/usr/bin/xattr', ['-p', 'com.apple.quarantine', target]), 'no quarantine flag on the new copy')
    }
    // Started again: its next start says that the new version came. On macOS it may run without this test's data folder.
    const again = () => processes().some((p) => p.command.includes(program) && !p.command.includes('--finish-update') && p.pid !== a.child.pid)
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
    asked.length = 0; const a = start()
    await until(() => asked.includes(`/${platform}.txt`), 'it looks')
    await sleep(5000)
    assert(alive(a.child)); assert.deepEqual(asked, [`/${platform}.txt`]); assert.equal(fingerprint(), after)
    await stop()
  }).catch((e) => { tell('newest'); throw e })
  console.log(`The ${platform} update works.`)
} finally {
  server.close(); server.closeAllConnections()
  await stop()
}
