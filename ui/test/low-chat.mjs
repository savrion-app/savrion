// A window can be so low that hardly any chat is left. Away from the end of a chat, "Latest" takes a strip below it. When that strip made
// the chat too low for "Latest", it went, there was room again, and it came back, without end: the screen broke (start number 26647
// of motion.mjs). Every height in between is tried here.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  await p.size(1440, 900); await p.open('?many&still&speed=50')
  await until(p, `[...document.querySelectorAll('.side .nav.task')].some((b) => b.title === 'Ten thousand messages')`, 'the tasks')
  await p.run(`[...document.querySelectorAll('.side .nav.task')].find((b) => b.title === 'Ten thousand messages').click()`)
  await until(p, `document.querySelector('[data-chat]')?.scrollTop > 4000`, 'the end of the chat')
  // With the wheel: without a hand on it the chat stays at its end.
  for (let i = 0; i < 40 && !(await p.run(`!!document.querySelector('.latest')`)); i++) { await p.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 800, y: 400, deltaX: 0, deltaY: -600 }); await wait(120) }
  await until(p, `document.querySelector('.latest')`, 'Latest')
  const rest = await p.run(`innerHeight - document.querySelector('.chat-mid').clientHeight`), seen = new Set()
  for (let h = 230; h >= 90; h -= 7) {
    await p.size(1440, rest + h); await wait(90)
    const s = await p.run(`({ broke: document.body.innerText.includes('This screen broke'), latest: !!document.querySelector('.latest'), left: document.querySelector('[data-chat]')?.clientHeight })`)
    assert.deepEqual(p.errors, [], `with ${h} px for the chat`); assert.equal(s.broke, false)
    assert.ok(!s.latest || s.left > 130, `Latest leaves ${s.left} px of chat`); seen.add(s.latest)
  }
  assert.equal(seen.size, 2, 'both with and without Latest')
  console.log('ok a low window: Latest comes and goes once')
})
