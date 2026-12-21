// The real window of Savrion, off screen and with the test agent. `node test/window/browser.mjs [folder with savrion.exe]`.
// It works on a copy of the two programs, so that a build can go on meanwhile, and ends only what it started.
import { execFileSync, spawn } from 'node:child_process'
import { closeSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, openSync, readdirSync, readFileSync, rmSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const here = import.meta.dirname, from = process.argv[2] ?? join(here, '../../../target/debug')
const py = (...a) => execFileSync('python', ['-I', join(here, 'look.py'), ...a.map(String)], { encoding: 'utf8', windowsHide: true, maxBuffer: 1 << 26 }).trim()

/// One page of WebView2, over its own port.
export async function cdp(port, ok = () => true) {
  let t, seen = 'nothing'
  for (const from = Date.now(); !t; await sleep(30)) {
    try {
      const all = await (await fetch(`http://127.0.0.1:${typeof port === 'function' ? await port() : port}/json`)).json()
      seen = JSON.stringify(all.map((x) => `${x.type} ${x.url}`)); t = all.find((t) => t.type === 'page' && ok(t))
    } catch (e) { seen = String(e?.cause?.code ?? e?.code ?? e?.message ?? e) }
    // A cold WebView2 on a hosted runner can take longer: SAVRION_CDP_WAIT (ms) gives it more time.
    if (!t && Date.now() - from > (Number(process.env.SAVRION_CDP_WAIT) || 40_000)) throw new Error(`no page at ${typeof port === 'function' ? 'the port in its file' : port}; last seen: ${seen.slice(0, 600)}`)
  }
  const ws = new WebSocket(t.webSocketDebuggerUrl)
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => { reject(new Error('WebView did not connect')); ws.close() }, 30_000)
    ws.onopen = () => { clearTimeout(timer); resolve() }
    ws.onerror = ws.onclose = () => { clearTimeout(timer); reject(new Error('WebView connection closed')) }
  })
  let n = 0; const wait = new Map(), errors = []
  ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id) { wait.get(d.id)?.(d); wait.delete(d.id) } else if (d.method === 'Runtime.exceptionThrown') errors.push(d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text) }
  // A page that is replaced meanwhile never answers.
  const send = (method, params = {}) => new Promise((r, no) => { const t = setTimeout(() => no(new Error(`No answer to ${method} ${(params.expression ?? '').slice(0, 90)}`)), 30_000); wait.set(++n, (d) => { clearTimeout(t); r(d) }); ws.send(JSON.stringify({ id: n, method, params })) })
  await send('Runtime.enable')
  const run = async (f, ...args) => {
    const r = await send('Runtime.evaluate', { expression: typeof f === 'string' ? f : `(${f})(${args.map((a) => JSON.stringify(a)).join(',')})`, awaitPromise: true, returnByValue: true, userGesture: true })
    if (r.result?.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description ?? JSON.stringify(r.result.exceptionDetails.exception?.value ?? r.result.exceptionDetails.text))
    return r.result?.result?.value
  }
  const until = async (f, what, ms = 15_000) => { for (const t = Date.now(); ; await sleep(40)) { const v = await run(typeof f === "string" ? `(${f}) instanceof Node || (${f})` : f); if (v) return v; if (Date.now() - t > ms) throw new Error(`Waited too long for: ${what}`) } }
  const mouse = async (x, y, type = 'click') => { for (const t of type === 'click' ? ['mouseMoved', 'mousePressed', 'mouseReleased'] : [type]) await send('Input.dispatchMouseEvent', { type: t, x, y, button: t === 'mouseMoved' ? 'none' : 'left', buttons: t === 'mousePressed' ? 1 : 0, clickCount: 1 }) }
  return { send, run, until, errors, mouse, close: () => ws.close() }
}

/// `web`: answers of our own small server, by path. `seed({ data, top, bin })` runs before the window starts, can put files
/// in its data and gives more of its surroundings.
export async function withWindow(web, use, env = {}, seed) {
  const top = mkdtempSync(join(tmpdir(), 'savrion-window-')), data = join(top, 'data'), bin = join(top, 'bin')
  mkdirSync(data); mkdirSync(bin)
  if (seed) env = { ...env, ...(await seed({ data, top, bin })) }
  // Never inherit a caller's WebView2 data. The launcher regression uses only our temporary main profile.
  const childEnv = { ...process.env }
  for (const key of Object.keys(childEnv)) if (key.toUpperCase() === 'WEBVIEW2_USER_DATA_FOLDER') delete childEnv[key]
  if (process.env.SAVRION_TEST_SHARED_PROFILE === '1') env = { ...env, WEBVIEW2_USER_DATA_FOLDER: join(data, 'webview') }
  for (const f of ['savrion.exe', 'savrion-engine.exe']) copyFileSync(join(from, f), join(bin, f))
  const heard = [], server = createServer((q, a) => {
    const url = new URL(q.url, 'http://x'); heard.push(q.method + ' ' + q.url)
    let body = ''; q.on('data', (d) => (body += d)); q.on('end', () => { const r = web(url, q, a, body); if (r !== undefined) a.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(r) })
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  const said = join(top, 'window.txt'), start = () => { const fd = openSync(said, 'a'); try { return spawn(join(bin, 'savrion.exe'), ['--fake'], { stdio: ['ignore', 'ignore', fd], windowsHide: true, env: { ...childEnv, SAVRION_DATA: data, SAVRION_POS: '-6000,60', SAVRION_FAKE_SPEED: '20', WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0', GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: join(top, 'none'), ...env } }) } finally { closeSync(fd) } }
  let p = start()
  const end = () => { try { p.kill() } catch { /* gone */ } try { py('end', data) } catch { /* nothing left */ } }
  process.once('exit', end)
  // Why a browser of the window gave no port: whether the window still runs, what its folder holds and what it wrote.
  const why = (folder) => {
    const list = (d, depth = 2) => { try { return readdirSync(d, { withFileTypes: true }).map((e) => e.isDirectory() && depth > 1 ? `${e.name}/[${list(join(d, e.name), depth - 1)}]` : e.name).join(' ') } catch { return '-' } }
    let text = ''; try { text = readFileSync(said, 'utf8').trim().slice(-1500) } catch { /* nothing */ }
    return `the window ${p.exitCode === null ? 'still runs' : `ended with ${p.exitCode}`}; ${folder}: ${list(join(data, folder))}; crash reports: ${list(join(data, folder, 'EBWebView/Crashpad/reports'), 1)}; it said: ${text || 'nothing'}`
  }
  const port = async (folder) => { const f = join(data, folder, 'EBWebView/DevToolsActivePort'); for (const t = Date.now(); !existsSync(f) || !readFileSync(f, 'utf8'); await sleep(30)) if (Date.now() - t > 40_000) throw new Error(`no port in ${folder}: ${why(folder)}`); return +readFileSync(f, 'utf8').split('\n')[0] }
  try {
    const main = await cdp(await port('webview')); await main.send('Emulation.setFocusEmulationEnabled', { enabled: true })
    await main.until(`document.querySelector('textarea')`, 'the start screen', 40_000).catch(async (e) => { throw new Error(e.message + ': ' + (await main.run('location.href + " " + document.body.innerText.slice(0, 900)')) + main.errors.join()) })
    const w = {
      /// Ends the window as when the power goes, and starts it again with what it kept. The engine goes on.
      again: async () => {
        w.main.close(); p.kill(); const f = join(data, 'webview/EBWebView/DevToolsActivePort')
        for (const t = Date.now(); Date.now() - t < 10_000 && existsSync(f); await sleep(100)) try { rmSync(f) } catch { /* still in use */ }
        await sleep(1500); p = start(); w.pid = p.pid; w.main = await cdp(await port('webview'), (t) => !t.url.includes('?chat=')); await w.main.send('Emulation.setFocusEmulationEnabled', { enabled: true }); return w.main
      },
      main, data, top, heard, pid: p.pid, at: `http://127.0.0.1:${server.address().port}`, // The port is another one each time that the browser begins again.
      page: (ok) => cdp(() => port('browser/pages'), ok),
      pages: async () => (await (await fetch(`http://127.0.0.1:${await port('browser/pages')}/json`)).json()).filter((t) => t.type === 'page').length,
      /// What Windows draws of the whole window, with the page in it.
      shot: (file) => py('shot', p.pid, file),
      /// Ids of the engines that this test started (from its own copy of the program).
      engines: () => JSON.parse(py('engines', data)),
      /// Pauses (`suspend`) or goes on with (`resume`) a process of this test, by its id.
      pause: (pid, how = 'suspend') => py(how, data, pid),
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
