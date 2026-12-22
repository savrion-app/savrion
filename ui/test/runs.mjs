// What an agent started and that goes on after its turn: the line above the message box, the sign in the sidebar, and Storage and memory.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify
await withEdge(async (p) => {
  const text = (s) => p.run(`document.querySelector(${str(s)})?.innerText ?? ''`), n = (s) => p.run(`document.querySelectorAll(${str(s)}).length`)
  const sees = (t, s = '.runs') => until(p, `(document.querySelector(${str(s)})?.innerText ?? '').replace(/\\s+/g, ' ').includes(${str(t)})`, `${t} in ${s}`)
  const click = async (s, t = '') => {
    const at = `[...document.querySelectorAll(${str(s)})].find((e) => e.checkVisibility() && (e.ariaLabel || e.innerText || '').trim().startsWith(${str(t)}))`
    await until(p, at, `${s} ${t}`); await p.run(`${at}.scrollIntoView({ block: 'nearest' })`); await wait(450)
    const [x, y] = await p.run(`(() => { const r = ${at}.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: 1 })
  }
  const open = async (q, review) => {
    await p.size(1440, 900); await p.open(`?full&${q}`); await p.run(() => { window.asked = []; window.heard = (r) => window.asked.push(r) })
    await click('.nav.task', 'Fix double'); await until(p, `document.querySelector('.review .runs, .review .bar')`, 'review'); if (!review) { await click('.review .bar .b', 'Chat'); await until(p, `document.querySelector('.dock .runs')`, 'the line') }
  }

  await open('runs', true)
  // In Review one website is the Run it line: a click opens it, Stop stands beside it.
  await sees('localhost:5173', '.review .runit'); assert.equal(await n('.review .runs'), 0, 'not twice'); assert.equal(await n('.review .runit [aria-label="Stop localhost:5173"]'), 1); await click('.review .runit-b')
  await until(p, `window.browsed.findLast((x) => x.do === 'open')?.url === 'http://localhost:5173/'`, 'the page in the browser tab'); assert.equal(await p.run('window.opened'), undefined)
  await open('runs')
  await sees('Running: localhost:5173 npm run dev'); assert.equal(await n('.nav.task .subs-c [aria-label="Running: localhost:5173"]'), 1)
  await click('.runs .b', 'Open'); await until(p, `window.browsed.findLast((x) => x.do === 'open')?.url === 'http://localhost:5173/'`, 'the page in the browser tab'); assert.equal(await p.run('window.opened'), undefined)
  await click('.runs .b', 'Stop'); await sees('localhost:5173 isn’t running'); await until(p, `!document.querySelector('.nav.task .subs-c')`, 'no sign')
  await click('.runs .b', 'Start localhost:5173 again'); await sees('Starting localhost:5173'); await sees('Running: localhost:5173')
  console.log('ok  open, stop, start again')

  await open('runs&dead&fails')
  await click('.runs .b', 'Start'); await sees('Starting'); await sees('isn’t running Error: Cannot find module'); assert.equal(await n('.nav.task .subs-c'), 0)
  await click('.runs .b', 'Take this off'); await until(p, `!document.querySelector('.runs')`, 'no line')
  await open('runs&named'); await sees('localhost:5173 isn’t running'); assert.ok(!(await text('.runs')).includes('Start again'), 'nobody knows how it was started')
  await open('runs&other'); await sees('Another program is at localhost:5173 now'); assert.equal(await n('.runs .b[aria-label^=Open]'), 1)
  await open('runs&window'); await sees('Running: Snake'); assert.equal(await n('.runs .b[aria-label^=Open]'), 0)
  console.log('ok  not running')

  await open('runs&several'); await sees('Running: localhost:5173, localhost:8080, localhost:5432 1 more isn’t running'); assert.equal(await n('.run-l'), 0)
  await click('.runs .line'); await until(p, `document.querySelectorAll('.run-l').length === 4`, 'all of them'); assert.equal(await n('.runs .b[aria-label="Open localhost:5432"]'), 0, 'a database is nothing for a browser')
  await click('.side-b .nav', 'Settings'); await click('.side-l .nav', 'Storage and memory'); await sees('localhost:8080', '.res'); await until(p, `document.querySelector('.helds li.held') && !document.querySelector('.res .wait-s')`, 'all of the page'); await click('.res-g .b', 'Stop localhost:8080'); await until(p, `!document.querySelector('.res-g .b[aria-label="Stop localhost:8080"]')`, 'it is gone')
  assert.deepEqual(p.errors, []); console.log('ok  several, and Storage and memory')
})
