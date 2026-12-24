// A press by hand from before Stop was on the screen isn't meant for it, however late a slow computer comes to it. A press on a Stop that is seen works at once.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const stop = `document.querySelector('.chat .box .send[aria-label=Stop]')`, stops = () => p.run(() => window.said.filter((c) => c === 'task.stop').length)
  /// `at`: when the hand pressed, in seconds. The page can hear of it much later.
  const press = async ([x, y], at = Date.now() / 1000, up = at) => { for (const type of ['mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1, timestamp: type === 'mousePressed' ? at : up }) }
  /// Until Stop has been on the screen for a moment, counted by the page itself.
  const seen = () => p.run(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(ok, 200)))))
  /// Sends a message by hand to a task that is done. The engine answers only after `ms`, so Stop comes that late. The turn itself is slow, so Stop stays.
  const send = async (ms) => {
    await p.size(1100, 760); await p.open('?full&speed=0.1'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen')
    await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Fix double')).click())
    await until(p, `document.querySelector('.review .bar .b, .chat .box textarea')`, 'the task'); await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText.startsWith('Chat'))?.click())
    await until(p, `document.querySelector('.chat .box textarea')`, 'the box'); await p.settled(); await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.type('Also log the order'); await wait(300)
    await p.run((ms) => {
      const enqueue = window.queueMicrotask.bind(window), held = []; let hold = false; window.said = []; window.clicks = []
      addEventListener('click', (e) => window.clicks.push({ on: e.target.closest('.send')?.ariaLabel, ago: Math.round(performance.now() - e.timeStamp) }), true)
      window.queueMicrotask = (fn) => { if (hold && String(fn).includes('structuredClone')) held.push(fn); else enqueue(fn) }
      window.heard = (r) => { window.said.push(r.cmd); if (r.cmd === 'task.send') { hold = true; setTimeout(() => { hold = false; for (const f of held.splice(0)) enqueue(f) }, ms) } }
    }, ms)
    const at = await p.run(() => { const r = document.querySelector('.chat .box .send[aria-label=Send]').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2] })
    const t = Date.now() / 1000; await press(at, t); await until(p, `!!${stop}`, 'Stop'); return { at, t }
  }

  // The second press, 0.7 s after Send, is a press of its own. Stop came only after it, and the page hears of the press later still.
  const { at, t } = await send(1500); await press(at, t + 0.7); await until(p, () => window.clicks.length > 1, 'the second press'); await wait(300)
  const [, second] = await p.run(() => window.clicks); assert.equal(second.on, 'Stop'); assert.ok(second.ago > 700, `the page heard of it later: ${second.ago} ms`)
  assert.equal(await stops(), 0, 'pressed before Stop was there: the agent works on'); assert.ok(await p.run(`!!${stop}`), 'Stop is still there')
  // The button went down before Stop was there, and is let go when it has been there for long.
  await seen(); await press(at, t + 0.8, Date.now() / 1000); await until(p, () => window.clicks.length > 2, 'the third press'); await wait(300); assert.equal(await stops(), 0, 'begun before Stop was there: the agent works on')
  await seen(); await press(at); await until(p, () => window.said.includes('task.stop'), 'the next press stops'); assert.equal(await stops(), 1)

  // Keys stay as they are: Enter on the button stops, also when Stop has only just come.
  await send(1000); await p.run(`${stop}.click()`); await until(p, () => window.said.includes('task.stop'), 'the button from the keyboard stops at once')
  await send(1000); await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.key('Escape'); await until(p, () => window.said.includes('task.stop'), 'Escape stops at once')
  console.log('a press from before Stop was seen doesn’t stop, the next one and the keys do')
})
