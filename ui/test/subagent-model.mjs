// Only a recording can request a default for new subagents. A model list by itself is insufficient.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  const click = selector => p.run(s => document.querySelector(s).click(), selector)
  const menu = async () => {
    await click('.box [aria-label^="Model:"]')
    await until(p, () => document.querySelector('.menu.models'), 'model menu')
  }
  const close = async () => { await p.key('Escape'); await until(p, () => !document.querySelector('.menu.models'), 'closed') }
  const setup = async (overview = false) => {
    await p.open('?empty&still&fake')
    await until(p, () => document.querySelector('.start textarea'), 'new task')
    await p.run(() => {
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const result = copy(value, options)
        if (result.t === 'snapshot') {
          const fake = result.snapshot.agents.find(a => a.kind === 'fake')
          fake.models = [
            { id: 'fake', name: 'Recording', default: true, efforts: [] },
            { id: 'fake-effort', name: 'Recording with effort', default: false, efforts: ['medium', 'high'] },
            { id: 'other', name: 'Only for main', default: false, efforts: [] },
          ]
          fake.subagent_models = ['fake', 'fake-effort']
          if (window.capability) {
            // Wait for this snapshot to render before testing an absence.
            fake.models[2].name = 'Only for main ' + window.capability
            if (window.capability === 'one') fake.subagent_models = ['fake']
            if (window.capability === 'empty') fake.subagent_models = []
            if (window.capability === 'missing') delete fake.subagent_models
          }
          if (window.dropChoice) fake.models.splice(1, 1)
          if (window.extra) fake.accounts = [{ id: 'other-slot', name: 'Other', signed_in: true, models: fake.models, limits: [], projects: [] }]
        }
        return result
      }
      window.calls = []
      window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.calls.push(r) }
      window.restart()
    })
    await until(p, () => document.querySelector('[aria-label^="Model:"]')?.innerText.includes('Recording'), 'recording selected')
    if (overview) {
      await p.run(() => [...document.querySelectorAll('button.nav')].find(b => b.innerText.startsWith('Overview')).click())
      await until(p, () => document.querySelector('.ov-one .box textarea'), 'first-day Overview')
    }
    await menu()
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('[data-subagent-model]')].map(b => b.dataset.subagentModel)), ['', 'fake', 'fake-effort'])
    assert.equal(await p.run(() => document.querySelector('[data-subagent-model][aria-checked=true]').innerText), 'Agent decides')
    await click('[data-subagent-model="fake-effort"]')
    await until(p, () => document.querySelector('[data-subagent-model="fake-effort"][aria-checked=true]'), 'helper default')
    assert.equal(await p.run(() => document.querySelector('.model[aria-selected=true] b').innerText), 'Recording')
  }
  const send = async () => {
    await p.run(() => document.querySelector('.start textarea').focus())
    await p.type('Review the code')
    await p.key('Enter')
    await until(p, () => window.calls.length === 1, 'one new task')
    return p.run(() => window.calls[0].args)
  }
  await setup()
  await close()
  const request = await send()
  assert.equal(request.model, 'fake')
  assert.equal(request.account, '')
  assert.equal(request.subagent_model, 'fake-effort')
  await until(p, () => !document.querySelector('.start') && document.querySelectorAll('[aria-label^="Model:"]').length === 1 && document.querySelector('.chat .r-me .bubble')?.innerText.includes('Review the code') && document.querySelector('.chat textarea'), 'existing task')
  await menu()
  assert.equal(await p.run(() => !!document.querySelector('[data-subagent-model]')), false)
  await close()
  await setup()
  await p.run(() => [...document.querySelectorAll('.model b')].find(e => e.innerText.includes('Opus')).click())
  await until(p, () => !document.querySelector('[data-subagent-model]'), 'no fallback on real providers')
  await close()
  const claude = await send()
  assert.equal(claude.agent, 'claude')
  assert.equal(claude.subagent_model ?? null, null)
  await setup()
  await p.run(() => { window.dropChoice = true; window.restart() })
  await until(p, () => !document.querySelector('[data-subagent-model="fake-effort"]'), 'removed model')
  await close()
  assert.equal((await send()).subagent_model ?? null, null)
  await setup()
  await p.run(() => { window.extra = true; window.restart() })
  await until(p, () => document.querySelector('[data-account="other-slot"]'), 'other account')
  await click('[data-account="other-slot"]')
  await until(p, () => !document.querySelector('[data-subagent-model]'), 'no fallback in a different account')
  await close()
  const extra = await send()
  assert.equal(extra.account, 'other-slot')
  assert.equal(extra.subagent_model ?? null, null)
  await setup()
  await close()
  await p.run(() => document.querySelector('.start textarea').focus())
  await p.type('/later')
  await until(p, () => document.querySelector('.pmt-i.on'), 'send later')
  await p.key('Enter')
  await until(p, () => document.querySelector('.pmt-hold'), 'choose time')
  await p.key('Enter')
  await until(p, () => document.querySelector('.pmt-wait'), 'time')
  await p.type('Review this later')
  await p.key('Enter')
  await until(p, () => document.querySelector('[data-approve-schedule]'), 'confirmation')
  assert.match(await p.run(() => document.querySelector('.schedule-review').innerText), /Subagents · Recording with effort/)
  await click('[data-approve-schedule]')
  await until(p, () => window.calls.length === 1, 'scheduled task')
  assert.deepEqual(await p.run(() => window.calls.map(r => [r.cmd, r.args.account, r.args.model, r.args.subagent_model])), [['task.schedule', '', 'fake', 'fake-effort']])
  const observed = []
  for (const overview of [false, true]) {
    await setup(overview)
    for (const capability of ['one', 'empty', 'missing']) {
      await p.run(key => { window.capability = key; window.restart() }, capability)
      await until(p, () => [...document.querySelectorAll('.model[role=option] b')].some(b => b.innerText === 'Only for main ' + window.capability), 'updated main catalog')
      assert.equal(await p.run(() => [...document.querySelectorAll('.model[role=option] b')].some(b => b.innerText === 'Recording with effort')), true, 'main model stays selectable')
      observed.push(await p.run(() => [...document.querySelectorAll('[data-subagent-model]')].map(b => [b.dataset.subagentModel, b.getAttribute('aria-checked')])))
    }
    await close()
    await p.run(() => document.querySelector('.box textarea').focus())
    await p.type('Review after revocation')
    await p.key('Enter')
    await until(p, () => window.calls.length === 1, 'one new task after revocation')
    observed.push(await p.run(() => window.calls[0].args.subagent_model ?? null))
  }
  const expected = [[['', 'true'], ['fake', 'false']], [], [], null]
  assert.deepEqual(observed, [...expected, ...expected], 'only explicitly advertised helper models are selectable in Start and Overview')
  assert.deepEqual(p.errors, [])
  console.log('ok   subagent model is independent and scoped to the supported account and catalog')
})
