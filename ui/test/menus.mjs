// A menu whose line opens a second list: with the mouse, with the keyboard, in the middle of a double click, and at the edge of the window.
// node test/menus.mjs, after npm run demo. With a word only the parts with that word in their name. Pictures too: SHOTS=<folder>
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify, shots = process.env.SHOTS, T = 'Fix double'
await withEdge(async (p) => {
  const there = (s) => until(p, `document.querySelector(${str(s)})`, s), gone = () => until(p, `!document.querySelector('.menu')`, 'no menu')
  const items = () => p.run(() => [...document.querySelectorAll('.menu .mi')].map((x) => x.querySelector('.mi-t').innerText)), name = () => p.run(() => document.querySelector('.menu')?.getAttribute('aria-label')), on = () => p.run(() => document.activeElement.innerText.split('\n')[0].trim())
  const press = async (s, t, button = 'left', times = 1) => {
    const [x, y] = await p.run((s, t) => { const r = [...document.querySelectorAll(s)].find((b) => (b.title || b.innerText).trim().startsWith(t)).getBoundingClientRect(); return [r.x + Math.min(60, r.width / 2), r.y + r.height / 2] }, s, t)
    await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
    for (let n = 1; n <= times; n++) for (const type of ['mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button, clickCount: n })
    await wait(80)
  }
  const inside = () => p.run(() => { const r = document.querySelector('.menu').getBoundingClientRect(); return r.top >= 0 && r.left >= 0 && r.bottom <= innerHeight && r.right <= innerWidth })
  const open = async ([w, h] = [1366, 820], scheme = 'dark') => { await p.media({ 'prefers-color-scheme': scheme }); await p.size(w, h); await p.open('?full&still'); await there('.nav.task'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'the screens') }
  const menuOf = async (t = T) => { await press('.nav.task', t, 'right'); await there('.menu .mi') }
  const shot = async (n) => { if (shots) { await wait(450); writeFileSync(join(shots, n + '.png'), await p.shot()) } }
  const part = async (n, f) => { if (only && !n.includes(only)) return; await f(); assert.deepEqual(p.errors, [], n); console.log('ok   ' + n) }
  const COPY = ['Copy the title', 'Copy the whole chat', 'Save the chat as a file…'], OPEN = ['Its own window', 'Claude Code, in the terminal', 'Explorer']

  await part('the menu of a chat keeps what you use, and the rest is one line further', async () => {
    await open(); await menuOf(); const all = await items()
    for (const t of ['Open', 'Read the changes', 'Make a pull request', 'Ask on the side', 'Hand over to another agent…', 'Continue in a new chat', 'Pin', 'Rename', 'Mark as read', 'Put away until…', 'Archive', 'Open in', 'Copy or save', 'Delete']) assert.ok(all.includes(t) || (t === 'Mark as read' && all.includes('Mark as unread')), `${t} in ${all}`)
    for (const t of [...COPY, 'Explorer', 'Open in its own window', 'Show its copy in Explorer']) assert.ok(!all.includes(t), `${t} in ${all}`)
    await press('.menu .mi', 'Open in'); assert.deepEqual(await items(), OPEN); assert.equal(await name(), 'Open in'); assert.ok(await inside())
    await press('.menu-h.back', 'Open in'); assert.deepEqual(await items(), all); assert.equal(await on(), 'Open in')
    await press('.menu .mi', 'Copy or save'); assert.deepEqual(await items(), COPY); await press('.menu .mi', 'Copy the title'); await gone()
  })
  await part('the keyboard goes in and out, and Esc goes back one step', async () => {
    await open(); await menuOf(); await p.key('End'); await p.key('ArrowUp'); assert.equal(await on(), 'Copy or save')
    await p.key('ArrowRight'); assert.deepEqual(await items(), COPY); assert.equal(await on(), COPY[0]); await p.key('ArrowDown'); assert.equal(await on(), COPY[1])
    await p.key('ArrowLeft'); assert.equal(await on(), 'Copy or save'); await p.key('Enter'); assert.deepEqual(await items(), COPY)
    await p.key('Escape'); assert.equal(await on(), 'Copy or save'); await p.key('Escape'); await gone()
    // A letter still goes to a name, also in the second list.
    await menuOf(); await p.key('o'); await p.key('o'); await p.key('o'); assert.match(await on(), /^Open/); await p.key('Escape'); await gone()
  })
  await part('a double click takes nothing in the list that came', async () => {
    await open(); await menuOf(); await press('.menu .mi', 'Copy or save', 'left', 2); assert.equal(await name(), 'Copy or save'); assert.deepEqual(await items(), COPY)
    await wait(500); await press('.menu-h.back', 'Copy', 'left', 2); assert.ok((await items()).includes('Delete')); assert.equal(await p.run(() => document.querySelectorAll('.toast').length), 0)
    // Next to it, a press closes it as always.
    await press('.menu .mi', 'Open in'); await wait(500); await p.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x: 1000, y: 400, button: 'left', clickCount: 1 }); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x: 1000, y: 400, button: 'left', clickCount: 1 }); await gone()
  })
  await part('behind the three dots no name is broken in two', async () => {
    await open(); await press('.nav.task', 'Upgrade to Vite 8'); await there('[aria-label="More for this task"]')
    const flat = async () => { await there('.menu'); assert.deepEqual(await p.run(() => [...document.querySelectorAll('.menu .mi')].filter((x) => x.offsetHeight > 34).map((x) => x.innerText)), []); assert.ok(await inside()) }
    await p.run(() => document.querySelector('[aria-label="More for this task"]').click()); await flat(); assert.ok((await items()).includes('Stop and archive')); await press('.menu .mi', 'Open in'); await flat()
  })
  await part('the last chat of the list, in a low window', async () => {
    await open([900, 480]); const last = await p.run(() => { const b = [...document.querySelectorAll('.side-l .nav.task')].at(-1); b.scrollIntoView(); return b.title }); await menuOf(last.slice(0, 12)); assert.ok(await inside(), 'the menu')
    await press('.menu .mi', 'Copy or save'); assert.ok(await inside(), 'its second list')
  })
  if (shots) for (const scheme of ['dark', 'light']) {
    await open([1366, 820], scheme); await menuOf(); await shot(`menu-side-${scheme}`); await press('.menu .mi', 'Open in'); await shot(`menu-side-open-${scheme}`); await p.key('ArrowLeft'); await press('.menu .mi', 'Copy or save'); await shot(`menu-side-copy-${scheme}`)
  }
})
