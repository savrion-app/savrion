// One round for one version: node perchat-measure.mjs <programs> <out.json> [starts] [chats]
// A copy of the ways of notes/bench-ade/measure.mjs, with the real window off screen and a pretend agent. Every round has a fresh
// folder, and the same chats in the same order. Each measurement adds one row to <out.json>.
//   start   the time until the box takes a letter, and the first picture. `meter`: Python says when the window began before the first look,
//           as measure.mjs does, so that time is in it. `after`: the same question asked afterwards. Both are upper limits.
//   rest    five finished chats, just started, untouched for 25 seconds.
//   chats   15 short chats in one session, then 15 more. After each lot 8 seconds later (as measure.mjs) and again 45 seconds later.
//           What a chat costs is the second lot against the first: by then what is read or warmed up once is there in both.
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { execFile, execFileSync } from 'node:child_process'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'
const [, , bin, out, starts = '3', chats = '15'] = process.argv, here = import.meta.dirname
process.env.E2E_OUT ??= join(tmpdir(), 'savrion-perchat-out')
const { flow, shop, sleep, str } = await import('../ui/test/e2e/lib.mjs')
const top = mkdtempSync(join(tmpdir(), 'savrion-perchat-')), saved = join(top, 'data'), log = join(top, 'agent.txt'), folder = shop(join(top, 'shop')); writeFileSync(log, '')
const rows = existsSync(out) ? JSON.parse(readFileSync(out, 'utf8')) : [], add = (row) => { rows.push({ ...row, at: new Date().toISOString() }); writeFileSync(out, JSON.stringify(rows, null, 1)); console.log(JSON.stringify(row)) }
const py = (...a) => promisify(execFile)('python', ['-I', join(here, 'memory.py'), ...a.map(String)], { encoding: 'utf8', windowsHide: true }).then((r) => r.stdout.trim())
const born = (t) => +execFileSync('python', ['-I', join(here, 'memory.py'), 'born', String(t.w.pid)], { encoding: 'utf8', windowsHide: true })
const memory = async (t, secs) => JSON.parse(await py(t.w.pid, t.w.engines().join(','), secs))
const box = `(() => { const e = document.querySelector('.start textarea'); return !!e && document.activeElement === e && e.checkVisibility() })()`, empty = box.replace('checkVisibility()', 'checkVisibility() && !e.value')
const seed = ({ data }) => { if (existsSync(saved)) cpSync(saved, data, { recursive: true }); writeFileSync(join(data, 'agents.json'), str({ own: [{ id: 'bench', name: 'Bench', command: `"${process.execPath}" "${join(here, 'agent.mjs')}" "${log}"`, on: true }] })) }
const size = (t) => t.main.send('Emulation.setDeviceMetricsOverride', { width: 1600, height: 1000, deviceScaleFactor: 1, mobile: false })
const done = (t) => t.events().filter((e) => e.type === 'turn.done').length
const pick = async (t) => {
  if (await t.run(`document.querySelector('[aria-label^="Model:"]')?.ariaLabel.includes('Bench one')`)) return
  for (let i = 0; ; i++) { await t.click('[aria-label^="Model:"]'); try { await t.click('.menu.models [role=option]', 'Bench one', 4000); break } catch (e) { if (i > 6) throw e; await t.key('Escape'); await sleep(800) } }
  await t.key('Escape'); await t.until(`!document.querySelector('.menu.models')`, 'the menu closes')
}
const shopAgain = async (t) => {
  await t.until(`document.querySelector('.start textarea') && document.querySelector('button[data-folder]')`, 'the start screen')
  if (await t.run(`document.querySelector('button[data-folder]').ariaLabel === 'Folder: shop'`)) return
  await t.click('button[data-folder]'); await t.click('.menu .mi', 'shop'); await t.until(`document.querySelector('button[data-folder]')?.ariaLabel === 'Folder: shop'`, 'the folder is chosen')
}
const chat = async (t, i, first) => {
  if (!first) { await t.key('n', { ctrl: true }); await t.until(empty, 'an empty box'); await sleep(120) }
  await shopAgain(t); await pick(t); const n = done(t); await t.say(`bench seed ${i}`); await t.wait(() => done(t) > n, 'an answer', 40_000); await sleep(200)
}
let good = true
const part = async (name, body) => { if (!await flow(name, body, { env: { SAVRION_FAKE_SPEED: '1' }, seed, programs: bin, limit: 900 })) good = false }

await part('five finished chats', async (t) => {
  await size(t); await t.folder(folder, 'shop'); for (let i = 0; i < 5; i++) await chat(t, i, !i)
  await sleep(1500); cpSync(t.data, saved, { recursive: true, filter: (f) => !/[\\/]data[\\/](webview|browser)([\\/]|$)|engine\.(address|lock)|\.lock$/.test(f) })
})
for (let i = 0; i < +starts; i++) for (const way of ['meter', 'after']) await part(`start ${i + 1} ${way}`, async (t) => {
  const early = way === 'meter' ? born(t) : 0; await size(t)
  await t.until(box, 'the box'); await t.main.send('Input.insertText', { text: 'a' })
  const p = await t.run(`(async () => { for (;;) { await new Promise((r) => requestAnimationFrame(() => { const c = new MessageChannel(); c.port1.onmessage = r; c.port2.postMessage(0) })); if (document.querySelector('.start textarea').value === 'a') return { typed: performance.now(), origin: performance.timeOrigin, paint: performance.getEntriesByName('first-contentful-paint')[0]?.startTime ?? 0 } } })()`)
  await sleep(1500)
  // The longest pieces of work that kept the page from anything else, by the file they are in.
  const held = await t.run(`new Promise((r) => { const o = new PerformanceObserver((l) => r(l.getEntries().flatMap((e) => e.scripts).filter((s) => s.duration > 30).map((s) => [Math.round(s.startTime), Math.round(s.duration), s.invokerType + ' ' + s.sourceURL.split('/').at(-1).replace(/-[^-]*\\.js/, '')]))); o.observe({ type: 'long-animation-frame', buffered: true }); setTimeout(() => r([]), 500) })`)
  const zero = early || born(t)
  add({ what: 'start', way, ready_ms: Math.round(p.origin + p.typed - zero), page_ms: Math.round(p.origin - zero), first_picture_ms: Math.round(p.origin + p.paint - zero), ready_in_page_ms: Math.round(p.typed), held })
})
await part('at rest', async (t) => { await size(t); await sleep(25_000); add({ what: 'rest', ...await memory(t, 15) }) })
await part('chats', async (t) => {
  await size(t); await sleep(1500); let i = 5
  const look = async (lot, when) => { const m = await memory(t, 12), c = (await t.main.send('Memory.getDOMCounters')).result; add({ what: 'chats', lot, when, ...m, elements: c.nodes, listeners: c.jsEventListeners }) }
  for (const lot of [1, 2]) { for (let k = 0; k < +chats; k++) await chat(t, i++, i === 6); await sleep(8000); await look(lot, 'soon'); await sleep(45_000); await look(lot, 'later') }
})
rmSync(top, { recursive: true, force: true }); process.exit(good ? 0 : 1)
