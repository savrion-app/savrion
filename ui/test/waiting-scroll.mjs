// A message waits at the end of a chat and you scroll up to read. Then only that one row leaves the page, and the window has to go on. `node test/waiting-scroll.mjs`
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const T = 'Upgrade to Vite 8', WORDS = 'One more thing for later'
await withEdge(async (p) => {
  // A computer can have animations turned off, as on a Windows server, and then this shows nothing.
  await p.size(1366, 420); await p.media({ 'prefers-reduced-motion': 'no-preference' }); await p.open('?full&still')
  await until(p, `document.querySelector('.nav.task') && document.documentElement.dataset.parts !== undefined`, 'the chats')
  await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), T); await until(p, `document.querySelector('.row[data-i]') && document.querySelector('.box textarea')`, 'the chat')
  await p.run(() => document.querySelector('.box textarea').focus()); await p.type(WORDS); await wait(40); await p.key('Enter')
  const waits = () => p.run(() => [...document.querySelectorAll('.waits')].map((x) => x.innerText.replace(/\s+/g, ' ').trim()))
  await until(p, `[...document.querySelectorAll('.waits')].some((x) => x.innerText.includes('${WORDS}'))`, 'it waits'); await wait(600)
  // `still`: nothing in the demo goes on, so the agent never reads them. Two waited there already.
  const before = await waits(); assert.equal(before.length, 3, 'three wait: ' + before)
  // A small step at a time, as with a wheel, until the waiting rows are far enough away to leave the page.
  const up = async () => { for (let i = 0; i < 400 && (await waits()).length; i++) { await p.run(() => { document.querySelector('[data-chat]').scrollTop -= 25 }); await wait(16) } }
  const late = Symbol('late'), r = await Promise.race([up(), wait(20_000).then(() => late)])
  assert.notEqual(r, late, 'the page stopped answering when the waiting message left the view')
  assert.deepEqual(await waits(), [], 'the waiting rows left the page')
  await wait(300); await p.run(() => { const b = document.querySelector('[data-chat]'); b.scrollTop = b.scrollHeight }); await wait(1500)
  assert.deepEqual(await waits(), before, 'at the end they stand there again, each once'); assert.deepEqual(p.errors, [])
})
console.log('ok  scrolling away from a message that waits')
