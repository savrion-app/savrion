// What moved is let go of when it is done: on Linux a movement that stays on its element keeps memory for every chat you open. `node test/motion-off.mjs`
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  await p.size(1366, 800); await p.media({ 'prefers-reduced-motion': 'no-preference' }); await p.open('?full&still')
  await until(p, `document.querySelectorAll('.nav.task').length > 3 && document.documentElement.dataset.parts !== undefined`, 'the chats'); await wait(1000)
  await p.run(() => { window.moved = []; const was = Element.prototype.animate; Element.prototype.animate = function (f, o) { const a = was.call(this, f, o); moved.push({ a, el: this, stays: o?.fill === 'forwards' }); return a } })
  // Slower than a quarter of a second, or the chats just stand there.
  for (let i = 0; i < 4; i++) { await p.run((i) => document.querySelectorAll('.nav.task')[i].click(), i); await wait(700) }
  // Its end is told with the next picture, and a window without a screen draws few of them.
  const left = () => p.run(() => moved.filter((m) => m.a.playState !== 'idle' && !(m.stays && m.el.isConnected)).map((m) => `${m.el.className}: ${m.a.playState}`))
  assert.ok(await p.run(() => moved.length) > 3, 'chats move when they open')
  for (let i = 0; i < 50 && (await left()).length; i++) await wait(100)
  assert.deepEqual(await left(), [], 'every movement is taken off when it is done')
  // What closes stays as it ended until it has left the page, and is let go of then.
  const esc = () => p.run(() => (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })))
  await p.run(() => { moved = []; const b = document.querySelectorAll('.nav.task')[0], r = b.getBoundingClientRect(); b.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 40, clientY: r.y + 8 })) })
  await until(p, `document.querySelector('.menu')`, 'a menu'); await wait(400); await esc(); await until(p, `moved.some((m) => m.stays)`, 'it closes with motion'); await until(p, `!document.querySelector('.menu')`, 'it is gone')
  for (let i = 0; i < 50 && (await left()).length; i++) await wait(100)
  assert.deepEqual(await left(), [], 'what closed is let go of')
  // One that ends and starts again at once, as the menus do to measure themselves, goes on: what moves with a chat (motion.ts) and the rows of the overview (ui.ts).
  const again = (name, act, which) => p.run(`(async () => { moved = []; (${act})(); let l; while (!(l = moved.filter(${which}).map((m) => m.a)).length) await new Promise((f) => requestAnimationFrame(f)); window.again = l; for (const a of l) { a.playbackRate = 0.02; a.finish(); a.play() } })()`)
    .then(async () => { await wait(400); assert.deepEqual([...new Set(await p.run(() => window.again.map((a) => a.playState)))], ['running'], name + ' starts again and goes on') })
  await again('a chat', `() => document.querySelectorAll('.nav.task')[0].click()`, `() => true`)
  await p.run(() => [...document.querySelectorAll('.side .nav')].find((e) => e.innerText.startsWith('Overview')).click()); await until(p, `document.querySelectorAll('.ov-need .ov-line').length > 2`, 'the overview'); await wait(700)
  await again('a row', `() => document.querySelectorAll('.ov-need .ov-line')[1].click()`, `(m) => m.a.id === 'glide'`)
  // Words that an agent writes, and your own message above them: every new line moves the chat a little.
  await p.run(() => [...document.querySelectorAll('.ov .ov-n')].find((b) => b.innerText.startsWith('Where do we round')).click()); await until(p, `document.querySelector('.dock .box textarea')`, 'the chat'); await wait(700)
  await p.run(() => { moved = []; return savrionDemo.stream('Where do we round', 'Every price is rounded once, to whole cents, right before it is saved.\n\n'.repeat(30), 24, 16) })
  assert.ok(await p.run(() => moved.filter((m) => m.a.effect.composite === 'add').length) > 5, 'the words flow')
  // A whole block at once moves the chat further than a line.
  await p.run(() => savrionDemo.stream('Where do we round', 'One moment.\n\n'.padEnd(200, 'A little more. ') + '\n\n' + '- Every price is rounded once\n'.repeat(12), 200, 400))
  assert.ok(await p.run(() => moved.some((m) => m.a.effect.composite === 'add' && Math.abs(parseFloat(m.a.effect.getKeyframes()[0].transform.slice(11))) > 40)), 'a block glides')
  await p.run(() => document.querySelector('.box textarea').focus()); await p.type('And in the bill?'); await p.key('Enter'); await until(p, `moved.some((m) => m.el.matches('.bubble'))`, 'your message settles')
  for (let i = 0; i < 50 && (await left()).length; i++) await wait(100)
  assert.deepEqual(await left(), [], 'what flowed is let go of')
  assert.deepEqual(p.errors, [])
})
console.log('ok  what moved is let go of')
