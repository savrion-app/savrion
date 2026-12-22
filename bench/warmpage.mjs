// Measures the builds of warmpage.sh in the real window, off screen, with the pretend agent.
//   node bench/warmpage.mjs <folder with old, new, plain, same and two> <out> <starts that count>
// The page itself writes down when its box is ready. The meter looks only 7 s after the start, so it's not in the way.
import { execFileSync, spawn } from 'node:child_process'
import { closeSync, copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, openSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, join } from 'node:path'
const [, , bins, out, counted] = process.argv, here = import.meta.dirname, sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const python = (file, ...a) => execFileSync('python', ['-I', file, ...a.map(String)], { encoding: 'utf8', windowsHide: true }).trim()
const meter = (...a) => python(join(here, 'warmpage.py'), ...a)
const med = (l) => { const s = [...l].sort((a, b) => a - b), n = s.length; return n % 2 ? s[n >> 1] : (s[n / 2 - 1] + s[n / 2]) / 2 }
const res = { at: new Date().toISOString(), runs: [], tries: [], traces: {} }, save = () => writeFileSync(join(out, 'warmpage.json'), JSON.stringify(res, null, 1))
const lanes = []

/// A profile of its own, that stays between the starts. warmpage.py only ends programs in a folder with such a name.
function lane(name, build) {
  const top = mkdtempSync(join(tmpdir(), 'savrion-warm-')), l = { name, top, data: join(top, 'data'), bin: join(top, 'bin'), n: 0 }
  mkdirSync(l.data); mkdirSync(l.bin); lanes.push(l); put(l, build); return l
}
function put(l, build, as = 'savrion.exe') {
  l.build = build
  for (const [from, to] of [['savrion.exe', as], ...(as === 'savrion.exe' ? [['savrion-engine.exe', 'savrion-engine.exe']] : [])]) for (let i = 0; ; i++) {
    // A program that just ended can hold its file a moment longer.
    try { copyFileSync(join(bins, build, from), join(l.bin, to)); break } catch (e) { if (i > 50) throw e; Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 200) }
  }
}
const port = (l) => join(l.data, 'webview/EBWebView/DevToolsActivePort')
/// The prepared programs that WebView2 keeps.
const kept = (l) => {
  const at = join(l.data, 'webview/EBWebView/Default/Code Cache/js'); let files = 0, bytes = 0
  try { for (const f of readdirSync(at, { withFileTypes: true, recursive: true })) if (f.isFile()) { files++; bytes += statSync(join(f.parentPath, f.name)).size } } catch { /* not there */ }
  return { files, kb: Math.round(bytes / 1024) }
}
const launch = (l, args = '', as = 'savrion.exe') => {
  const env = { ...process.env, SAVRION_DATA: l.data, SAVRION_POS: '-6000,60', SAVRION_FAKE_SPEED: '20', WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: ('--remote-debugging-port=0 ' + args).trim() }
  for (const k of Object.keys(env)) if (k.toUpperCase() === 'WEBVIEW2_USER_DATA_FOLDER') delete env[k]
  const fd = openSync(join(l.top, 'window.txt'), 'a')
  try { return spawn(join(l.bin, as), ['--fake'], { stdio: ['ignore', 'ignore', fd], windowsHide: true, env }) } finally { closeSync(fd) }
}
/// Ends the window. Its web view notices that and closes by itself, so it can still write what it keeps.
async function end(l, p) {
  p?.kill(); let left = []
  for (const t = Date.now(); Date.now() - t < 20_000; await sleep(200)) if (!(left = JSON.parse(meter('browsers', basename(l.top)))).length) break
  meter('end', basename(l.top))
  for (const pid of left) try { process.kill(pid) } catch { /* gone */ }
  if (left.length) await sleep(500)
  for (let i = 0; i < 50 && existsSync(port(l)); i++) { try { rmSync(port(l), { force: true }) } catch { /* still in use */ } await sleep(100) }
  return left.length
}
/// Speaks with the page. Events of the browser come in `heard`.
async function connect(l, ms = 30_000) {
  let page
  for (const t = Date.now(); !page; await sleep(100)) {
    try { page = (await (await fetch(`http://127.0.0.1:${readFileSync(port(l), 'utf8').split('\n')[0].trim()}/json`)).json()).find((x) => x.type === 'page') } catch { /* not yet */ }
    if (!page && Date.now() - t > ms) throw new Error('no page. The window said: ' + readFileSync(join(l.top, 'window.txt'), 'utf8').slice(-800))
  }
  res.browser ??= (await (await fetch(new URL('/json/version', page.webSocketDebuggerUrl.replace('ws:', 'http:')))).json()).Browser
  const ws = new WebSocket(page.webSocketDebuggerUrl), wait = new Map(), heard = []; let n = 0
  await new Promise((r, no) => { ws.onopen = r; ws.onerror = () => no(new Error('no connection with the page')) })
  ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id) { wait.get(d.id)?.(d); wait.delete(d.id) } else heard.push(d) }
  const send = (method, params = {}) => new Promise((r, no) => { const id = ++n, t = setTimeout(() => no(new Error('no answer to ' + method)), 30_000); wait.set(id, (d) => { clearTimeout(t); if (d.error) no(new Error(d.error.message)); else r(d.result) }); ws.send(JSON.stringify({ id, method, params })) })
  const run = async (expression) => { const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text); return r.result.value }
  const until = async (expression, ms = 20_000) => { for (const t = Date.now(); ; await sleep(100)) { const v = await run(expression); if (v) return v; if (Date.now() - t > ms) throw new Error('waited too long for ' + expression) } }
  return { send, run, until, heard, close: () => ws.close() }
}
const FACTS = `(() => { const m = (n) => performance.getEntriesByName(n)[0]?.startTime, n = performance.getEntriesByType('navigation')[0]
  return { warm: document.documentElement.dataset.warm, origin: performance.timeOrigin, html: n.responseEnd, script: m('warm-script'), paint: m('first-contentful-paint'), box: m('warm-box'), files: performance.getEntriesByType('resource').filter((r) => r.name.endsWith('.js')).length, agent: navigator.userAgent.match(/Edg\\/\\S+/)?.[0] } })()`

/// One start. Times in ms: `page` until the page begins, the others from the start of the program and (`p…`) of the page.
async function one(l, why, { args, also } = {}) {
  const before = kept(l), p = launch(l, args); l.n++
  try {
    await sleep(7000)
    const born = +meter('born', p.pid), c = await connect(l); await c.until(`!!performance.getEntriesByName('warm-box')[0]`)
    const f = await c.run(FACTS), at = f.origin - born, r = (x) => Math.round(x * 10) / 10
    await also?.(c); c.close(); await sleep(1500)
    const run = { lane: l.name, build: l.build, why, n: l.n, warm: f.warm, page: r(at), script: r(at + f.script), paint: r(at + f.paint), box: r(at + f.box), phtml: r(f.html), pscript: r(f.script), ppaint: r(f.paint), pbox: r(f.box), files: f.files, agent: f.agent, before }
    run.forced = await end(l, p); run.after = kept(l); res.runs.push(run); save()
    console.log(`${l.name} ${l.build} ${why} ${l.n}: ${f.warm}, page ${run.page}, picture ${run.paint}, box ${run.box} | in the page: script ${run.pscript}, picture ${run.ppaint}, box ${run.pbox} | kept ${before.files} files ${before.kb} KB, after ${run.after.files} files ${run.after.kb} KB`)
    return run
  } catch (e) { await end(l, p); throw e }
}
/// The very first start: a project is added, so that every start after it opens the ordinary start screen.
async function begin(l) {
  const shop = join(l.top, 'shop'), p = launch(l); l.n++; cpSync(join(here, '../fixtures/shop'), shop, { recursive: true })
  try {
    const c = await connect(l); await c.until(`!!document.querySelector('textarea')`, 40_000)
    await c.run(`localStorage.setItem('greeted', 'true'); window.__TAURI_INTERNALS__.invoke('send', { m: ${JSON.stringify(JSON.stringify({ id: 900_001, cmd: 'project.add', args: { folder: shop } }))} }).then(() => 1)`)
    // The browser writes down late what a page keeps.
    await sleep(8000); c.close()
  } finally { await end(l, p) }
  return l
}
const attempt = async (what, f) => { try { await f() } catch (e) { console.log(`FAILED ${what}: ${e.message}`); (res.failed ??= []).push({ what, why: e.message }); save(); process.exitCode = 1 } }
const expect = (what, run, warm) => { const ok = run.warm === warm; console.log(`${ok ? 'GOOD' : 'WRONG'}: ${what} shows ${run.warm}`); (res.pages ??= []).push({ what, ok, shows: run.warm, wanted: warm }); if (!ok) process.exitCode = 1; save() }

/// What the engine of the page says about its kept program: used, how large, refused.
const COMPILE = /^v8\.(compile|compileModule)$|cache|deserializ/i
const short = (events) => events.filter((e) => COMPILE.test(e.name)).map((e) => ({ name: e.name, ms: (e.dur ?? 0) / 1000, file: (e.args?.data?.url ?? e.args?.fileName)?.split('/').at(-1), data: e.args?.data }))
async function traces(l) {
  const cats = ['v8', 'devtools.timeline', 'disabled-by-default-v8.compile', 'disabled-by-default-devtools.timeline']
  await attempt(`trace of a reload, ${l.name}`, () => one(l, 'trace of a reload', { also: async (c) => {
    // The box really takes text.
    await c.send('Input.insertText', { text: 'a' }); await c.until(`document.querySelector('.start textarea').value === 'a'`)
    await c.send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { includedCategories: cats } }); await c.send('Page.reload'); await sleep(4000); await c.send('Tracing.end')
    for (let i = 0; i < 100 && !c.heard.some((h) => h.method === 'Tracing.tracingComplete'); i++) await sleep(100)
    res.traces[l.name + ' reload'] = short(c.heard.filter((h) => h.method === 'Tracing.dataCollected').flatMap((h) => h.params.value)); save()
  } }))
  const file = join(l.top, 'start.json')
  await attempt(`trace of a start, ${l.name}`, async () => {
    await one(l, 'trace of a start', { args: `--trace-startup=${cats.join(',')} --trace-startup-duration=5 --trace-startup-format=json --trace-startup-file=${file}` })
    if (!existsSync(file)) return console.log('WebView2 wrote no trace of a start')
    const t = JSON.parse(readFileSync(file, 'utf8')); res.traces[l.name + ' start'] = short(t.traceEvents ?? t); save()
  })
  for (const how of ['reload', 'start']) for (const e of (res.traces[`${l.name} ${how}`] ?? []).filter((e) => e.file || e.ms > 3).sort((a, b) => b.ms - a.ms).slice(0, 8)) console.log(`  ${l.name} ${how}`, JSON.stringify(e))
}

try {
  const old = lane('old', 'old'), next = lane('new', 'new'), plain = lane('plain', 'plain'), turns = [old, next, plain]
  for (const l of turns) await begin(l)
  // Forwards, then backwards, so that a machine that gets slower or faster counts for all of them.
  for (let i = 0; i < +counted + 3; i++) for (const l of i % 2 ? [...turns].reverse() : turns) {
    const why = i < 3 ? 'warming up' : 'counts'
    // Once more after a start that failed, so that one bad moment of the machine doesn't end it all. It's written down.
    try { await one(l, why) } catch (e) { console.log(`FAILED ${l.name} ${i}: ${e.message}`); (res.failed ??= []).push({ what: l.name + ' ' + i, why: e.message }); await one(l, why) }
  }

  const names = ['page', 'script', 'paint', 'box', 'pscript', 'ppaint', 'pbox'], of = (l) => res.runs.filter((r) => r.lane === l.name && r.why === 'counts')
  res.table = {}
  for (const l of turns) { res.table[l.name] = Object.fromEntries(names.map((n) => { const v = of(l).map((r) => r[n]); return [n, { median: med(v), min: Math.min(...v), max: Math.max(...v), n: v.length }] })); console.log(l.name, JSON.stringify(res.table[l.name])) }
  // In pairs of the same turn, and how sure that is: the middle 95% of 5,000 draws.
  for (const l of [next, plain]) for (const n of ['paint', 'box', 'ppaint', 'pbox']) {
    const a = of(old), b = of(l), d = a.map((r, i) => r[n] - b[i][n]), draws = Array.from({ length: 5000 }, () => med(d.map(() => d[Math.floor(Math.random() * d.length)]))).sort((x, y) => x - y)
    const line = { lane: l.name, what: n, sooner: med(d), from: draws[125], to: draws[4875] }; (res.gain ??= []).push(line); console.log('SOONER', JSON.stringify(line))
  }
  save()
  for (const l of [old, next]) await traces(l)

  // Another page may never come from what is kept.
  await attempt('other pages', async () => {
    const goes = async (build, warm, what) => { put(next, build); for (let i = 1; i <= 4; i++) expect(`${what}, start ${i}`, await one(next, what), warm) }
    await goes('same', 'warmpage-two', 'the same names and length, another program')
    await goes('new', 'warmpage-one', 'back again')
    await goes('two', 'warmpage-two', 'an update')
  })
  // A WebView2 that doesn't have the switch any more: switched off, which wins from switched on.
  await attempt('without the switch', async () => {
    const l = await begin(lane('ignored', 'new')); for (let i = 0; i < 6; i++) expect(`the switch taken away, start ${i + 1}`, await one(l, 'the switch taken away', { args: '--disable-features=msWebView2CodeCache' }), 'warmpage-one')
  })
  // Right after an update the web view of the version before can still be there, with other arguments. WebView2 refuses to share then.
  for (const [from, to] of [['old', 'old'], ['old', 'new'], ['new', 'old']]) await attempt(`${from} to ${to}`, async () => {
    const l = await begin(lane(`${from} to ${to}`, from)); put(l, to, 'savrion-next.exe')
    for (const pause of [0, 0, 0, 100, 300, 1000, 2000]) {
      const a = launch(l); await sleep(6000); a.kill()
      await new Promise((r) => (a.exitCode !== null || a.signalCode ? r() : a.once('exit', r))); await sleep(pause)
      const alive = JSON.parse(meter('browsers', basename(l.top))).length, b = launch(l, '', 'savrion-next.exe'); let opened = false, why
      await sleep(5000)
      try { const c = await connect(l, 15_000); await c.until(`!!performance.getEntriesByName('warm-box')[0]`); opened = b.exitCode === null; c.close() } catch (e) { why = e.message }
      const t = { from, to, pause, alive, opened, ended: b.exitCode, why }; res.tries.push(t); console.log('AFTER AN UPDATE', JSON.stringify(t)); save(); await end(l, b)
    }
  })
} catch (e) { console.log('STOPPED', e.stack); res.stopped = e.message; process.exitCode = 1 } finally {
  save()
  for (const l of lanes) { try { meter('end', basename(l.top)) } catch { /* nothing left */ } try { rmSync(l.top, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }) } catch { /* the machine is thrown away */ } }
}
