// A message waits at the end of the chat and you scroll up to read. Then only that one row leaves the page, and the window has to go on. `node test/waiting-scroll.mjs`
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const T = 'Upgrade to Vite 8', WORDS = 'One more thing for later'
await withEdge(async (p) => {
  await p.size(1366, 420); await p.open('?full'); await until(p, `document.querySelector('.nav.task') && document.documentElement.dataset.parts !== undefined`, 'the chats')
  await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), T); await until(p, `document.querySelector('.row[data-i]') && document.querySelector('.box textarea')`, 'the chat')
  assert.ok(await p.run(() => !matchMedia('(prefers-reduced-motion: reduce)').matches && document.documentElement.dataset.motion !== 'off' && !document.hidden), 'with motion, or this shows nothing')
  await p.run(() => document.querySelector('.box textarea').focus()); await p.type(WORDS); await wait(40); await p.key('Enter')
  await until(p, `document.querySelector('.waits')`, 'it waits'); await wait(600)
  // A small step at a time, as with a wheel, until the waiting row is far enough away to leave the page.
  const up = async () => { for (let i = 0; i < 400 && await p.run(() => !!document.querySelector('.waits')); i++) { await p.run(() => { document.querySelector('[data-chat]').scrollTop -= 25 }); await wait(16) } }
  const late = Symbol('late'), r = await Promise.race([up(), wait(20_000).then(() => late)])
  assert.notEqual(r, late, 'the page stopped answering when the waiting message left the view')
  assert.equal(await p.run(() => !!document.querySelector('.waits')), false, 'the waiting row left the page, or this shows nothing')
  await p.run(() => { const b = document.querySelector('[data-chat]'); b.scrollTop = b.scrollHeight }); await until(p, `[...document.querySelectorAll('.waits')].length === 1`, 'and it is there again at the end, once')
  assert.deepEqual(p.errors, [])
})
console.log('ok  scrolling away from a message that waits')
