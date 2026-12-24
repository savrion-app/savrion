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
  assert.deepEqual(await left(), [], 'every movement is taken off when it is done'); assert.deepEqual(p.errors, [])
})
console.log('ok  what moved is let go of')
