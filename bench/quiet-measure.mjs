// Processor, drawing, writes and memory at rest and while answers stream in, with pages of two versions in turn in one window.
//   node quiet-measure.mjs <programs> <out.json> <what> <seconds a turn> <order> [name=ui folder ...]
// Without another page (order "own") nothing is loaded again, so the window is as you start it. SETTLE: how many ms it waits before it measures.
// what: start (how long until the first picture and until the box takes a letter) | rest | chatrest | one | five | busy (one agent works and says nothing) | fivestart (five stream, the start screen is open) | with +trace: what is drawn and how often
// order: names with commas, such as old,new,new,old. "own" is the page of the program itself.
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { execFile, execFileSync } from 'node:child_process'
import { tmpdir } from 'node:os'
import { extname, join } from 'node:path'
import { promisify } from 'node:util'
import { pathToFileURL } from 'node:url'
const [, , bin, out, whats, each = '20', order = 'own', ...uis] = process.argv, here = import.meta.dirname, ui = Object.fromEntries(uis.map((x) => x.split('=')))
const e2e = process.env.SAVRION_SRC ?? join(here, '..')
const { flow, shop, sleep, str } = await import(pathToFileURL(join(e2e, 'ui/test/e2e/lib.mjs')))
const top = mkdtempSync(join(tmpdir(), 'savrion-quiet-')), log = join(top, 'agent.txt'), folder = shop(join(top, 'shop')); writeFileSync(log, ''); writeFileSync(join(folder, 'notes.md'), 'a small file')
const [what, trace] = whats.split('+'), res = { bin, what, order, at: new Date().toISOString(), turns: [] }, save = () => writeFileSync(out, JSON.stringify(res, null, 1))
const fresh = `(() => { const e = document.querySelector('.start textarea'); return !!e && document.activeElement === e && e.checkVisibility() && !e.value })()`
const seed = ({ data }) => writeFileSync(join(data, 'agents.json'), str({ own: [{ id: 'bench', name: 'Bench', command: `"${process.execPath}" "${join(here, process.env.AGENT ?? 'agent.mjs')}" "${log}"`, on: true }] }))
const pick = async (t) => {
  if (await t.run(`document.querySelector('[aria-label^="Model:"]')?.ariaLabel.includes('Bench one')`)) return
  for (let i = 0; ; i++) { await t.click('[aria-label^="Model:"]'); try { await t.click('.menu.models [role=option]', 'Bench one', 4000); break } catch (e) { if (i > 6) throw e; await t.key('Escape'); await sleep(800) } }
  await t.key('Escape'); await t.until(`!document.querySelector('.menu.models')`, 'the menu closes')
}
async function wire(url) {
  const ws = new WebSocket(url); await new Promise((y, n) => { ws.onopen = y; ws.onerror = n }); let n = 0; const wait = new Map(), on = new Map()
  ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id) { wait.get(d.id)?.(d); wait.delete(d.id) } else on.get(d.method)?.(d.params) }
  return { on: (m, f) => on.set(m, f), send: (method, params = {}) => new Promise((y) => { wait.set(++n, (d) => y(d.result ?? { error: d.error })); ws.send(JSON.stringify({ id: n, method, params })) }), close: () => ws.close() }
}
const portOf = (t) => +readFileSync(join(t.data, 'webview/EBWebView/DevToolsActivePort'), 'utf8').split('\n')[0]
const kinds = { '.js': 'text/javascript', '.css': 'text/css', '.html': 'text/html', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.png': 'image/png', '.json': 'application/json', '.wasm': 'application/wasm' }
let served = null
/// The page of another version, without building the program again.
async function swap(t, name) {
  served?.close(); served = null; const dir = ui[name]
  if (dir) {
    const p = (await (await fetch(`http://127.0.0.1:${portOf(t)}/json`)).json()).find((x) => x.type === 'page'), w = await wire(p.webSocketDebuggerUrl); served = w
    w.on('Fetch.requestPaused', (r) => { const u = new URL(r.request.url), f = join(dir, u.pathname === '/' ? 'index.html' : u.pathname); if (r.request.method !== 'GET' || !existsSync(f)) return void w.send('Fetch.continueRequest', { requestId: r.requestId }); w.send('Fetch.fulfillRequest', { requestId: r.requestId, responseCode: 200, responseHeaders: [{ name: 'content-type', value: kinds[extname(f)] ?? 'application/octet-stream' }], body: readFileSync(f).toString('base64') }) })
    await w.send('Fetch.enable', { patterns: [{ urlPattern: '*://tauri.localhost/*' }] })
  }
  await t.w.main.send('Page.reload', { ignoreCache: true }); await sleep(3000); await t.until(`!!document.querySelector('.nav, .start textarea')`, 'the page')
  if (dir) { const has = readFileSync(join(dir, 'index.html'), 'utf8').match(/assets\/index-[^"]+\.js/)[0]; if (!await t.run(`[...document.scripts].some((s) => s.src.endsWith(${str(has)}))`)) throw Error('not the page of ' + name) }
}
async function traced(t, secs) {
  const v = await (await fetch(`http://127.0.0.1:${portOf(t)}/json/version`)).json(), w = await wire(v.webSocketDebuggerUrl), all = []; let end; const ended = new Promise((y) => (end = y))
  w.on('Tracing.dataCollected', (x) => all.push(...x.value)); w.on('Tracing.tracingComplete', () => end())
  await w.send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { includedCategories: ['devtools.timeline', 'cc', 'viz', 'gpu', 'toplevel', 'v8', 'blink.user_timing', 'disabled-by-default-devtools.timeline'], excludedCategories: ['*'] } })
  await sleep(secs * 1000); await w.send('Tracing.end'); await Promise.race([ended, sleep(20000)]); w.close()
  const P = {}, T = {}, o = {}; for (const e of all) { if (e.name === 'process_name') P[e.pid] = e.args.name; if (e.name === 'thread_name') T[e.pid + ' ' + e.tid] = e.args.name }
  for (const e of all) { if (!'XBIbn'.includes(e.ph)) continue; const k = `${P[e.pid] ?? e.pid}/${T[e.pid + ' ' + e.tid] ?? e.tid}: ${e.name}`, x = (o[k] ??= [0, 0]); x[0]++; x[1] += e.dur ?? 0 }
  return Object.entries(o).map(([k, [n, d]]) => [k, +(n / secs).toFixed(1), +(d / 1000 / secs).toFixed(2)]).sort((a, b) => b[2] - a[2] || b[1] - a[1]).slice(0, 130)
}
const metrics = async (t) => Object.fromEntries((await t.w.main.send('Performance.getMetrics')).result.metrics.map((m) => [m.name, m.value]))
/// Counts in the page: asked frames, timers by where they were asked, changes of elements, what moves, and what is written to its storage.
const count = `(() => { const c = window.Q = { raf: {}, timers: {}, dom: 0, kept: {}, from: performance.now() }, at = () => ((new Error().stack ?? '').split('\\n')[3] ?? '').trim().replace(/https?:\\/\\/[^/]+\\/assets\\//, '').slice(0, 90), up = (o, k, n = 1) => { o[k] = (o[k] ?? 0) + n }
  const f = requestAnimationFrame, s = setTimeout, k = Storage.prototype.setItem; window.requestAnimationFrame = (g) => { up(c.raf, at()); return f(g) }; window.setTimeout = (g, ms, ...a) => { up(c.timers, at() + ' ' + Math.round(ms ?? 0)); return s(g, ms, ...a) }
  Storage.prototype.setItem = function (a, b) { up(c.kept, a.split(':')[0], b.length); up(c.kept, a.split(':')[0] + ' times'); return k.call(this, a, b) }
  new MutationObserver((l) => { c.dom += l.length }).observe(document, { subtree: true, childList: true, characterData: true, attributes: true }); return 1 })()`
/// Lines only glide in a chat that stays at its end. Where a chat opens depends on when you left it, so it is brought there, and looked at again afterwards.
const toEnd = `(() => { const b = document.querySelector('[data-chat]'); b.scrollTop = 1e9; return 1 })()`, fromEnd = `(() => { const b = document.querySelector('[data-chat]'); return Math.max(0, Math.round(b.scrollHeight - b.clientHeight - b.scrollTop)) || 0 })()`
await flow('quiet ' + whats, async (t) => {
  if (what === 'start') {
    const born = +execFileSync('python', ['-I', join(here, 'quiet-cpu.py'), 'born', String(t.w.pid)], { encoding: 'utf8', windowsHide: true })
    await t.until(`!!document.querySelector('.start textarea')`, 'the box'); const first = await t.run(`performance.timeOrigin + (performance.getEntriesByName('first-contentful-paint')[0]?.startTime ?? NaN)`)
    await t.run(`document.querySelector('.start textarea').focus()`); await t.w.main.send('Input.insertText', { text: 'a' })
    const typed = await t.run(`new Promise((r) => { const f = () => document.querySelector('.start textarea').value === 'a' ? r(performance.timeOrigin + performance.now()) : requestAnimationFrame(f); f() })`)
    res.turns.push({ name: order, first_picture_ms: Math.round(first - born), takes_a_letter_ms: Math.round(typed - born) }); save(); console.log(str(res.turns.at(-1))); return
  }
  await t.w.main.send('Performance.enable')
  await t.w.main.send('Emulation.setDeviceMetricsOverride', { width: 1600, height: 1000, deviceScaleFactor: 1, mobile: false })
  await t.until(fresh, 'the box'); await t.folder(folder, 'shop'); await pick(t)
  const names = order.split(','), secs = names.length * (+each + 7) + 40, many = what === 'one' || what === 'busy' ? 1 : what.startsWith('five') ? 5 : 0; let task = null
  if (!many) for (let i = 0; i < 3; i++) { if (i) { await t.key('n', { ctrl: true }); await t.until(fresh, 'an empty box'); await sleep(300); await pick(t) } await t.say('bench seed ' + i); await t.until(`document.body.innerText.includes('The repository is unchanged')`, 'an answer'); await sleep(500); task ??= await t.task() }
  for (let i = 0; i < many; i++) { if (i) { await t.key('n', { ctrl: true }); await t.until(fresh, 'an empty box'); await sleep(300); await pick(t) } await t.say(`bench ${what === 'busy' ? 'busy' : 'stream'} ${secs}`); await t.until(`!!document.querySelector('.title h1')`, 'the chat'); await sleep(700); task ??= await t.task() }
  for (const [i, name] of names.entries()) {
    if (name !== 'own' || names.length > 1) await swap(t, name)
    if (what === 'rest' || what === 'fivestart') { if (!await t.run(`!!document.querySelector('.start textarea')`)) await t.key('n', { ctrl: true }); await t.until(`!!document.querySelector('.start textarea')`, 'the start screen') }
    else { await t.run(`document.querySelector('.nav.task[data-key=' + JSON.stringify(${str(task)}) + ']').click()`); await t.until(`!!document.querySelector('[data-chat] .md')`, 'the chat') }
    if (many && what !== 'fivestart') await t.run(toEnd)
    await sleep(many ? 2500 : +(process.env.SETTLE ?? 6000)); const x = { name }
    if (trace) { x.trace = await traced(t, 4); await t.run(count); await sleep(6000); x.page = await t.run(`({ ...Q, ms: performance.now() - Q.from, moves: document.getAnimations().map((a) => (a.effect?.target?.className?.baseVal ?? a.effect?.target?.className ?? '') + ' ' + (a.animationName ?? '') + ' ' + a.playState) })`); if (process.env.SHOT) await t.w.shot(process.env.SHOT + '-' + i + '.png') }
    else {
      const a = await metrics(t); Object.assign(x, JSON.parse((await promisify(execFile)('python', ['-I', join(here, 'quiet-cpu.py'), t.w.pid, t.w.engines().join(','), each], { encoding: 'utf8', windowsHide: true })).stdout)); const b = await metrics(t), s = b.Timestamp - a.Timestamp, d = (k, m = 1) => +((b[k] - a[k]) / s * m).toFixed(2)
      x.page = { task_ms: d('TaskDuration', 1000), script_ms: d('ScriptDuration', 1000), layout_ms: d('LayoutDuration', 1000), style_ms: d('RecalcStyleDuration', 1000), layouts: d('LayoutCount'), styles: d('RecalcStyleCount'), heap_mb: +(b.JSHeapUsedSize / 1e6).toFixed(1), nodes: b.Nodes }
    }
    if (!trace && process.env.SHOT) await t.w.shot(process.env.SHOT + '-' + i + '.png')
    if (many && what !== 'fivestart') { x.from_end = await t.run(fromEnd); if (!(x.from_end < 60)) throw Error('the chat did not follow the answer: ' + x.from_end + ' px from its end') }
    x.chars = await t.run(`[...document.querySelectorAll('[data-chat] .md')].reduce((n, e) => n + e.textContent.length, 0)`); res.turns.push(x); save()
    if (!trace) console.log(what, name, 'cpu', x.cpu, 'Mcyc/s', x.mcyc, 'kB/s', x.write_kb, 'MB', x.mb, 'pc', x.pc_busy, str(Object.fromEntries(Object.entries(x.parts).map(([k, v]) => [k, [v.cpu, v.mcyc, v.write_kb, v.mb]]))), str(x.page), x.chars)
  }
  served?.close()
}, { env: { SAVRION_FAKE_SPEED: '1' }, seed, limit: 580 }).then((ok) => { if (!ok) process.exitCode = 1 })
save(); rmSync(top, { recursive: true, force: true })
