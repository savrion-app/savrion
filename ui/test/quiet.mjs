// An answer that stays away without an error: after 3 minutes the line above the box says so. A command that runs has its
// own time and its own mark, so there it isn't said. Only the browser demo answers here.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const line = () => p.run(() => document.querySelector('.busy')?.innerText ?? '')
  await p.size(1440, 900)
  await p.open('?full&still&mute', true)
  await until(p, `document.querySelector('.start .box textarea')`, 'the box')
  await p.run(() => document.querySelector('.box textarea').focus()); await p.type('Say hello'); await p.key('Enter')
  await until(p, `/is thinking/.test(document.querySelector('.busy')?.innerText ?? '')`, 'it works')
  await wait(1500); assert.doesNotMatch(await line(), /said nothing/)
  await p.run(() => { const now = Date.now; window.later = 4 * 60_000; Date.now = () => now() + window.later })
  await until(p, `/has said nothing for \\d+ minutes[\\s\\S]*You can wait, or stop it/.test(document.querySelector('.busy')?.innerText ?? '')`, 'the line says it')
  console.log('ok   after 3 quiet minutes the line says it')
  await p.run(() => { window.later = 0 }); await wait(100)
  assert.deepEqual(p.errors, [])
})
