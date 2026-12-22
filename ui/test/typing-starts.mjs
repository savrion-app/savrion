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

  // New task: one for the choices on screen from the first letter, again when one of them changes, and never for a chat without a folder.
  const box = `document.querySelector('.start .box textarea')`, setting = () => p.run(() => document.querySelector('[data-shot="pick"]').ariaLabel.split('. Setting: ')[1])
  const begin = async () => {
    await p.open('?many&still'); await until(p, `document.querySelector('[aria-label^="New task in "]')`, 'the sidebar')
    await p.run(() => { window.fresh = []; window.heard = (r) => { if (r.cmd === 'agent.warm' || r.cmd === 'task.start') window.fresh.push({ cmd: r.cmd, ...r.args }) } })
    await p.run(() => document.querySelector('[aria-label^="New task in "]').click()); await until(p, box, 'New task'); await wait(500)
  }
  const fresh = () => p.run(() => window.fresh), type = async (t) => { await p.run(() => document.querySelector('.start .box textarea').focus()); await p.type(t); await wait(150) }
  await begin()
  assert.deepEqual(await fresh(), [], 'opening it starts nothing')
  await type(' '); assert.deepEqual(await fresh(), [], 'a space is nothing yet')
  await type('F'); assert.equal((await fresh()).length, 1, 'the first letter')
  await type('ix the total')
  const [one, ...more] = await fresh()
  assert.deepEqual(more, [], 'once'); assert.equal(one.works, 'folder'); assert.ok(one.project && one.agent && one.setting)
  // Another permission: the one that began with the old one has to go, so the engine hears it at once.
  const was = await setting()
  await p.run(() => document.querySelector('[data-shot="pick"]').click()); await until(p, `document.querySelector('.menu.models button.mode-r')`, 'the menu')
  await p.run(() => document.querySelector('.menu.models button.mode-r').click()); await until(p, `document.querySelector('.menu.modes button.mode')`, 'the permissions')
  await p.run((was) => [...document.querySelectorAll('.menu.modes button.mode')].find((e) => !e.innerText.startsWith(was) && e.checkVisibility()).click(), was); await wait(300)
  const two = (await fresh()).at(-1)
  assert.notEqual(await setting(), was); assert.notEqual(two.setting, one.setting); assert.deepEqual({ ...two, setting: 0 }, { ...one, setting: 0 })
  // What is sent is exactly what the last one was started for.
  await p.run(() => document.querySelector('.start .box textarea').focus()); await p.key('Enter'); await until(p, `window.fresh.some((r) => r.cmd === 'task.start')`, 'it goes')
  const all = await fresh(), sent = all.find((r) => r.cmd === 'task.start')
  for (const k of ['project', 'agent', 'account', 'model', 'effort', 'setting']) assert.equal(sent[k] ?? '', two[k] ?? '', k)
  assert.equal(sent.works ?? 'folder', two.works) // Without it the engine takes the folder too.
  assert.equal(all.filter((r) => r.cmd === 'agent.warm').length, 2)
  console.log('ok   New task starts one agent from the first letter, for exactly what is sent')

  await begin()
  await p.run(() => { const d = new DataTransfer(); d.items.add(new File(['a,b'], 'list.csv', { type: 'text/csv' })); document.querySelector('.start .box textarea').dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true })) })
  await until(p, `window.fresh.length`, 'a file asks for it too'); await wait(200); assert.equal((await fresh()).length, 1); assert.deepEqual(p.errors, [])
  console.log('ok   so does a file without a word')
})
