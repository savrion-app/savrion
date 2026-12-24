// The real window of Savrion, off screen and with the test agent. `node test/window/browser.mjs [folder with savrion.exe]`.
// It works on a copy of the two programs, so that a build can go on meanwhile, and ends only what it started.
// On Windows it talks to WebView2 over its debugging port. Mac and Linux (webkit.mjs) only on a hosted runner: there the window
// is on the screen of that machine, because WebKit draws nothing in a window that nobody can see.
import { execFileSync, spawn } from 'node:child_process'
import { chmodSync, closeSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, openSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { randomUUID } from 'node:crypto'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { endWebkit, hold, idsOf, screen, startWebkit } from './webkit.mjs'

export { screen }
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
export const windows = process.platform === 'win32', exe = windows ? '.exe' : ''
/// A machine of GitHub that is thrown away afterwards, where a window may be seen.
export const hosted = process.env.GITHUB_ACTIONS === 'true' && process.env.RUNNER_ENVIRONMENT === 'github-hosted'
const here = import.meta.dirname, from = process.argv[2] ?? join(here, '../../../target/debug')
/// The number of a key as Windows has it.
const KEYS = { Enter: 13, Escape: 27, Tab: 9, Backspace: 8, PageUp: 33, PageDown: 34, End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40 }
const py = (...a) => execFileSync('python', ['-I', join(here, 'look.py'), ...a.map(String)], { encoding: 'utf8', windowsHide: true, maxBuffer: 1 << 26 }).trim()

/// One page of WebView2, over its own port.
export async function cdp(port, ok = () => true) {
  let t
  for (const from = Date.now(); !t; await sleep(30)) {
    try { t = (await (await fetch(`http://127.0.0.1:${typeof port === 'function' ? await port() : port}/json`)).json()).find((t) => t.type === 'page' && ok(t)) } catch { /* not yet */ }
    if (!t && Date.now() - from > 40_000) throw new Error('no page at ' + port)
  }
  const ws = new WebSocket(t.webSocketDebuggerUrl)
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => { reject(new Error('WebView did not connect')); ws.close() }, 30_000)
    ws.onopen = () => { clearTimeout(timer); resolve() }
    ws.onerror = ws.onclose = () => { clearTimeout(timer); reject(new Error('WebView connection closed')) }
  })
  let n = 0, apart = false
  // `apart`: the frames that have a program of their own answer in a session of their own. `worlds`: where the scripts of each frame run.
  const wait = new Map(), errors = [], sessions = new Map(), worlds = new Map()
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data), at = d.sessionId ?? '', p = d.params
    if (d.id) { wait.get(d.id)?.(d); wait.delete(d.id) }
    else if (d.method === 'Runtime.exceptionThrown') { if (!at) errors.push(p.exceptionDetails.exception?.description ?? p.exceptionDetails.text) }
    else if (d.method === 'Runtime.executionContextCreated') { const { id, auxData } = p.context; if (auxData?.isDefault) worlds.set(`${at} ${id}`, { at, id, frame: auxData.frameId }) }
    else if (d.method === 'Runtime.executionContextDestroyed') worlds.delete(`${at} ${p.executionContextId}`)
    else if (d.method === 'Runtime.executionContextsCleared') { for (const [k, w] of worlds) if (w.at === at) worlds.delete(k) }
    else if (d.method === 'Target.attachedToTarget' && p.targetInfo.type === 'iframe') sessions.set(p.sessionId, send('Runtime.enable', {}, p.sessionId).catch(() => {}))
    else if (d.method === 'Target.detachedFromTarget') { sessions.delete(p.sessionId); for (const [k, w] of worlds) if (w.at === p.sessionId) worlds.delete(k) }
  }
  // A page that is replaced meanwhile never answers.
  const send = (method, params = {}, sessionId) => new Promise((r, no) => { const t = setTimeout(() => no(new Error(`No answer to ${method} ${(params.expression ?? '').slice(0, 90)}`)), 30_000); wait.set(++n, (d) => { clearTimeout(t); r(d) }); ws.send(JSON.stringify({ id: n, method, params, sessionId })) })
  await send('Runtime.enable')
  const said = async (where, f, args) => {
    const r = await send('Runtime.evaluate', { expression: typeof f === 'string' ? f : `(${f})(${args.map((a) => JSON.stringify(a)).join(',')})`, awaitPromise: true, returnByValue: true, userGesture: true, ...(where && { contextId: where.id }) }, where?.at || undefined)
    if (r.error) throw new Error(r.error.message)
    if (r.result?.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description ?? JSON.stringify(r.result.exceptionDetails.exception?.value ?? r.result.exceptionDetails.text))
    return r.result?.result?.value
  }
  const run = (f, ...args) => said(null, f, args)
  /// Runs something in a frame whose address has these words, between the scripts of that page itself: so it sees what they see.
  /// Without any scripts there it fails with `quiet`.
  const frame = async (words, f, ...args) => {
    if (!apart) { apart = true; await send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: false, flatten: true }) }
    let there = false
    for (const t = Date.now(); Date.now() - t < 4000; await sleep(80)) {
      await Promise.all(sessions.values())
      for (const at of [...[...sessions.keys()].reverse(), '']) {
        const tree = (await send('Page.getFrameTree', {}, at || undefined).catch(() => null))?.result?.frameTree
        const seek = (x) => (x.frame.url.includes(words) ? x.frame.id : (x.childFrames ?? []).map(seek).find(Boolean)), id = tree && (at ? seek(tree) : (tree.childFrames ?? []).map(seek).find(Boolean))
        if (!id) continue
        there = true
        const world = [...worlds.values()].findLast((w) => w.at === at && w.frame === id)
        if (world) return said(world, f, args)
      }
    }
    throw Object.assign(new Error(there ? `no scripts run in the frame at ${words}` : `no frame at ${words}`), { quiet: there })
  }
  const key = async (key, m = {}) => {
    const modifiers = (m.alt ? 1 : 0) + (m.ctrl ? 2 : 0) + (m.shift ? 8 : 0), code = KEYS[key] ?? key.toUpperCase().charCodeAt(0)
    const k = { key, modifiers, windowsVirtualKeyCode: code, code: key.length === 1 ? (/\d/.test(key) ? 'Digit' + key : 'Key' + key.toUpperCase()) : key }
    await send('Input.dispatchKeyEvent', { type: 'keyDown', ...k, text: key === 'Enter' && !modifiers ? '\r' : undefined }); await send('Input.dispatchKeyEvent', { type: 'keyUp', ...k })
  }
  /// What the page looks like, with its frames in it.
  const shot = async (file) => writeFileSync(file, Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).result.data, 'base64'))
  const until = async (f, what, ms = 15_000) => { for (const t = Date.now(); ; await sleep(40)) { const v = await run(typeof f === "string" ? `(${f}) instanceof Node || (${f})` : f); if (v) return v; if (Date.now() - t > ms) throw new Error(`Waited too long for: ${what}`) } }
  const mouse = async (x, y, type = 'click') => { for (const t of type === 'click' ? ['mouseMoved', 'mousePressed', 'mouseReleased'] : [type]) await send('Input.dispatchMouseEvent', { type: t, x, y, button: t === 'mouseMoved' ? 'none' : 'left', buttons: t === 'mousePressed' ? 1 : 0, clickCount: 1 }) }
  return { send, run, frame, until, errors, wrong: async () => errors, mouse, key, type: (text) => send('Input.insertText', { text }), shot, close: () => ws.close() }
}

/// `web`: answers of our own small server, by path. `seed({ data, top, bin })` runs before the window starts, can put files
/// in its data and gives more of its surroundings. `programs`: another folder to begin with. `lost(files)`: hears where the logs
/// are when the window never came.
export async function withWindow(web, use, env = {}, seed, { programs = from, lost } = {}) {
  if (!windows && !hosted) throw new Error('On Mac and Linux this only runs on a machine of GitHub, because the window is seen there')
  const top = mkdtempSync(join(tmpdir(), 'savrion-window-')), data = join(top, 'data'), bin = join(top, 'bin')
  mkdirSync(data, { mode: 0o700 }); mkdirSync(bin)
  if (seed) env = { ...env, ...(await seed({ data, top, bin })) }
  // Never inherit a caller's WebView2 data. The launcher regression uses only our temporary main profile.
  const childEnv = { ...process.env }
  for (const key of Object.keys(childEnv)) if (key.toUpperCase() === 'WEBVIEW2_USER_DATA_FOLDER') delete childEnv[key]
  if (process.env.SAVRION_TEST_SHARED_PROFILE === '1') env = { ...env, WEBVIEW2_USER_DATA_FOLDER: join(data, 'webview') }
  // `SAVRION_POS: undefined` is an ordinary start, with everything that shows on a screen.
  if ('SAVRION_POS' in env && !env.SAVRION_POS && !hosted) throw new Error('A window that is seen is only for a machine of GitHub')
  const names = ['savrion' + exe, 'savrion-engine' + exe], put = (folder) => { for (const f of names) { rmSync(join(bin, f), { force: true }); copyFileSync(join(folder, f), join(bin, f)); chmodSync(join(bin, f), 0o755) } }
  put(programs)
  const heard = [], server = createServer((q, a) => {
    const url = new URL(q.url, 'http://x'); heard.push(q.method + ' ' + q.url)
    let body = ''; q.on('data', (d) => (body += d)); q.on('end', () => { const r = web(url, q, a, body); if (r !== undefined) a.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(r) })
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  const said = join(top, 'window.txt'), all = { ...childEnv, SAVRION_DATA: data, SAVRION_POS: windows ? '-6000,60' : process.platform === 'darwin' ? '0,40' : '20,20', SAVRION_FAKE_SPEED: '20', WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0', GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: join(top, 'none'), ...(process.platform === 'darwin' && { SAVRION_DRIVE_STORE: randomUUID() }), ...env }
  const logs = { 'window.txt': said, 'engine.log': join(data, 'engine.log'), 'outside.txt': join(data, 'outside.txt') }
  let p = null, own = null // `own`: the window itself. On Linux `p` is the program that drives it.
  const start = () => { const fd = openSync(said, 'a'); try { return spawn(join(bin, names[0]), ['--fake'], { stdio: ['ignore', 'ignore', fd], windowsHide: true, env: all }) } finally { closeSync(fd) } }
  const end = () => { if (!windows) return endWebkit(bin, p); try { p?.kill() } catch { /* gone */ } try { py('end', data) } catch { /* nothing left */ } }
  process.once('exit', end)
  // Why a browser of the window gave no port: whether the window still runs, what its folder holds and what it wrote.
  const why = (folder) => {
    const list = (d, depth = 2) => { try { return readdirSync(d, { withFileTypes: true }).map((e) => e.isDirectory() && depth > 1 ? `${e.name}/[${list(join(d, e.name), depth - 1)}]` : e.name).join(' ') } catch { return '-' } }
    let text = ''; try { text = readFileSync(said, 'utf8').trim().slice(-1500) } catch { /* nothing */ }
    return `the window ${p.exitCode === null ? 'still runs' : `ended with ${p.exitCode}`}; ${folder}: ${list(join(data, folder))}; crash reports: ${list(join(data, folder, 'EBWebView/Crashpad/reports'), 1)}; it said: ${text || 'nothing'}`
  }
  // WebView2 can still hold the file while it writes it: then it is not there yet.
  const read = (f) => { try { return readFileSync(f, 'utf8') } catch (e) { if (['ENOENT', 'EBUSY', 'EPERM'].includes(e.code)) return ''; throw e } }
  const port = async (folder) => { const f = join(data, folder, 'EBWebView/DevToolsActivePort'); let text; for (const t = Date.now(); !(text = read(f)); await sleep(30)) if (Date.now() - t > 40_000) throw new Error(`no port in ${folder}: ${why(folder)}`); return +text.split('\n')[0] }
  /// Starts the window and gives its page.
  const begin = async (ok) => {
    if (!windows) { const got = await startWebkit({ bin, top, said, env: all }); p = got.child; own = got.pid; return got.page }
    p = start(); own = p.pid; const main = await cdp(await port('webview'), ok); await main.send('Emulation.setFocusEmulationEnabled', { enabled: true }); return main
  }
  const ready = (main) => main.until(process.env.DEMO ? `document.querySelector('.side')` : `document.querySelector('textarea')`, 'the start screen', 40_000).catch(async (e) => { throw new Error(e.message + ': ' + (await main.run('location.href + " " + document.body.innerText.slice(0, 900)')) + (await main.wrong()).join()) })
  const forget = async () => { const f = join(data, 'webview/EBWebView/DevToolsActivePort'); for (const t = Date.now(); Date.now() - t < 10_000 && existsSync(f); await sleep(100)) try { rmSync(f) } catch { /* still in use */ } }
  try {
    const main = await (async () => { try { const m = await begin(); await ready(m); return m } catch (e) { try { await lost?.(logs) } catch { /* then only the words */ } throw e } })()
    const w = {
      bin, logs,
      /// Another version of the programs with the same data: what an update leaves behind, without its installer. The browser
      /// writes down late what the page keeps, so it gets the time for that.
      swap: async (folder) => {
        await sleep(8000); w.main.close()
        // The window starts its engine again, so this goes on until nothing holds the files.
        for (const t = Date.now(); ; await sleep(200)) { end(); try { put(folder); break } catch (e) { if (Date.now() - t > 40_000) throw e } }
        await forget(); await sleep(1500); w.main = await begin(); w.pid = own; await ready(w.main); return w.main
      },
      /// Ends the window as when the power goes, and starts it again with what it kept. The engine goes on.
      again: async () => {
        w.main.close(); p.kill(); await forget()
        await sleep(1500); w.main = await begin((t) => !t.url.includes('?chat=')); w.pid = own; return w.main
      },
      main, data, top, heard, pid: own, at: `http://127.0.0.1:${server.address().port}`, // The port is another one each time that the browser begins again.
      page: (ok) => cdp(() => port('browser/pages'), ok),
      pages: async () => (await (await fetch(`http://127.0.0.1:${await port('browser/pages')}/json`)).json()).filter((t) => t.type === 'page').length,
      /// What Windows draws of the whole window, with the page in it.
      shot: (file) => (windows ? py('shot', p.pid, file) : w.main.shot(file)),
      /// The whole screen of the runner on Mac and Linux, with what stands outside the page. Not on Windows: there the window is never on a screen.
      screen: (file) => { if (!windows) screen(file) },
      /// Ids of the engines that this test started (from its own copy of the program).
      engines: () => (windows ? JSON.parse(py('engines', data)) : idsOf(bin, names[1])),
      /// Pauses (`suspend`) or goes on with (`resume`) a process of this test, by its id.
      pause: (pid, how = 'suspend') => (windows ? py(how, data, pid) : hold(bin, pid, how)),
      /// Bytes of the processes of one of the two browsers.
      memory: (folder) => JSON.parse(py('memory', join(data, folder))),
      outside: () => { try { return readFileSync(join(data, 'outside.txt'), 'utf8') } catch { return '' } },
    }
    await use(w)
    w.main.close()
  } finally {
    server.close(); server.closeAllConnections(); end(); process.off('exit', end)
    for (let i = 0; i < 40; i++) try { rmSync(top, { recursive: true, force: true }); break } catch { await sleep(150) }
  }
}
