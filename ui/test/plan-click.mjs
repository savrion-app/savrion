// Claude asks to start with a few words instead of a plan, or with nothing. Nobody can say yes to a plan that isn't there.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  await p.size(1440, 900)
  const card = () => p.run(() => document.querySelector('.dock .card').innerText)
  const buttons = () => p.run(() => [...document.querySelectorAll('.dock .card .b')].map((b) => [b.innerText.split('\n')[0].trim(), b.classList.contains('pri')]))
  const open = async (q) => {
    await p.open('?full&still&' + q); await until(p, `document.querySelector('.nav.task')`, 'the sidebar')
    await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Pause a sub')).click())
    // A card only takes a press after 600 ms.
    await until(p, `document.querySelector('.dock .card .b')`, 'the question', 20_000); await wait(900)
    if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/plan-${q}.png`, await p.shot())
  }
  const press = async (words) => {
    await p.run((words) => [...document.querySelectorAll('.dock .card .b')].find((b) => b.innerText.startsWith(words)).click(), words)
    await until(p, `!document.querySelector('.dock .card')`, 'the answer')
    assert.match(await p.run(() => document.body.innerText), new RegExp('You chose[\\s\\S]*' + words))
  }
  const has = (all, words, main) => assert.equal(all.find(([b]) => b.startsWith(words))?.[1], main, `${words}: ${JSON.stringify(all)}`)

  await open('shortplan')
  assert.match(await card(), /This is short for a plan\. Start with it\?/); assert.doesNotMatch(await card(), /suggests this|gave no plan/)
  assert.match(await p.run(() => document.body.innerText), /The plan is ready\./)
  has(await buttons(), 'Start with this plan', false); has(await buttons(), 'Ask for the plan again', true)
  await press('Start with this plan')
  await open('shortplan'); await press('Ask for the plan again')

  await open('noplan')
  assert.match(await card(), /ready to start, but no plan came with its question/); assert.doesNotMatch(await card(), /suggests this/)
  assert.ok(!(await buttons()).some(([b]) => b.startsWith('Start')), 'nothing to start with')
  await press('Ask for the plan again')

  await open('bareplan')
  assert.match(await card(), /Start with this plan\?/); assert.ok(!(await buttons()).some(([b]) => b.startsWith('Ask for')), 'a whole plan is not asked for again')
  has(await buttons(), 'Start with this plan', true)
  assert.deepEqual(p.errors, [])
  console.log('ok a short plan and a missing plan say so, and only a plan can be started')
})
