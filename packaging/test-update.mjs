// A whole update with the real programs: node packaging/test-update.mjs [folder with the three programs] [the same, with a new key]
// The second folder is for a change of the update key: a build of this checkout after `release.mjs trust`, which reads the other
// list. An old copy then goes to it, and that one to the next. Put source.rs back before this test starts.
// On GitHub it needs windows-2022: on windows-2025 WebView2 never opens its debugging port (actions/runner-images#14738).
// Everything happens in one temporary folder: the program, its data, a key that is made for this test, and a small server on this
// computer. The window stays out of sight, the agent is the fake one, and it ends only what it started. SHOTS=<folder> keeps pictures.
// ONLY=<words> does only the step with these words in its name, after the first install. Not every step can do without the others.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { appendFileSync, closeSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, openSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

// The list that the copies of this checkout read.
const LIST = 'windows-x64' + /const LIST: &str = "([.\w]+)";/.exec(readFileSync(join(import.meta.dirname, '../apps/desktop/src/update/source.rs'), 'utf8'))[1]

// Allow only Windows executable lookup and runtime paths. Inherited Git settings
// can redirect even a local commit into a different repository.
function cleanWindowEnv(source) {
  return Object.fromEntries(Object.entries(source).filter(([name]) =>
    /^(?:path|pathext|systemroot|windir|comspec|programfiles(?:\(x86\))?|programw6432|commonprogramfiles(?:\(x86\))?)$/i.test(name)))
}
function fixtureEnv(source, sandbox) {
  return {
    ...cleanWindowEnv(source),
    USERPROFILE: sandbox, HOME: sandbox, APPDATA: sandbox, LOCALAPPDATA: sandbox, TMP: sandbox, TEMP: sandbox,
    GIT_CONFIG_GLOBAL: join(sandbox, 'no-git-config'), GIT_CONFIG_NOSYSTEM: '1', GIT_TERMINAL_PROMPT: '0',
  }
}
function windowEnv(source, sandbox, data, port, key) {
  return {
    ...fixtureEnv(source, sandbox),
    SAVRION_DATA: data, SAVRION_POS: '-30000,-30000', SAVRION_FAKE_SPEED: '0.4',
    SAVRION_UPDATES: 'http://127.0.0.1:' + port + '/ ' + key + ' 300',
    WEBVIEW2_USER_DATA_FOLDER: join(data, 'webview'),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --disable-background-networking',
  }
}
function isTestPage(t, port) {
  return /^https?:\/\/tauri\.localhost\//.test(t.url) &&
    t.webSocketDebuggerUrl?.startsWith('ws://127.0.0.1:' + port + '/devtools/page/')
}
// Only the desktop and setup version resources are changed. The engine's
// format marker must still identify the real build that saved the data.
function checkMarker(text, version) {
  assert.deepEqual(JSON.parse(text), { format: 2, by: version })
}
const here = import.meta.dirname, root = join(here, '..'), from = resolve(process.argv[2] ?? join(root, 'target/packaging/app'))
const built = /\[workspace\.package\][^[]*?\nversion = "(.+?)"/.exec(readFileSync(join(root, 'Cargo.toml'), 'utf8').replace(/\r/g, ''))?.[1]
assert(built, 'Missing workspace version')
if (process.argv[2] === '--self-test') {
  const inherited = { Path: 'test', WebView2_User_Data_Folder: 'live', WEBVIEW2_BROWSER_EXECUTABLE_FOLDER: 'other', webview2_additional_browser_arguments: '--other', Savrion_Data: 'real' }
  assert.deepEqual(cleanWindowEnv(inherited), { Path: 'test' })
  const unsafe = { ...inherited, GIT_DIR: 'live', Git_Work_Tree: 'live', git_config_count: '1',
    GIT_AUTHOR_EMAIL: 'live', Home: 'live', USERPROFILE: 'live', LocalAppData: 'live', APPDATA: 'live',
    XDG_CONFIG_HOME: 'live', GH_TOKEN: 'live', TEMP: 'parent', TMP: 'parent', SystemRoot: 'system' }
  assert.deepEqual(cleanWindowEnv(unsafe), { Path: 'test', SystemRoot: 'system' })
  const sandbox = join('temporary', 'sandbox'), data = join('temporary', 'data')
  const fixture = fixtureEnv(unsafe, sandbox)
  const app = windowEnv(unsafe, sandbox, data, 54321, 'test-key')
  for (const child of [fixture, app]) {
    assert(!Object.values(child).includes('live'))
    for (const name of ['HOME', 'USERPROFILE', 'LOCALAPPDATA', 'APPDATA', 'TEMP', 'TMP']) assert.equal(child[name], sandbox)
    assert.equal(child.GIT_CONFIG_GLOBAL, join(sandbox, 'no-git-config'))
    assert.equal(child.GIT_CONFIG_NOSYSTEM, '1')
    assert.equal(child.GIT_TERMINAL_PROMPT, '0')
    assert.equal(child.Path, 'test')
  }
  assert.equal(unsafe.TEMP, 'parent')
  assert.equal(app.SAVRION_DATA, data)
  assert.equal(app.SAVRION_POS, '-30000,-30000')
  assert.equal(app.SAVRION_UPDATES, 'http://127.0.0.1:54321/ test-key 300')
  assert.equal(app.WEBVIEW2_USER_DATA_FOLDER, join(data, 'webview'))
  assert.match(app.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS, /^--remote-debugging-port=0 /)
  assert(isTestPage({ url: 'http://tauri.localhost/', webSocketDebuggerUrl: 'ws://127.0.0.1:2345/devtools/page/1' }, 2345))
  assert(!isTestPage({ url: 'http://tauri.localhost.other/', webSocketDebuggerUrl: 'ws://127.0.0.1:2345/devtools/page/1' }, 2345))
  assert(!isTestPage({ url: 'http://tauri.localhost/', webSocketDebuggerUrl: 'ws://127.0.0.1:2346/devtools/page/1' }, 2345))
  checkMarker('{"format":2,"by":"0.1.1"}', '0.1.1')
  assert.throws(() => checkMarker('{"format":1,"by":"0.1.1"}', '0.1.1'))
  assert.throws(() => checkMarker('{"format":2,"by":"0.1.0"}', '0.1.1'))
  assert.throws(() => checkMarker('{"format":2,"by":"0.2.0"}', '0.1.1'))
  console.log('Update guard checks passed. No installer or window started.')
  process.exit(0)
}
process.argv[2] = from
const { cdp, sleep } = await import('../ui/test/window/kit.mjs')
const SHOTS = process.env.SHOTS; if (SHOTS) mkdirSync(SHOTS, { recursive: true })
const top = mkdtempSync(join(tmpdir(), 'savrion-update-')), dir = join(top, 'program é & b'), data = join(top, 'data'), web = join(top, 'web'), project = join(top, 'shop')
const until = async (f, what, ms = 40_000) => { for (const t = Date.now(); ; await sleep(50)) { const v = await f(); if (v) return v; if (Date.now() - t > ms) throw new Error('Waited too long for: ' + what) } }
const step = async (name, f) => { if (process.env.ONLY && !name.startsWith('the installer puts') && !name.includes(process.env.ONLY)) return; const t = Date.now(); await f(); console.log(`ok  ${name} (${((Date.now() - t) / 1000).toFixed(1)} s)`) }
const node = (file, ...args) => execFileSync(process.execPath, [join(here, file), ...args], { windowsHide: true, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], env: { ...process.env, SAVRION_KEY_PASSWORD: 'only for this test' } })
const sandbox = join(top, 'sandbox')
const git = (...a) => execFileSync('git', a, { cwd: project, windowsHide: true, stdio: 'ignore', env: fixtureEnv(process.env, sandbox) })
const py = (what, ...a) => execFileSync('python', ['-I', join(root, 'ui/test/window/look.py'), what, ...a], { windowsHide: true, encoding: 'utf8' })

const programs = ['savrion.exe', 'savrion-engine.exe', 'savrion-dictation.exe']
// ---- two versions of the same programs: the number in the window, and a mark behind the engine
const version = (v, from = resolve(process.argv[2])) => {
  const d = join(top, 'v' + v), [a, b, c] = v.split('.').map(Number); mkdirSync(d)
  const exe = readFileSync(join(from, 'savrion.exe')), at = exe.indexOf(Buffer.from('bd04effe00000100', 'hex')); assert(at > 0)
  for (const o of [8, 16]) { exe.writeUInt16LE(b, at + o); exe.writeUInt16LE(a, at + o + 2); exe.writeUInt16LE(0, at + o + 4); exe.writeUInt16LE(c, at + o + 6) }
  writeFileSync(join(d, 'savrion.exe'), exe); copyFileSync(join(from, 'savrion-engine.exe'), join(d, 'savrion-engine.exe')); appendFileSync(join(d, 'savrion-engine.exe'), v); copyFileSync(join(from, 'savrion-dictation.exe'), join(d, 'savrion-dictation.exe')); appendFileSync(join(d, 'savrion-dictation.exe'), v)
  node('build.mjs', '--with', d, '--try', data, '--version', v); copyFileSync(join(root, `target/packaging/Savrion-${v}-setup-try.exe`), join(d, 'setup.exe')); rmSync(join(root, `target/packaging/Savrion-${v}-setup-try.exe`))
  return d
}
const which = () => ['0.1.0', '0.2.0', '0.3.0', '0.4.0'].filter((v) => existsSync(join(top, 'v' + v)) && programs.every((f) => readFileSync(join(top, 'v' + v, f)).equals(readFileSync(join(dir, f))))).join()
// Setup may be between renames or still holding a file when the old window exits.
const newInPlace = (v = '0.2.0') => {
  try { return which() === v } catch (e) {
    if (programs.some((f) => join(dir, f) === e.path) && ['ENOENT', 'EBUSY', 'EPERM', 'EACCES'].includes(e.code)) return false
    throw e
  }
}

// ---- the server
let mode = 'good'; const asked = [], heads = []
const server = createServer((q, a) => {
  asked.push(q.url); heads.push(q.headers)
  if (!/^\/(windows-x64(\.2)?\.txt|Savrion-0\.[234]\.0-setup\.exe)$/.test(q.url)) return a.writeHead(404).end()
  if (mode === 'away') return q.socket.destroy()
  if (mode === 'empty') return a.writeHead(200).end()
  if (mode === 'missing-list' || (mode === 'missing-installer' && q.url.endsWith('.exe'))) return a.writeHead(404).end('not found')
  const file = join(web, mode === 'half' || mode === 'missing-installer' ? 'good' : mode, q.url.slice(1)); if (!existsSync(file)) return a.writeHead(404).end()
  const bytes = readFileSync(file); a.writeHead(200, { 'content-length': bytes.length })
  if (mode === 'half' && q.url.endsWith('.exe')) return a.write(bytes.subarray(0, bytes.length / 2), () => setTimeout(() => q.socket.destroy(), 100))
  a.end(bytes)
})
await new Promise((r) => server.listen(0, '127.0.0.1', r))

// ---- the window
let key, p, page
const env = () => windowEnv(process.env, sandbox, data, server.address().port, key)
const portFile = join(data, 'webview/EBWebView/DevToolsActivePort')
const testPage = async (matches) => {
  let port
  return cdp(() => {
    port = Number(readFileSync(portFile, 'utf8').split('\n')[0])
    assert(Number.isInteger(port) && port > 1023 && port < 65536)
    return port
  }, t => isTestPage(t, port) && matches(t))
}
const checkData = async (view) => {
  await view.until(() => !!window.__TAURI_INTERNALS__?.invoke, 'the test bridge')
  assert(await view.run(async path => await window.__TAURI_INTERNALS__.invoke('data_folder') === path, data),
    'Different data folder. Refusing to send input.')
}
/// `tray`: a page that plays that it has the focus is never hidden.
const see = async (tray) => {
  page = await testPage(t => !t.url.includes('?chat='))
  await checkData(page)
  await page.send('Emulation.setFocusEmulationEnabled', { enabled: !tray })
  await page.until(`document.querySelector('textarea')`, 'the window', 40_000)
}
const open = async (...args) => { rmSync(portFile, { force: true }); p = spawn(join(dir, 'savrion.exe'), ['--fake', ...args], { stdio: 'ignore', windowsHide: true, env: env() }); if (!args.length) await see() }
/// The window starts its engine again when that is gone, so this goes on until nothing holds the files.
const shut = async () => { page?.close(); page = null; await until(() => { py('end', data); try { for (const f of programs) if (existsSync(join(dir, f))) closeSync(openSync(join(dir, f), 'r+'));  rmSync(portFile, { force: true }); return true } catch { return false } }, 'all of it is gone'); await sleep(600) }
const call = (what) => page.run((w) => window.__TAURI_INTERNALS__.invoke('updates', { what: w }), what), say = () => call({ do: 'state' })
const look = async () => { await until(async () => !(await say()).doing, 'it is free'); await call({ do: 'look' }); await until(async () => !(await say()).doing, 'it looked'); return say() }
const setup = (d, ...how) => spawn(join(d, 'setup.exe'), ['/S', ...how, `/D=${dir}`], { windowsHide: true, windowsVerbatimArguments: true, argv0: `"${join(d, 'setup.exe')}"`, stdio: 'ignore', env: env() })
const ended = (c) => new Promise((resolve, reject) => {
  const timer = setTimeout(() => reject(new Error('Test process did not exit: ' + c.pid)), 120_000)
  c.once('exit', (code) => { clearTimeout(timer); resolve(code) })
  c.once('error', (e) => { clearTimeout(timer); reject(e) })
}), kept = () => readdirSync(join(data, 'update')).sort()
const shot = async (n) => { if (SHOTS) writeFileSync(join(SHOTS, n + '.png'), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).result.data, 'base64')) }
/// Back to the old version, as it was before any update. Windows itself sometimes looks at a program for a moment.
const back = async () => { for (const f of programs) await until(() => { try { copyFileSync(join(top, 'v0.1.0', f), join(dir, f)); return true } catch { return false } }, 'nobody looks at the file'); rmSync(join(data, 'update'), { recursive: true, force: true }) }
const click = async (s, t = '') => { await page.until(`[...document.querySelectorAll(${JSON.stringify(s)})].find((b) => b.innerText.includes(${JSON.stringify(t)}))`, `${s} ${t}`); await page.run(`[...document.querySelectorAll(${JSON.stringify(s)})].find((b) => b.innerText.includes(${JSON.stringify(t)})).click()`) }

// A test that stops in the middle leaves nothing that runs.
process.once('exit', () => { try { py('end', data) } catch { /* nothing left */ } })
try {
  mkdirSync(sandbox)
  mkdirSync(project); writeFileSync(join(project, 'a.txt'), 'a\n'); git('init', '-q', '-b', 'main'); git('-c', 'user.name=T', '-c', 'user.email=t@example.com', 'add', '-A'); git('-c', 'user.name=T', '-c', 'user.email=t@example.com', 'commit', '-q', '-m', 'Start')
  const old = version('0.1.0'), next = version('0.2.0'); mkdirSync(data); mkdirSync(web)
  const lines = ['Chats open twice as fast on a busy computer.', 'You can search in what agents wrote.']
  writeFileSync(join(top, 'news.txt'), lines.map((l) => '- ' + l).join('\n'))
  key = node('release.mjs', 'key', join(top, 'key.pem')).trim().split('\n').at(-1).trim(); const other = node('release.mjs', 'key', join(top, 'other.pem')).trim().split('\n').at(-1).trim()
  const make = (d, name, k = 'key.pem', pub = key) => node('release.mjs', 'sign', join(d, 'setup.exe'), join(top, k), join(top, 'news.txt'), '--public', pub, '--out', join(web, name))
  make(next, 'good'); make(next, 'stranger', 'other.pem', other); make(old, 'same')
  // Signed well, and then the program was changed on the server, but not its size.
  make(next, 'changed'); { const f = join(web, 'changed/Savrion-0.2.0-setup.exe'), b = readFileSync(f); b[b.length - 9] ^= 1; writeFileSync(f, b) }
  // A list that somebody changed: the signature is of another one.
  make(next, 'forged'); { const f = join(web, 'forged', LIST); writeFileSync(f, readFileSync(f, 'latin1').replace('"0.2.0"', '"9.9.9"'), 'latin1') }
  // So large that it doesn't fit on any disk here.
  { const { createHash, createPrivateKey, sign } = await import('node:crypto'); mkdirSync(join(web, 'huge')); const r = Buffer.from(JSON.stringify({ what: 'savrion windows-x64', version: '0.2.0', file: 'Savrion-0.2.0-setup.exe', size: 1e14, sha256: createHash('sha256').digest('hex'), news: ['x'] })); writeFileSync(join(web, 'huge', LIST), Buffer.concat([Buffer.from(sign('sha256', r, { key: createPrivateKey({ key: readFileSync(join(top, 'key.pem')), passphrase: 'only for this test' }), dsaEncoding: 'ieee-p1363' }).toString('hex') + '\n'), r])) }

  await step('the installer puts the real programs in their folder', async () => {
    assert.equal(await ended(setup(old)), 0); assert.equal(which(), '0.1.0'); assert.deepEqual(readdirSync(dir).sort(), ['LICENSE.txt', ...programs, 'third-party.txt', 'uninstall.exe'].sort())
    const size = readdirSync(dir).map((f) => [f, statSync(join(dir, f)).size]); console.log(`    on the disk: ${(size.reduce((n, [, s]) => n + s, 0) / 1e6).toFixed(1)} MB: ${size.map(([f, s]) => `${f} ${(s / 1e6).toFixed(2)}`).join(', ')}`)
  })
  await step('startup refuses a mixed version until it can recover', async () => {
    const saved = join(dir, '.savrion-old'), fresh = join(dir, '.savrion-new')
    mkdirSync(saved); mkdirSync(fresh)
    const engine = join(dir, 'savrion-engine.exe'), backup = join(saved, 'savrion-engine.exe')
    copyFileSync(engine, backup)
    copyFileSync(join(next, 'savrion-engine.exe'), engine)
    copyFileSync(join(next, 'savrion.exe'), join(fresh, 'savrion.exe'))
    writeFileSync(join(fresh, 'installing'), 'Savrion setup')
    const hold = spawn('python', ['-I', '-c', `import ctypes,sys,time\nh=ctypes.windll.kernel32.CreateFileW(sys.argv[1],0x80000000,1,None,3,0,None)\nassert h != -1\nprint('held',flush=True)\ntime.sleep(60)`, engine], { windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] })
    try {
      await new Promise((ok, no) => { hold.stdout.once('data', ok); hold.once('exit', () => no(new Error('engine lock failed'))) })
      await open('recovery-test')
      await until(() => p.exitCode !== null, 'the mixed app exits')
      assert.match(readFileSync(join(data, 'outside.txt'), 'utf8'), /finish restoring/)
      assert.ok(existsSync(backup) && existsSync(join(fresh, 'savrion.exe')))
      assert.equal(which(), '')
      assert.ok(!existsSync(portFile))
    } finally { if (hold.exitCode === null) { const gone = ended(hold); hold.kill(); await gone } }
  })
  mode = 'same'; asked.length = 0; await open()
  assert.equal(which(), '0.1.0')
  assert.deepEqual(readdirSync(dir).filter((f) => f.startsWith('.')), [])
  await step('it looks by itself once, at a calm moment, and only asks for the list', async () => {
    await until(() => asked.length, 'it looks'); await sleep(3000); assert.deepEqual(asked, ['/' + LIST], 'once a day')
    assert.deepEqual(Object.keys(heads[0]).sort(), ['connection', 'host', 'user-agent']); assert.equal(heads[0]['user-agent'], 'Savrion')
    const u = await say(); assert.equal(u.version, '0.1.0'); assert.equal(u.ready, null); assert.equal(u.problem, null); assert.ok(u.looked > Date.now() - 60_000)
  })
  const refuses = async (m, want) => { mode = m; const u = await look(); assert.match(u.problem ?? '', want, m); assert.equal(u.ready, null); assert.deepEqual(kept(), ['state.json'], 'nothing is left of it') }
  await step('a list or a program that isn\'t signed by us is thrown away', async () => { for (const m of ['stranger', 'forged', 'changed']) await refuses(m, /wasn’t signed/) })
  await step('half a download, a full disk, no answer and an empty unsigned list', async () => { await refuses('half', /didn’t come in whole/); await refuses('huge', /not enough room/); await refuses('away', /no connection/); await refuses('empty', /wasn’t signed/) })
  // Since 105a499 a check the user asked for says that it couldn't check, instead of nothing.
  await step('a missing list means there is no update, and a check by hand says it couldn’t check', async () => {
    mode = 'missing-list'; asked.length = 0
    const u = await look()
    assert.equal(u.ready, null); assert.match(u.problem ?? '', /couldn’t check for updates right now/); assert.deepEqual(asked, ['/' + LIST])
    assert.deepEqual(kept(), ['state.json'])
  })
  await step('a missing installer waits quietly and explains a manual check', async () => {
    await shut()
    const f = join(data, 'update/state.json'), state = () => JSON.parse(readFileSync(f, 'utf8')), { seen } = state(); assert.ok(seen)
    writeFileSync(f, JSON.stringify({ ...state(), looked: null }))
    mode = 'missing-installer'; asked.length = 0; await open()
    await until(async () => asked.length >= 2 && !(await say()).doing, 'the missing installer')
    await sleep(2000)
    const u = await say()
    assert.equal(u.ready, null); assert.equal(u.problem, null)
    // It doesn't count as a check: Settings keeps the time of the last one, and Savrion asks again sooner than tomorrow.
    assert.equal(u.looked, seen); assert.equal(state().looked, null)
    assert.deepEqual(asked, ['/' + LIST, '/Savrion-0.2.0-setup.exe'])
    assert.deepEqual(kept(), ['state.json'])
    await refuses('missing-installer', /installer isn’t available/)
  })
  await step('the same or an older version is no update', async () => { mode = 'same'; asked.length = 0; const u = await look(); assert.equal(u.ready, null); assert.equal(u.problem, null); assert.deepEqual(asked, ['/' + LIST]) })
  await step('switched off, it never looks by itself', async () => {
    await call({ do: 'on', on: false }); await shut(); const f = join(data, 'update/state.json'); writeFileSync(f, JSON.stringify({ ...JSON.parse(readFileSync(f, 'utf8')), looked: null }))
    asked.length = 0; await open(); await sleep(4000); assert.deepEqual(asked, []); assert.equal((await say()).on, false); await call({ do: 'on', on: true }); await until(() => asked.length, 'it looks again')
  })
  await step('what was changed on this disk after it came in never runs', async () => {
    mode = 'good'; const u = await look(); assert.equal(u.ready.version, '0.2.0'); assert.deepEqual(u.ready.news, lines); assert.equal(u.problem, null)
    const f = join(data, 'update/Savrion-0.2.0-setup.exe'), b = readFileSync(f); b[99_999] ^= 1; writeFileSync(f, b)
    const no = await call({ do: 'install', anyway: false }); assert.match(no.problem, /was changed/); assert.equal(no.ready, null); assert.deepEqual(kept(), ['state.json']); assert.equal(which(), '0.1.0')
  })
  const chats = () => readdirSync(join(data, 'chats')).map((c) => readFileSync(join(data, 'chats', c, 'events.jsonl'), 'utf8'))
  const type = async (t) => { await page.until(`document.querySelector('.box textarea')`, 'the box'); await page.run(`document.querySelector('.box textarea').focus()`); await page.send('Input.insertText', { text: t }) }
  const enter = async () => { for (const t of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type: t, key: 'Enter', windowsVirtualKeyCode: 13, text: t === 'keyDown' ? '\r' : undefined }) }
  let before
  // What just opened takes no press for 0.6 seconds (`late` in ui/src/nav.tsx, from 0.2.0 on), so a press waits a second.
  await step('it waits for an agent that works, and then goes by itself, with the chat and what was typed', async () => {
    const u = await look(); assert.equal(u.ready.version, '0.2.0')
    await type('long'); await enter(); await page.until(`document.querySelector('.title h1')`, 'the chat'); await type('half a thought')
    await page.until(`document.querySelector('.nav.upd')`, 'the line'); await shot('line'); await click('.nav.upd'); await page.until(`document.querySelector('.upd-d')`, 'what is new'); await shot('new'); await sleep(1000); await click('.upd-d .acts .b', 'Restart')
    const w = await until(async () => { const x = await say(); return x.doing && x }, 'it waits'); assert.equal(w.doing, 'waiting', JSON.stringify(w)); assert.equal(w.calm.works.length, 1); await shot('waits')
    await sleep(1200); assert.equal(which(), '0.1.0'); assert.ok(p.exitCode === null, 'the window is still there')
    page.close(); page = null; const t = Date.now(); await until(() => p.exitCode !== null, 'the window ends when the agent is done', 120_000); console.log(`    the window went ${((Date.now() - t) / 1000).toFixed(1)} s later: the agent was done, and nobody had typed for a minute`)
    assert.ok(chats().some((c) => c.includes('"turn.done"')), 'the agent finished its turn'); assert.ok(!chats().some((c) => c.includes('"turn.stopped"')))
    const gone = Date.now(); await until(newInPlace, 'the new version is in place'); before = chats(); await see(); console.log(`    back after ${((Date.now() - gone) / 1000).toFixed(1)} s`)
    const now = await say(); assert.equal(now.version, '0.2.0'); assert.deepEqual(now.done.news, lines); assert.equal(now.ready, null)
    await page.until(`document.querySelector('.nav.upd')?.innerText.includes('now 0.2.0')`, 'the line that says so'); await shot('updated')
    await click('.nav.task'); await page.until(`document.querySelector('.box textarea')?.value === 'half a thought'`, 'what was typed'); assert.deepEqual(chats(), before, 'the chats are the same'); assert.deepEqual(kept(), ['state.json'])
    await call({ do: 'seen' }); assert.equal((await say()).done, null)
  })
  await step('silent downgrade refuses without changing the new installation or chats', async () => {
    await shut()
    const marker = join(data, 'format.json')
    checkMarker(readFileSync(marker, 'utf8'), built)
    const fingerprint = () => [...readdirSync(dir).sort().map(f => join(dir, f)), marker, join(data, 'list.jsonl')]
      .map(path => [path, createHash('sha256').update(readFileSync(path)).digest('hex')])
    const saved = fingerprint()
    assert.equal(await ended(setup(old)), 4)
    assert.equal(which(), '0.2.0')
    assert.deepEqual(fingerprint(), saved)
    assert.deepEqual(chats(), before)
  })
  await step('in the tray it goes by itself, and stays in the tray', async () => {
    await shut(); await back(); await page?.close(); await open('--tray'); const first = p
    await see(true); assert.equal(await page.run('document.hidden'), true)
    // Text that waits in a box holds it up.
    await until(async () => (await say()).ready, 'it is here'); await sleep(5000); assert.equal(which(), '0.1.0'); assert.equal((await say()).doing, null)
    await page.run(`Object.keys(localStorage).filter((k) => k.startsWith('draft:')).forEach((k) => localStorage.removeItem(k))`); page.close(); page = null
    await until(() => first.exitCode !== null, 'it goes'); await until(newInPlace, 'the new version'); await see(true); assert.equal(await page.run('document.hidden'), true, 'without a window'); assert.equal((await say()).version, '0.2.0')
  })
  await step('a setup that can\'t do it leaves the old version, which comes back and says so', async () => {
    await shut(); await back(); await open(); await look(); const hold = spawn('python', ['-I', '-c', `import ctypes,sys,time\nh=ctypes.windll.kernel32.CreateFileW(sys.argv[1],0x80000000,1,None,3,0,None)\nprint(h,flush=True)\ntime.sleep(60)`, join(dir, 'third-party.txt')], { windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] }); await new Promise((r) => hold.stdout.once('data', r))
    page.close(); const gone = ended(p); await see(); void call({ do: 'install', anyway: false }).catch(() => {}); await gone; page.close(); page = null; rmSync(portFile, { force: true }); await see(); hold.kill()
    const u = await say(); assert.equal(which(), '0.1.0'); assert.equal(u.version, '0.1.0'); assert.match(u.problem, /couldn’t be installed, because the new files couldn’t be written\. .+\. You still have 0\.1\.0/); assert.equal(u.ready.version, '0.2.0', 'it can be tried again'); assert.deepEqual(chats(), before)
    assert.deepEqual(readdirSync(dir).filter((f) => f.startsWith('.')), [])
  })
  await step('a setup that is ended at any moment leaves one whole version', async () => {
    await shut(); const seen = {}
    for (let n = 0; n < 16; n++) {
      await back(); const s = setup(next, '/UPDATE'), gone = ended(s), t = Date.now(), mark = join(dir, '.savrion-old/savrion-engine.exe')
      // Half of them somewhere on the way, and half in the moment that the files change places.
      if (n % 2) { while (s.exitCode === null && !existsSync(mark) && Date.now() - t < 20_000) { if (Date.now() % 50 === 0) await sleep(0) } for (const e = performance.now() + n / 3; performance.now() < e;); } else await sleep(n * 130)
      s.kill(); await gone; const files = readdirSync(dir).filter((f) => f.startsWith('.')).length, mixed = which() === ''
      await open(); assert.ok(which(), 'the files are of one version'); assert.equal((await say()).version, which()); assert.deepEqual(readdirSync(dir).filter((f) => f.startsWith('.')), []); const k = `${which()}${files ? ', cut off' : ''}${mixed ? ', was mixed' : ''}`; seen[k] = (seen[k] ?? 0) + 1; await shut()
    }
    console.log('    ' + JSON.stringify(seen))
  })
  await step('a start while setup works waits for it', async () => {
    await back(); mkdirSync(join(data, 'update'), { recursive: true }); writeFileSync(join(data, 'update/state.json'), JSON.stringify({ off: false, looked: Date.now(), tried: { at: Date.now(), new: { version: '0.1.0', news: ['x'] } }, done: null })); writeFileSync(join(data, 'window.name'), '1 1')
    const lock = spawn('python', ['-I', '-c', `import msvcrt,sys,time\nf=open(sys.argv[1],'r+b')\nmsvcrt.locking(f.fileno(),msvcrt.LK_NBLCK,1)\nprint(1,flush=True)\ntime.sleep(3)`, join(data, 'window.lock')], { windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] }); await new Promise((r) => lock.stdout.once('data', r))
    const t = Date.now(); await open(); assert.ok(Date.now() - t > 2500); assert.equal((await say()).version, '0.1.0'); await shut()
  })
  await step('data of a newer version is left alone, and the window says so', async () => {
    const f = join(data, 'format.json'); assert.equal(JSON.parse(readFileSync(f, 'utf8')).format, 2); writeFileSync(f, '{"format":99,"by":"9.0.0"}'); rmSync(join(data, 'outside.txt'), { force: true })
    await open('x'); await until(() => existsSync(join(data, 'outside.txt')) && /9\.0\.0/.test(readFileSync(join(data, 'outside.txt'), 'utf8')), 'it says so'); await sleep(1500); assert.deepEqual(chats(), before); assert.equal(readFileSync(f, 'utf8'), '{"format":99,"by":"9.0.0"}')
    await shut(); writeFileSync(f, '{"format":1,"by":"0.1.0"}'); await open(); await page.until(`document.querySelector('.nav.task')`, 'the chats'); await shut()
    assert.equal(JSON.parse(readFileSync(f, 'utf8')).format, 2, 'opening the first beta’s data protects it against an older writer')
    checkMarker(readFileSync(f, 'utf8'), built)
    assert.deepEqual(chats(), before)
  })
  await step('the uninstaller takes the programs and keeps the chats', async () => {
    writeFileSync(join(data, 'startup.txt'), 'x'); spawn(join(dir, 'uninstall.exe'), ['/S'], { windowsHide: true, stdio: 'ignore', env: env() }); await until(() => !existsSync(dir), 'the programs are gone'); await sleep(1500)
    assert.deepEqual(chats(), before); assert.ok(!existsSync(join(data, 'startup.txt'))); assert.ok(!existsSync(join(data, 'update')))
  })
  await step('a delayed restart can be cancelled and waits for typing in a separate chat', async () => {
    // Reopen the preserved pretend chat. Only the detached window gets keyboard input.
    await shut(); assert.equal(await ended(setup(old)), 0); await open()
    await until(async () => (await say()).ready, 'the update')
    await page.until(`document.querySelector('.nav.task')`, 'the saved chat')
    const task = await page.run(`document.querySelector('.nav.task').dataset.key`)
    await page.run((task) => window.__TAURI_INTERNALS__.invoke('windows', { what: { do: 'open', task } }), task)
    const detached = () => until(async () => {
      const box = await testPage(t => t.url.includes('?chat=' + task))
      // The first page may be replaced during startup, as in ui/test/window/windows.mjs.
      if (!await Promise.race([box.run('1').catch(() => 0), sleep(1500).then(() => 0)])) { box.close(); return null }
      try { await checkData(box) } catch (e) { box.close(); throw e }
      await box.send('Emulation.setFocusEmulationEnabled', { enabled: true })
      await box.until(`document.querySelector('.box textarea')`, 'the separate chat', 40_000)
      return box
    }, 'the separate window')
    let chat = await detached()
    try {
      // Observe actual checks without answering any on behalf of the UI.
      await chat.run(() => {
        const api = window.__TAURI_INTERNALS__
        window.probes = new Set()
        return api.invoke('plugin:event|listen', { event: 'updates-typed', target: { kind: 'Window', label: api.metadata.currentWindow.label }, handler: api.transformCallback(e => window.probes.add(e.payload)) })
      })
      const write = async (text) => { await chat.run(`document.querySelector('.box textarea').focus()`); await chat.send('Input.insertText', { text }) }
      // A question keeps the agent busy until the test answers, however slow this machine is.
      await chat.run(`document.querySelector('.box textarea').select()`); await write('make a plan')
      for (const type of ['keyDown', 'keyUp']) await chat.send('Input.dispatchKeyEvent', { type, key: 'Enter', windowsVirtualKeyCode: 13, text: type === 'keyDown' ? '\r' : undefined })
      const events = () => chats().flatMap(c => c.split('\n').slice(0, -1)).filter(Boolean).map(l => JSON.parse(l)).filter(e => e.task === task)
      const question = await until(() => events().find(e => e.type === 'question.asked' && e.data.question.kind === 'plan')?.data.question, 'the pretend plan')
      const request = () => call({ do: 'install', anyway: false })
      assert.equal((await request()).doing, 'waiting')
      await click('.nav.upd'); await sleep(1000); await click('.upd-d .b', 'Don’t restart')
      await until(async () => (await say()).doing === null, 'the restart is cancelled')
      assert.equal(which(), '0.1.0'); assert.equal((await say()).ready.version, '0.2.0')
      assert.equal((await request()).doing, 'waiting')
      const given = question.parts.map(part => ({ answers: [part.answers[0].id], text: null }))
      await page.run((args) => window.__TAURI_INTERNALS__.invoke('send', { m: JSON.stringify({ id: 900001, cmd: 'task.answer', args }) }), { task, question: question.id, given })
      await until(() => events().some(e => e.type === 'question.answered' && e.data.question === question.id), 'the plan was accepted')
      const draft = 'still writing in the separate chat'
      await write(draft)
      // Only count probes made after the draft, excluding the two install clicks.
      await chat.run('window.probes.clear()')
      await chat.until('window.probes.size >= 2', 'repeated checks after the agent finished', 90_000)
      assert.equal((await say()).doing, 'waiting'); assert.equal(which(), '0.1.0')
      chat.close(); page.close(); page = null
      await until(() => p.exitCode !== null, 'typing stopped and both windows closed', 120_000)
      await until(newInPlace, 'the new version is in place')
      await see(); chat = await detached()
      await chat.until(`document.querySelector('.box textarea')?.value === ${JSON.stringify(draft)}`, 'the separate draft after restart')
      assert.equal((await say()).version, '0.2.0')
    } finally { chat.close() }
  })
  if (process.argv[3]) await step('an old copy goes to the version with the new key, and that one to the next', async () => {
    assert.equal(LIST, 'windows-x64.txt', 'the checkout must have the first list again')
    const first = key
    // A release with both lists: the first key signs one, and the new key the other.
    const release = (v, name) => {
      const d = version(v, resolve(process.argv[3])), extra = join(web, name + '-new')
      make(d, name); make(d, name + '-new', 'other.pem', other)
      copyFileSync(join(extra, LIST), join(web, name, 'windows-x64.2.txt'))
    }
    release('0.3.0', 'first'); release('0.4.0', 'second')
    // What somebody with only the first key can make for a new copy.
    mkdirSync(join(web, 'thief')); copyFileSync(join(web, 'second', LIST), join(web, 'thief/windows-x64.2.txt'))
    // Starts without chats or half a thought of the steps before.
    await shut(); await back(); await until(() => { try { rmSync(data, { recursive: true, force: true }); return true } catch { return false } }, 'the data is gone'); mkdirSync(data)
    const jump = async (to, list) => {
      const u = await look(); assert.equal(u.problem, null); assert.equal(u.ready?.version, to)
      assert.deepEqual([...new Set(asked)].sort(), ['/' + list, `/Savrion-${to}-setup.exe`].sort())
      const gone = ended(p); void call({ do: 'install', anyway: false }).catch(() => {}); await gone
      page.close(); page = null; await until(() => newInPlace(to), `${to} is in place`, 120_000)
    }
    mode = 'first'; asked.length = 0; await open(); assert.equal((await say()).version, '0.1.0'); await jump('0.3.0', LIST)
    // Setup opened it with the key of the old copy, which the test gave. A real one has its own key in it.
    await shut(); key = other; asked.length = 0; await open(); assert.equal((await say()).version, '0.3.0')
    let u = await look(); assert.equal(u.problem, null); assert.equal(u.ready, null); assert.deepEqual([...new Set(asked)], ['/windows-x64.2.txt'], 'its own release is no news')
    mode = 'thief'; u = await look(); assert.match(u.problem ?? '', /wasn’t signed/); assert.equal(u.ready, null)
    assert.notEqual(first, other)
    mode = 'second'; asked.length = 0; await jump('0.4.0', 'windows-x64.2.txt')
    await see(); assert.equal((await say()).version, '0.4.0'); await shot('new-key')
  })
  console.log('Updates work.')
} finally {
  try { page?.close() } catch { /* gone */ }
  try { py('end', data) } catch { /* nothing left */ }
  server.close(); server.closeAllConnections(); rmSync(join(root, 'target/packaging/app-try'), { recursive: true, force: true })
  for (let i = 0; i < 60; i++) try { rmSync(top, { recursive: true, force: true }); break } catch { await sleep(200) }
}
