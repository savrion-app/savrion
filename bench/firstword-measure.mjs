// Variant of measure.mjs for branch claude/firstword: only the time from Enter to the first word in a NEW task, for two ways.
//   node firstword-measure.mjs <folder with savrion.exe> <out.json> cold|claude [how many]
// cold:   the pretend agent of agent.mjs (ACP, a real node process), which never starts ahead.
// claude: "Claude Code" played by the engine's own test agent (--fake). NOT the real Claude Code and no process of its own: it needs START ms
//         (default 400) before it hears anything, as a program that loads. It may start ahead while you type.
// Every measurement adds to <out.json>, so before and after can go in turns (firstword-turns.mjs).
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
const [, , bin, out, way = 'cold', n = '8'] = process.argv, here = import.meta.dirname, START = process.env.START ?? '400', REST = +(process.env.REST ?? 1200)
process.env.E2E_OUT ??= join(tmpdir(), 'savrion-first-out') // Never in the worktree of someone else.
const { flow, shop, sleep, str } = await import(pathToFileURL(join(process.env.SAVRION_SRC ?? join(here, '..'), 'ui/test/e2e/lib.mjs')))
const keep = mkdtempSync(join(tmpdir(), 'savrion-first-')), log = join(keep, 'agent.txt'), folder = shop(join(keep, 'shop')), cold = way === 'cold'; writeFileSync(log, '')
const seed = ({ data }) => { writeFileSync(join(data, 'agents.json'), str({ own: [{ id: 'bench', name: 'Bench', command: `"${process.execPath}" "${join(here, 'agent.mjs')}" "${log}"`, on: true }] })) }
const tools = `window.B ??= (() => { const b = { k: 0 }; addEventListener('keydown', (e) => { b.k = e.timeStamp }, true)
  b.drawn = () => new Promise((r) => requestAnimationFrame(() => { const c = new MessageChannel(); c.port1.onmessage = () => r(performance.now()); c.port2.postMessage(0) }))
  b.seen = (ms = 60000) => new Promise((r, no) => { const has = () => [...document.querySelectorAll('.md, [data-chat] p')].some((e) => /LEDGERMARK|LEDGER\\s+MARK/.test(e.textContent)); const stop = setTimeout(() => { o.disconnect(); no(Error('never seen')) }, ms)
    const o = new MutationObserver(() => { if (has()) { clearTimeout(stop); o.disconnect(); b.drawn().then(r) } }); o.observe(document.body, { subtree: true, childList: true, characterData: true }) })
  return b })(); 1`
const text = cold ? 'bench hi' : 'bench hi\nsay: LEDGER | MARK', model = cold ? 'Bench one' : null
const rows = existsSync(out) ? JSON.parse(readFileSync(out, 'utf8')) : [], marks = process.env.SAVRION_MARKS
let chosen
const pick = async (t) => {
  const on = () => t.run(`document.querySelector('[aria-label^="Model:"]')?.ariaLabel`)
  if (cold ? (await on())?.includes(model) : chosen && (await on()) === chosen) return
  if (!cold) { const first = await t.until(`(() => { const o = document.querySelector('[aria-label^="Model:"]'); return o && o.ariaLabel })()`, 'the model'); void first; await t.click('[aria-label^="Model:"]'); await t.until(`document.querySelector('.menu.models .pk-g')`, 'the models'); await sleep(400)
    const name = await t.run(`[...document.querySelectorAll('.menu.models .pk-g')].find((g) => (g.getAttribute('aria-label') ?? '').includes('Claude'))?.querySelector('[role=option] b')?.innerText`); if (!name) throw Error('no Claude in the menu: ' + await t.run(`document.querySelector('.menu.models').innerText`))
    await t.key('Escape'); await t.until(`!document.querySelector('.menu.models')`, 'closed'); await t.model('Claude', name); await sleep(300); chosen = await on(); return }
  for (let i = 0; ; i++) { await t.click('[aria-label^="Model:"]'); try { await t.click('.menu.models [role=option]', model, 4000); break } catch (e) { if (i > 6) throw e; await t.key('Escape'); await sleep(800) } }
  await t.key('Escape'); await t.until(`!document.querySelector('.menu.models')`, 'the menu closes')
}
const fresh = `(() => { const e = document.querySelector('.start textarea'); return !!e && document.activeElement === e && e.checkVisibility() && !e.value })()`
const shopAgain = async (t) => {
  if (await t.run(`document.querySelector('button[data-folder]')?.ariaLabel === 'Folder: shop'`)) return
  await t.click('button[data-folder]'); await t.click('.menu .mi', 'shop'); await t.until(`document.querySelector('button[data-folder]')?.ariaLabel === 'Folder: shop'`, 'the folder is chosen')
}
const done = (t) => t.events().filter((e) => e.type === 'turn.done').length
const env = { SAVRION_FAKE_SPEED: '1000', ...(cold ? {} : { SAVRION_FAKE_START: START }), ...(marks ? { SAVRION_MARKS: marks } : {}) }
const good = await flow('firstword ' + way, async (t) => {
  await t.w.main.send('Emulation.setDeviceMetricsOverride', { width: 1600, height: 1000, deviceScaleFactor: 1, mobile: false }); await t.run(tools)
  await t.folder(folder, 'shop'); await pick(t)
  // The first one makes what Savrion keeps of a folder, so it's another thing: kept apart.
  for (let i = 0; i <= +n; i++) {
    if (i) { await t.key('n', { ctrl: true }); await t.until(fresh, 'an empty box'); await sleep(300); await shopAgain(t); await pick(t); await sleep(300) }
    await t.say(text, { send: false }); await sleep(REST)
    const at = readFileSync(log, 'utf8').length, was = done(t), seen = t.run(`B.seen()`); await sleep(50); await t.key('Enter')
    const [s, k, o] = [await seen, await t.run('B.k'), await t.run('performance.timeOrigin')], l = readFileSync(log, 'utf8').slice(at).trim().split('\n').map((l) => l.split(' ')), of = (w) => { const x = l.find((x) => x[2] === w); return x ? Math.round(+x[0] - o - k) : null }
    const row = { bin, way, first: i === 0, total: Math.round(s - k), agent_begun: of('start'), agent_has_it: of('prompt'), at: new Date().toISOString(), enter: o + k }
    if (marks) row.marks = readFileSync(marks, 'utf8').split('\n').map((x) => [+x.split(' ')[0] - o - k, x.slice(x.indexOf(' ') + 1)]).filter((x) => x[0] > -5 && x[0] < s - k + 20)
    rows.push(row); console.log(JSON.stringify({ ...row, marks: undefined, bin: undefined })); await t.wait(() => done(t) > was, 'the turn ends'); await sleep(700)
  }
}, { env, seed })
writeFileSync(out, JSON.stringify(rows, null, 1)); try { rmSync(keep, { recursive: true, force: true }) } catch { console.log('left ' + keep) } process.exit(good ? 0 : 1)
