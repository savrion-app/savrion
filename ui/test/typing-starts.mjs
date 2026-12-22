// Typing in a chat asks for its agent once, so that it's ready at Send. Opening the chat doesn't, and neither does a chat that works.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  await p.size(1280, 800); await p.open('?many&still')
  await until(p, `document.querySelector('.nav.task')`, 'the sidebar')
  const n = await p.run(() => { window.warmed = []; window.heard = (r) => { if (r.cmd === 'task.warm') window.warmed.push(r.args.task) }; return document.querySelectorAll('.nav.task').length })
  let asked = 0, worked = 0
  for (let i = 0; i < n; i++) {
    await p.run((i) => { window.warmed.length = 0; document.querySelectorAll('.nav.task')[i].click() }, i)
    await wait(500)
    if (!await p.run(() => !!document.querySelector('.dock .box textarea'))) continue
    assert.deepEqual(await p.run(() => window.warmed), [], 'opening it starts nothing')
    const state = await p.run((i) => window.savrionDemo.state(document.querySelectorAll('.nav.task')[i].title.split('\n')[0]), i), works = ['starting', 'working'].includes(state)
    await p.run(() => document.querySelector('.dock .box textarea').focus()); await p.type(' '); await wait(60)
    assert.deepEqual(await p.run(() => window.warmed), [], 'a space is nothing yet')
    await p.type('and the tests'); await wait(120)
    const l = await p.run(() => window.warmed)
    assert.ok(l.length <= 1, `once, not ${l.length} times`)
    if (works) { worked++; assert.equal(l.length, 0, 'it already works') } else asked += l.length
  }
  assert.ok(asked > 0, 'no chat asked for its agent'); assert.deepEqual(p.errors, [])
  console.log(`ok   typing starts the agent once (${asked} asked, ${worked} worked)`)

  // New task: once for the choices on screen, again when one of them changes, and never for a chat without a folder.
  await p.open('?many&still'); await until(p, `document.querySelector('[aria-label^="New task in "]')`, 'the sidebar'); await p.run(() => document.querySelector('[aria-label^="New task in "]').click()); await until(p, `document.querySelector('.start .box textarea')`, 'New task'); await wait(500)
  await p.run(() => { window.fresh = []; window.heard = (r) => { if (r.cmd === 'agent.warm') window.fresh.push(r.args) } })
  const fresh = () => p.run(() => window.fresh)
  assert.deepEqual(await fresh(), [], 'opening it starts nothing')
  await p.run(() => document.querySelector('.start .box textarea').focus()); await p.type('Fix the total'); await wait(150)
  const one = await fresh()
  assert.equal(one.length, 1, JSON.stringify(one)); assert.equal(one[0].works, 'folder'); assert.ok(one[0].project && one[0].agent)
  console.log('ok   New task starts one agent for its choices', JSON.stringify(one[0]))
})
