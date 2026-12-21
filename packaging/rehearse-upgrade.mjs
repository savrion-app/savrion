// The upgrade from the public first beta (0.1.0) to this version, with both real installers, on a disposable GitHub runner.
// It installs 0.1.0 into the runner's own profile, so it refuses to run anywhere else.
//   node packaging/rehearse-upgrade.mjs --via installer <Savrion-0.1.0-setup.exe> <new setup.exe> <folder with the new programs>
//     a user runs the new installer over 0.1.0
//   node packaging/rehearse-upgrade.mjs --via updater <Savrion-0.1.0-setup.exe> <new setup.exe> <folder with the new programs>
//     0.1.0's own updater finds a list signed by a key made in this run, refuses a wrongly signed or changed one,
//     then downloads, checks, installs and restarts into the new version
//   node packaging/rehearse-upgrade.mjs --self-test     checks the guards; starts nothing
// Both end with the same checks: data format 1 → 2 one way, the automatic backup next to the data folder, every task and chat
// as it was, and the new window starts. Windows stay off screen (SAVRION_POS), the agent is the pretend one, and it ends only
// processes that run from the folder it installed. No real update key is used: the test key is made here and thrown away.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { createHash, randomBytes } from 'node:crypto'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { createConnection } from 'node:net'
import { basename, dirname, join, resolve } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

const here = import.meta.dirname, root = join(here, '..')
// The public v0.1.0 release: its installer, and the two programs it installs.
const OLD_SETUP = '1d81350ca8aff3dfacc8a1a05b547dca0947d67390a85453e8c12d838935f23f'
const OLD = {
  'savrion.exe': 'b769d592cd953de63bdf5db6dbb9b50f7a8b5c23d184a599e7a2cd2f5f854085',
  'savrion-engine.exe': '2be3e964349a39c4b7008c4b56d0509d58d4552d988db0817a76e2b1a7df0e00',
}
const PROGRAMS = Object.keys(OLD)
// Not in a backup (crates/engine/src/backup.rs LEFT_OUT), and what only the backup adds.
const LEFT_OUT = new Set(['accounts', 'ready', 'copies', 'snaps', 'mirrors', 'aside', 'trash', 'webview', 'browser', 'update', 'lock',
  'engine.lock', 'window.lock', 'engine.address', 'engine.sock', 'engine.log', 'backup.json', 'backup-needed.txt', 'backing-up.txt'])
const ADDED = new Set(['backup.json', 'backup-id'])
// What the window keeps in the data folder. The new window may write them before its engine makes the backup.
const WINDOW = new Set(['window.name', 'windows.json', 'startup.txt', 'outside.txt'])
const POS = '-30000,-30000'
const NO_UPDATES = '0'.repeat(128)

const sha = (bytes) => createHash('sha256').update(bytes).digest('hex')
const version = /\[workspace\.package\][^[]*?\nversion = "(.+?)"/.exec(readFileSync(join(root, 'Cargo.toml'), 'utf8').replace(/\r/g, ''))?.[1]
assert(version && version !== '0.1.0', 'Cargo.toml needs a version after 0.1.0')
/// The version that Windows shows, as packaging/release.mjs reads it.
function exeVersion(bytes) {
  const at = bytes.indexOf(Buffer.from('bd04effe', 'hex')); assert(at > 0 && at < 1e6, 'no version resource')
  return [bytes.readUInt16LE(at + 10), bytes.readUInt16LE(at + 8), bytes.readUInt16LE(at + 14)].join('.')
}
function args(list) {
  assert(list.length === 5 && list[0] === '--via' && ['installer', 'updater'].includes(list[1]),
    'Use --self-test, or --via installer|updater <0.1.0 setup> <new setup> <folder with the new programs>')
  return { via: list[1], oldSetup: resolve(list[2]), newSetup: resolve(list[3]), programs: resolve(list[4]) }
}
function disposable(env) {
  assert(env.GITHUB_ACTIONS === 'true' && env.RUNNER_ENVIRONMENT === 'github-hosted' && env.RUNNER_TEMP,
    'This installs Savrion into the profile of this computer. It runs only on a disposable GitHub-hosted runner.')
}
/// The engine's address: a pipe of its own and a secret, nothing else.
function checkAddress(address) {
  const [pipe, secret, end, ...extra] = address.split('\n')
  assert(/^\\\\\.\\pipe\\savrion-[a-f0-9]{32}$/.test(pipe) && /^[a-f0-9]{32}$/.test(secret) && end === '' && !extra.length, 'Unexpected engine address')
  return { pipe, secret }
}
function marker(text, format, by) {
  assert.deepEqual(JSON.parse(text), { format, by })
}

if (process.argv[2] === '--self-test') {
  assert.throws(() => disposable({}))
  assert.throws(() => disposable({ GITHUB_ACTIONS: 'true', RUNNER_ENVIRONMENT: 'self-hosted', RUNNER_TEMP: 'x' }))
  disposable({ GITHUB_ACTIONS: 'true', RUNNER_ENVIRONMENT: 'github-hosted', RUNNER_TEMP: 'x' })
  for (const bad of [[], ['--via', 'both', 'a', 'b', 'c'], ['--via', 'installer', 'a', 'b'], ['--real', 'installer', 'a', 'b', 'c']]) assert.throws(() => args(bad))
  assert.equal(args(['--via', 'updater', 'a', 'b', 'c']).via, 'updater')
  const sample = 'a'.repeat(32)
  checkAddress(`\\\\.\\pipe\\savrion-${sample}\n${sample}\n`)
  assert.throws(() => checkAddress(`\\\\other\\pipe\\savrion-${sample}\n${sample}\n`))
  marker('{"format":1,"by":"0.1.0"}', 1, '0.1.0'); assert.throws(() => marker('{"format":2,"by":"0.1.0"}', 1, '0.1.0'))
  const exe = Buffer.alloc(64); Buffer.from('bd04effe', 'hex').copy(exe, 8); exe.writeUInt16LE(0, 18); exe.writeUInt16LE(1, 16); exe.writeUInt16LE(1, 22)
  assert.equal(exeVersion(exe), '0.1.1')
  console.log('Upgrade rehearsal guard checks passed. Nothing was installed or started.')
  process.exit(0)
}

disposable(process.env)
assert.equal(process.platform, 'win32')
const { via, oldSetup, newSetup, programs } = args(process.argv.slice(2))
const local = process.env.LOCALAPPDATA, dir = join(local, 'Programs', 'Savrion'), data = join(local, 'Savrion')
const top = mkdtempSync(join(process.env.RUNNER_TEMP, 'rehearse-')), sandbox = join(top, 'sandbox'), keep = join(top, 'v0.1.0')
mkdirSync(sandbox); mkdirSync(keep)
const step = async (name, f) => { const t = Date.now(); await f(); console.log(`ok  ${name} (${((Date.now() - t) / 1000).toFixed(1)} s)`) }
const until = async (f, what, ms = 60_000) => { for (const t = Date.now(); ; await sleep(100)) { const v = await f(); if (v) return v; if (Date.now() - t > ms) throw new Error('Waited too long for: ' + what) } }
const ended = (c, ms = 300_000) => new Promise((ok, no) => {
  const timer = setTimeout(() => no(new Error('Did not end: ' + c.pid)), ms)
  c.once('exit', (code) => { clearTimeout(timer); ok(code) }); c.once('error', (e) => { clearTimeout(timer); no(e) })
})
const isolated = {
  HOME: sandbox, GIT_CONFIG_GLOBAL: join(sandbox, 'no-git-config'), GIT_CONFIG_NOSYSTEM: '1', GIT_TERMINAL_PROMPT: '0', SAVRION_FAKE_SPEED: '50',
}

/// Processes that run from the installed folder: only what this rehearsal installed and started.
function running() {
  const out = execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
    "$f = [IO.Path]::GetFullPath($env:REHEARSE_DIR).TrimEnd('\\') + '\\'; ConvertTo-Json -Compress -InputObject @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($f, [StringComparison]::OrdinalIgnoreCase) } | ForEach-Object { @{ pid = [int]$_.ProcessId; path = $_.ExecutablePath } })"],
  { env: { ...process.env, REHEARSE_DIR: dir }, windowsHide: true, encoding: 'utf8' }).trim()
  return out ? JSON.parse(out) : []
}
async function endAll() {
  for (let i = 0; i < 3; i++) {
    for (const { pid } of running()) try { process.kill(pid) } catch { /* gone */ }
    await sleep(500)
  }
  await until(() => !running().length, 'nothing runs from the installed folder', 30_000)
  for (const f of ['engine.address', 'engine.sock']) rmSync(join(data, f), { force: true })
}
/// The window goes, and the engine stops as setup stops it, so that it writes what it holds.
async function quit(w) {
  w?.kill()
  for (const { pid, path } of running()) try { if (basename(path).toLowerCase() === 'savrion.exe') process.kill(pid) } catch { /* gone */ }
  try { execFileSync(join(dir, 'savrion-engine.exe'), ['--stop'], { windowsHide: true, stdio: 'ignore', timeout: 60_000, env: { ...process.env, SAVRION_DATA: data } }) } catch { /* none ran */ }
  await endAll()
}
const installed = () => Object.fromEntries(PROGRAMS.map((f) => { try { return [f, sha(readFileSync(join(dir, f)))] } catch { return [f, null] } }))
const fresh = Object.fromEntries(PROGRAMS.map((f) => [f, sha(readFileSync(join(programs, f)))]))
const setup = (file, ...how) => spawn(file, ['/S', ...how], { windowsHide: true, stdio: 'ignore' })

// ---- the engine, alone, over its pipe (frames as crates/engine/src/frame.rs)
function client(socket) {
  let buffer = Buffer.alloc(0), id = 0
  const stream = socket[Symbol.asyncIterator]()
  async function take(n) {
    while (buffer.length < n) { const { done, value } = await stream.next(); assert(!done, 'Engine disconnected'); buffer = Buffer.concat([buffer, value]) }
    const bytes = buffer.subarray(0, n); buffer = buffer.subarray(n); return bytes
  }
  async function next() { const n = (await take(4)).readUInt32LE(); assert(n > 0 && n < 64 << 20); return JSON.parse((await take(n)).toString()) }
  async function ask(cmd, a = {}) {
    const body = Buffer.from(JSON.stringify({ id: ++id, cmd, args: a })), size = Buffer.alloc(4); size.writeUInt32LE(body.length)
    socket.write(Buffer.concat([size, body]))
    for (;;) {
      const msg = await next()
      // Pushes (changes, chat events of a chat that was read) come in between; only this reply counts.
      if (msg.t !== 'reply' || msg.id !== id) continue
      assert(msg.result.ok, `${cmd} failed: ${JSON.stringify(msg.result)}`)
      return msg.result.ok
    }
  }
  return { ask, next }
}
/// `v`: the protocol of that engine. `refused`: the version that the engine must name when it refuses the data.
async function session(engine, v, folder, visit, refused) {
  const address = join(folder, 'engine.address'); assert(!existsSync(address))
  const child = spawn(engine, ['--fake', '--idle', '60'], { cwd: sandbox, windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, ...isolated, SAVRION_DATA: folder, SAVRION_POS: POS } })
  let socket, closed = false, stderr = ''
  child.stderr.setEncoding('utf8').on('data', (c) => { stderr = (stderr + c).slice(-4096) })
  const gone = new Promise((ok) => { child.once('error', () => ok(-1)); child.once('close', (code) => { closed = true; ok(code) }) })
  const timer = setTimeout(() => { socket?.destroy(); if (!closed) child.kill() }, 120_000)
  try {
    if (refused) { assert.equal(await gone, 1, 'the older engine must refuse'); assert(stderr.includes('Your chats were last used by Savrion ' + refused), stderr); return }
    await until(() => { assert(!closed, 'Engine ended before it listened: ' + stderr); return existsSync(address) }, 'the engine address')
    const { pipe, secret } = checkAddress(readFileSync(address, 'utf8'))
    socket = createConnection(pipe)
    const { ask, next } = client(socket)
    assert.equal((await ask('hello', { v, secret })).is, 'done')
    const { snapshot } = await next()
    const result = await visit(ask, snapshot)
    while ((await ask('engine.calm')).calm.works.length) await sleep(50)
    assert.equal((await ask('engine.stop')).is, 'done')
    assert.equal(await gone, 0)
    return result
  } finally { clearTimeout(timer); socket?.destroy(); if (!closed && child.exitCode === null) child.kill(); await gone }
}
/// One request at a time: the pipe client reads replies in order, so requests must not overlap.
async function inTurn(list, f) { const all = []; for (const x of list) all.push(await f(x)); return all }
async function chat(ask, task, reply) {
  for (const t = Date.now(); ; await sleep(50)) {
    const { events, more } = await ask('chat.read', { chat: task.chat, limit: 200 })
    assert.equal(more, false)
    if (reply && !events.some((e) => e.type === 'turn.done')) { assert(Date.now() - t < 30_000, 'The pretend agent did not finish'); continue }
    if (reply) assert(events.some((e) => e.type === 'message.agent' && e.data.text === reply), 'missing reply ' + reply)
    return events
  }
}
const same = ['id', 'project', 'chat', 'title', 'agent', 'setting', 'created']
const pick = (t) => ({ ...Object.fromEntries(same.map((k) => [k, t[k]])), queue: t.queue })
/// The new version may add fields with their defaults; every field that 0.1.0 saved must be the same.
function holds(old, now, what) {
  if (old && typeof old === 'object') {
    assert(now && typeof now === 'object' && Array.isArray(old) === Array.isArray(now), what)
    if (Array.isArray(old)) assert.equal(now.length, old.length, what)
    for (const k of Object.keys(old)) holds(old[k], now[k], `${what}.${k}`)
  } else assert.deepEqual(now, old, what)
}
/// Every file of a folder and its SHA-256, without what a backup leaves out at its top.
function hashes(folder, skip = LEFT_OUT) {
  const all = {}
  const walk = (rel) => {
    for (const e of readdirSync(join(folder, rel), { withFileTypes: true })) {
      const r = join(rel, e.name); if (!rel && skip.has(e.name)) continue
      if (e.isDirectory()) walk(r); else if (e.isFile()) all[r] = sha(readFileSync(join(folder, r)))
    }
  }
  walk('')
  return all
}

// ---- the window, off screen, read over WebView2's own port
const { cdp } = await import('../ui/test/window/kit.mjs')
const portFile = join(data, 'webview', 'EBWebView', 'DevToolsActivePort')
function windowEnv(updates) {
  return { ...process.env, ...isolated, SAVRION_DATA: data, SAVRION_POS: POS, SAVRION_UPDATES: updates,
    WEBVIEW2_USER_DATA_FOLDER: join(data, 'webview'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --disable-background-networking' }
}
async function page() {
  let port
  const p = await cdp(() => { port = Number(readFileSync(portFile, 'utf8').split('\n')[0]); return port },
    (t) => /^https?:\/\/tauri\.localhost\//.test(t.url) && !t.url.includes('?chat=') && t.webSocketDebuggerUrl?.startsWith(`ws://127.0.0.1:${port}/`))
  await p.until(() => !!window.__TAURI_INTERNALS__?.invoke, 'the bridge', 40_000)
  assert.equal(await p.run(() => window.__TAURI_INTERNALS__.invoke('data_folder')), data, 'a different data folder')
  await p.until(`document.querySelector('textarea')`, 'the window', 60_000)
  p.say = (what = { do: 'state' }) => p.run((w) => window.__TAURI_INTERNALS__.invoke('updates', { what: w }), what)
  return p
}
/// What the sidebar shows of the saved tasks. Logged, the engine's own answer below is what counts.
async function shown(p, tasks) {
  const text = await p.until(`(() => { const t = document.body.innerText; return ${JSON.stringify(tasks.map((t) => t.title))}.every((x) => t.includes(x)) && t })()`, 'the saved tasks in the window', 20_000).catch(() => null)
  console.log(text ? `    the window lists all ${tasks.length} saved tasks` : '    not every title is in the window text (collapsed?); the engine check below decides')
}

let p, server
const problemOf = (s) => typeof s.problem === 'string' ? s.problem : s.problem?.text ?? null
try {
  let before, files
  await step('the real 0.1.0 installer installs the first beta', async () => {
    assert.equal(sha(readFileSync(oldSetup)), OLD_SETUP, 'not the public v0.1.0 installer')
    assert.equal(exeVersion(readFileSync(newSetup)), version, 'the new installer has another version')
    assert(!existsSync(dir) && !existsSync(data), 'this runner already has Savrion')
    assert.equal(await ended(setup(oldSetup)), 0)
    assert.deepEqual(installed(), OLD)
    assert(existsSync(join(dir, 'uninstall.exe')))
    for (const f of PROGRAMS) cpSync(join(dir, f), join(keep, f))
  })
  await step('0.1.0 with its pretend agent saves two chats and a project task (data format 1)', async () => {
    mkdirSync(data)
    const shop = join(top, 'shop'); mkdirSync(shop); writeFileSync(join(shop, 'a.txt'), 'a\n')
    const git = (...a) => execFileSync('git', a, { cwd: shop, windowsHide: true, stdio: 'ignore', env: { ...process.env, ...isolated } })
    git('init', '-q', '-b', 'main'); git('-c', 'user.name=T', '-c', 'user.email=t@example.com', 'add', '-A'); git('-c', 'user.name=T', '-c', 'user.email=t@example.com', 'commit', '-q', '-m', 'Start')
    const start = { project: '', agent: 'fake', files: [], setting: 'ask_me', works: 'alone', account: '' }
    before = await session(join(dir, 'savrion-engine.exe'), 1, data, async (ask) => {
      const one = (await ask('task.start', { ...start, text: 'say: Saved reply' })).task
      await chat(ask, one, 'Saved reply')
      const held = { text: 'Wait for tomorrow', files: [], when: 'when_done', until: new Date(Date.now() + 86_400_000).toISOString() }
      assert.equal((await ask('task.send', { task: one.id, ...held })).task.queue.length, 1)
      const two = (await ask('task.start', { ...start, text: 'say: A second chat' })).task
      await chat(ask, two, 'A second chat')
      const project = (await ask('project.add', { folder: shop })).project
      const three = (await ask('task.start', { ...start, project: project.id, works: 'folder', text: 'say: Inside the project' })).task
      await chat(ask, three, 'Inside the project')
      return { ids: [one.id, two.id, three.id], project: project.id }
    })
    const all = await session(join(dir, 'savrion-engine.exe'), 1, data, async (ask, snapshot) => {
      const tasks = before.ids.map((id) => snapshot.tasks.find((t) => t.id === id)); assert(tasks.every(Boolean))
      return { tasks: tasks.map(pick), chats: await inTurn(tasks, (t) => chat(ask, t)), projects: snapshot.projects?.map((x) => x.id) }
    })
    before = { ...before, ...all }
    assert.equal(before.tasks[0].queue.length, 1)
    assert(before.projects?.includes(before.project), 'the project is saved')
    marker(readFileSync(join(data, 'format.json'), 'utf8'), 1, '0.1.0')
    console.log(`    ${before.tasks.length} tasks, ${before.chats.reduce((n, c) => n + c.length, 0)} chat events`)
  })

  // ---- the upgrade itself
  if (via === 'installer') {
    await step('the 0.1.0 window starts and shows them', async () => {
      const w = spawn(join(dir, 'savrion.exe'), ['--fake'], { cwd: sandbox, windowsHide: true, stdio: 'ignore', env: windowEnv(`http://127.0.0.1:9/ ${NO_UPDATES} 3600000`) })
      p = await page(); assert.equal((await p.say()).version, '0.1.0'); await shown(p, before.tasks)
      p.close(); p = null; await quit(w)
    })
    files = hashes(data)
    await step(`the ${version} installer, silent, over 0.1.0 as a user runs it`, async () => {
      assert.equal(await ended(setup(newSetup)), 0)
      assert.deepEqual(installed(), fresh, 'the new programs are in place')
      assert.deepEqual(readdirSync(dir).filter((f) => f.startsWith('.')), [], 'no staging folders left')
      marker(readFileSync(join(data, 'format.json'), 'utf8'), 1, '0.1.0') // nothing changed before the new version runs
    })
    await step(`${version} starts, changes the data once and shows every task`, async () => {
      const w = spawn(join(dir, 'savrion.exe'), ['--fake'], { cwd: sandbox, windowsHide: true, stdio: 'ignore', env: windowEnv(`http://127.0.0.1:9/ ${NO_UPDATES} 3600000`) })
      p = await page(); assert.equal((await p.say()).version, version); await shown(p, before.tasks)
      assert(!existsSync(join(data, 'backup-needed.txt')) && !existsSync(join(data, 'outside.txt')), 'no message to the user')
      p.close(); p = null; await quit(w)
    })
  } else {
    // ---- 0.1.0's updater and a local server with lists signed by keys made here
    const web = join(top, 'web'), keys = join(top, 'keys'); mkdirSync(web); mkdirSync(keys)
    const password = randomBytes(18).toString('hex')
    const node = (...a) => execFileSync(process.execPath, [join(here, 'release.mjs'), ...a], { windowsHide: true, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], env: { ...process.env, SAVRION_KEY_PASSWORD: password } })
    const key = node('key', join(keys, 'test.pem')).trim().split('\n').at(-1).trim(), other = node('key', join(keys, 'other.pem')).trim().split('\n').at(-1).trim()
    assert.match(key, /^[0-9a-f]{128}$/); assert.notEqual(key, other)
    assert(!readFileSync(join(root, 'apps/desktop/src/update/source.rs'), 'utf8').includes(key), 'the test key is not a real one')
    const news = join(top, 'news.txt'); writeFileSync(news, `- Savrion ${version}, rehearsed with a test key.\n`)
    const file = `Savrion-${version}-setup.exe`
    const make = (name, pem = 'test.pem', pub = key) => node('sign', newSetup, join(keys, pem), news, '--public', pub, '--out', join(web, name))
    make('good'); make('stranger', 'other.pem', other); make('forged'); make('changed')
    { const f = join(web, 'forged/windows-x64.txt'); writeFileSync(f, readFileSync(f, 'latin1').replace(`"${version}"`, '"9.9.9"'), 'latin1') }
    { const f = join(web, 'changed', file), b = readFileSync(f); b[b.length - 9] ^= 1; writeFileSync(f, b) }
    let mode = 'stranger'; const asked = []
    server = createServer((q, a) => {
      asked.push(q.url)
      if (!['/windows-x64.txt', '/' + file].includes(q.url)) return a.writeHead(404).end()
      const bytes = readFileSync(join(web, mode, q.url.slice(1))); a.writeHead(200, { 'content-length': bytes.length }).end(bytes)
    })
    await new Promise((r) => server.listen(0, '127.0.0.1', r))
    const updates = `http://127.0.0.1:${server.address().port}/ ${key} 300`
    let w
    const look = async () => { await until(async () => !(await p.say()).doing, 'it is free'); await p.say({ do: 'look' }); await until(async () => !(await p.say()).doing, 'it looked'); return p.say() }
    const kept = () => readdirSync(join(data, 'update')).sort()
    await step('0.1.0 starts with its updater pointed at the test server', async () => {
      w = spawn(join(dir, 'savrion.exe'), ['--fake'], { cwd: sandbox, windowsHide: true, stdio: 'ignore', env: windowEnv(updates) })
      p = await page(); const s = await p.say(); assert.equal(s.version, '0.1.0'); assert.equal(s.can, true, 'it can update'); await shown(p, before.tasks)
    })
    await step('0.1.0 refuses a list signed by another key, a changed list and a changed installer', async () => {
      // The first look comes by itself, at a calm moment.
      await until(() => asked.includes('/windows-x64.txt'), 'it looks by itself')
      for (const m of ['stranger', 'forged', 'changed']) {
        mode = m; asked.length = 0
        const s = await look()
        assert.match(problemOf(s) ?? '', /wasn’t signed/, m); assert.equal(s.ready, null, m)
        assert.deepEqual(kept(), ['state.json'], `${m}: nothing of it is kept`)
        assert.deepEqual(asked, m === 'changed' ? ['/windows-x64.txt', '/' + file] : ['/windows-x64.txt'], m)
        assert.deepEqual(installed(), OLD)
        console.log(`    ${m}: ${problemOf(s)}`)
      }
    })
    files = hashes(data)
    await step(`0.1.0 downloads and checks ${version}, installs it and restarts into it`, async () => {
      mode = 'good'; asked.length = 0
      const s = await look()
      assert.equal(problemOf(s), null); assert.equal(s.ready?.version, version)
      assert.deepEqual(asked, ['/windows-x64.txt', '/' + file])
      assert.deepEqual(kept(), [file, 'ready.txt', 'state.json'].sort())
      const gone = ended(w)
      // As the Restart button: the window may end before it answers.
      void p.say({ do: 'install', anyway: false }).catch(() => {})
      console.log(`    the 0.1.0 window ended with ${await gone}`)
      p.close(); p = null
      await until(() => { try { rmSync(portFile, { force: true }); return true } catch { return false } }, 'the old port file')
      const t = Date.now()
      await until(() => JSON.stringify(installed()) === JSON.stringify(fresh) && !readdirSync(dir).some((f) => f.startsWith('.')), 'the new programs in place', 300_000)
      await until(() => existsSync(portFile), 'the restarted window', 300_000)
      p = await page()
      const now = await until(async () => { const s = await p.say(); return s.done && s }, 'it says that the update came')
      console.log(`    back as ${now.version} after ${((Date.now() - t) / 1000).toFixed(1)} s, done: ${JSON.stringify(now.done)}`)
      assert.equal(now.version, version); assert.equal(now.done.version, version); assert.equal(problemOf(now), null)
      await shown(p, before.tasks)
      assert(!existsSync(join(data, 'backup-needed.txt')) && !existsSync(join(data, 'outside.txt')), 'no message to the user')
      p.close(); p = null; await quit()
    })
  }

  // ---- the same checks for both ways
  await step('the data is format 2 now, marked by the new version', async () => {
    marker(readFileSync(join(data, 'format.json'), 'utf8'), 2, version)
    const log = readFileSync(join(data, 'engine.log'), 'utf8')
    assert.match(log, /Backed up \d+ files .* before changing the data format from 1 to 2\./, log)
    console.log('    engine.log: ' + log.split('\n').find((l) => l.includes('Backed up')).trim())
  })
  let backup
  await step('the automatic backup sits next to the data folder and holds the 0.1.0 data', async () => {
    const found = readdirSync(local).filter((n) => n.startsWith('Savrion-backup-'))
    assert.equal(found.length, 1, 'one backup: ' + found.join(', ')); assert.match(found[0], /^Savrion-backup-\d{4}-\d\d-\d\d-\d{6}$/)
    backup = join(local, found[0])
    const about = JSON.parse(readFileSync(join(backup, 'backup.json'), 'utf8')); console.log('    backup.json: ' + JSON.stringify(about))
    const copy = hashes(backup, new Set())
    // With the updater, 0.1.0 still ran after the snapshot of its files: its chats and format must match, the rest is logged.
    const strict = (f) => via === 'installer' ? !WINDOW.has(f) : f === 'format.json' || f.startsWith('chats')
    for (const [f, h] of Object.entries(files)) {
      if (copy[f] === h) continue
      if (strict(f)) assert.equal(copy[f], h, 'the backup has ' + f + ' as it was')
      console.log(`    changed by 0.1.0 after the snapshot: ${f}`)
    }
    const extra = Object.keys(copy).filter((f) => !(f in files) && !ADDED.has(f) && !WINDOW.has(f))
    if (via === 'installer') assert.deepEqual(extra, [], 'nothing else'); else if (extra.length) console.log('    also in the backup: ' + extra.join(', '))
    assert(Object.keys(copy).some((f) => f.startsWith('chats')), 'the chats are in it')
    marker(readFileSync(join(backup, 'format.json'), 'utf8'), 1, '0.1.0')
    assert(!existsSync(join(backup, 'accounts')) && !existsSync(join(backup, 'webview')), 'no sign-ins or browser data')
    console.log(`    ${found[0]}: ${Object.keys(copy).length} files`)
  })
  await step(`every task and chat is as it was, read by the ${version} engine`, async () => {
    await session(join(dir, 'savrion-engine.exe'), 2, data, async (ask, snapshot) => {
      for (const [i, t] of before.tasks.entries()) {
        const now = snapshot.tasks.find((x) => x.id === t.id); assert(now, 'task ' + t.title)
        holds(t, pick(now), 'task ' + t.title)
        assert.deepEqual(await chat(ask, now), before.chats[i], 'chat of ' + t.title)
      }
      assert(snapshot.projects.some((x) => x.id === before.project), 'the project')
    })
  })
  await step('one way: 0.1.0 refuses the new data and changes nothing', async () => {
    const saved = hashes(data)
    await session(join(keep, 'savrion-engine.exe'), 1, data, null, version)
    assert.deepEqual(hashes(data), saved)
  })
  await step('the backup, put back by renaming, opens in 0.1.0 with every task', async () => {
    const back = join(top, 'Savrion'); cpSync(backup, back, { recursive: true })
    await session(join(keep, 'savrion-engine.exe'), 1, back, async (ask, snapshot) => {
      for (const [i, t] of before.tasks.entries()) {
        const now = snapshot.tasks.find((x) => x.id === t.id); assert(now, 'task ' + t.title)
        assert.deepEqual(await chat(ask, now), before.chats[i])
      }
    })
  })
  console.log(`The upgrade from 0.1.0 to ${version} via the ${via} works.`)
} finally {
  try { p?.close() } catch { /* gone */ }
  server?.close(); server?.closeAllConnections()
  try { await endAll() } catch (e) { console.log('    could not end everything: ' + e.message) }
}
