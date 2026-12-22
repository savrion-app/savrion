// Working with files: text in all files. One part:
// node test/work.mjs stop. With SHOTS=<folder>: pictures, dark and light.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify, shots = process.env.SHOTS
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const send = (type, x, y, o) => p.cdp('Input.dispatchMouseEvent', { type, x, y, ...o })
  const find = (s, t = '') => `[...document.querySelectorAll(${str(s)})].find((e) => e.checkVisibility() && (e.ariaLabel || e.innerText || e.title || '').trim().startsWith(${str(t)}))`
  const at = async (s, t) => { await until(p, find(s, t), `${s} ${t ?? ''}`); return p.run(`(() => { const e = ${find(s, t)}; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + Math.min(r.width / 2, 60), r.y + r.height / 2] })()`) }
  const click = async (s, t, { right, mod = 0 } = {}) => { const [x, y] = await at(s, t), button = right ? 'right' : 'left'; await send('mouseMoved', x, y, { button: 'none' }); await send('mousePressed', x, y, { button, clickCount: 1, modifiers: mod }); await send('mouseReleased', x, y, { button, clickCount: 1, modifiers: mod }); await wait(60) }
  const n = (s) => p.run(`document.querySelectorAll(${str(s)}).length`), text = (s) => p.run(`(document.querySelector(${str(s)})?.innerText ?? '').replace(/\\s+/g, ' ')`)
  const sees = (t, s = 'body') => until(p, `(document.querySelector(${str(s)})?.innerText ?? '').replace(/\\s+/g, ' ').includes(${str(t)})`, `${t} in ${s}`), not = (s) => until(p, `!document.querySelector(${str(s)})`, `no ${s}`)
  const asked = (cmd) => p.run((c) => window.asked.filter((r) => r.cmd === c).map((r) => r.args), cmd)
  const shot = async (name) => { if (shots) writeFileSync(join(shots, name + '.png'), await p.shot()) }
  const open = async (q = '', w = 1440, h = 900, keep = false) => {
    await p.size(w, h); await p.open(`?full&still${q}`, keep); await p.run(() => { window.asked = []; window.heard = (r) => window.asked.push(r) })
    if (!keep) await click('.nav.task', 'Fix double'); else await until(p, `document.querySelector('.nav.task')`, 'the tasks')
    if (keep && !(await n('[data-tab=files]'))) await click('.nav.task', 'Fix double')
    await until(p, `document.querySelector('.review:not(.leaving)') || document.querySelector('.chat .box textarea')`, 'the task')
    if (await n('.review:not(.leaving)')) await click('.review .bar .b', 'Chat')
    await until(p, `document.querySelector('.chat .box textarea')`, 'the chat')
  }
  const files = async () => { await click('[data-tab=files]'); await until(p, `document.querySelector('.tr')`, 'the folders') }
  const rowOf = (path) => `.tr[data-path=${str(path)}]`
  /// By its whole path. Only the rows in view are there, so it's looked for.
  const row = async (path, o) => { const s = rowOf(path); for (let i = 0; i < 40 && !(await n(s)); i++) { await p.run((y) => { document.querySelector('.ft-r').scrollTop = y }, i * 200); await wait(50) } await click(s, '', o) }
  const inAll = async () => { await p.key('f', { ctrl: true, shift: true }); await until(p, `document.activeElement?.placeholder === 'Find text in all files'`, 'the box for text') }
  const choose = (t) => click('.menu .mi', t)
  const ctrl = { ctrl: true }
  const part = async (name, f) => { if (only && only !== name) return; try { await f() } catch (e) { if (process.env.SHOT) writeFileSync(process.env.SHOT, await p.shot()); throw e } assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }

  await part('search', async () => {
    await open(); await inAll()
    await p.type('lesson'); await until(p, `document.querySelectorAll('.sx-l').length > 5`, 'lines'); await sees('lines in', '.sx-s')
    assert.ok(await n('.sx-l mark') > 5); // The word is in view, also in a narrow list and far in a line.
    const seen = () => p.run(`[...document.querySelectorAll('.sx-l')].every((e) => { const m = e.querySelector('mark').getBoundingClientRect(), s = e.querySelector('span').getBoundingClientRect(); return m.right <= s.right + 1 })`); assert.ok(await seen())
    assert.ok(await n('.sx-f') > 1)
    assert.ok(!(await text('.sx')).includes('node_modules'))
    // The arrows go over the lines, and Enter opens the file there.
    await p.key('ArrowDown'); await p.key('ArrowDown'); const line = await p.run(`+document.querySelector('.sx-l.on i').innerText`); await p.key('Enter')
    await until(p, `document.querySelector('.fp .dl.cur')`, 'the line'); assert.equal(await p.run(`+document.querySelector('.fp .dl.cur .num').innerText`), line)
    await wait(100); assert.ok(await seen(), 'next to an open file'); await shot('search')
    const many = await n('.sx-l'); await click('.sx-o button', 'Match capitals'); await p.run(() => document.querySelector('.ft-f input').select()); await p.type('LESSON'); await sees('No file has “LESSON” in it', '.sx')
    await click('.sx-o button', 'Match capitals'); await until(p, `document.querySelectorAll('.sx-l').length === ${many}`, 'all again')
    await click('.sx-o button', 'Whole words'); await p.run(() => document.querySelector('.ft-f input').select()); await p.type('lesso'); await sees('No file has “lesso” in it', '.sx')
    // Esc empties the box, and once more goes back to the names.
    await p.run(() => document.querySelector('.ft-f input').focus()); await p.key('Escape'); await sees('Type a word', '.sx'); await p.key('Escape'); await until(p, `document.querySelector('.tr')`, 'the folders')
  })

  await part('stop', async () => {
    await open('&slowsearch&largefile'); await inAll(); await p.type('const'); await until(p, `document.querySelectorAll('.sx-l').length > 0`, 'the first ones come early')
    await click('.sx-s .b', 'Stop'); await sees('Stopped.', '.sx-s'); const was = await n('.sx-l'); await wait(500); assert.equal(await n('.sx-l'), was); assert.equal((await asked('task.search.stop')).length, 1)
    // Something else in the box ends the last one by itself.
    await p.type(' '); await until(p, `window.asked.filter((r) => r.cmd === 'task.search').length === 2`, 'a new search')
  })

  await part('looks', async () => {
    await open(); await inAll(); await p.type('lesson'); await until(p, `document.querySelectorAll('.sx-l').length > 5`, 'lines'); await wait(150); await shot('search-dark'); await p.media({ 'prefers-color-scheme': 'light' }); await wait(400); await shot('search-light')
  })
})
