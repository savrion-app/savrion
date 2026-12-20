// A scheduled draft keeps the helper choice through a restart, unless support changed.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  const fixture = () => {
    const copy = window.structuredClone
    window.structuredClone = (value, options) => {
      const result = copy(value, options)
      if (result?.t === 'snapshot') {
        const recording = result.snapshot.agents.find(a => a.kind === 'fake')
        recording.models = [
          { id: 'fake', name: 'Recording', default: true, efforts: [] },
          { id: 'fake-effort', name: 'Other recording', default: false, efforts: [] },
        ]
        recording.subagent_models = location.search.includes('revoked') ? ['fake'] : ['fake', 'fake-effort']
        if (location.search.includes('updated')) recording.version = '2'
      }
      return result
    }
  }
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: '(' + fixture + ')()' })
  const menu = async () => {
    await p.run(() => document.querySelector('.box [aria-label^="Model:"]').click())
    await until(p, () => document.querySelector('[data-subagent-model="fake"]'), 'recording options')
  }
  const close = async () => {
    await p.key('Escape')
    await until(p, () => !document.querySelector('.menu.models'), 'closed')
  }
  const focus = () => p.run(() => document.querySelector('.start textarea').focus())
  const results = []
  for (const change of ['same', 'revoked', 'updated', 'cleared']) {
    await p.open('?empty&still&fake')
    await until(p, () => document.querySelector('.start textarea'), 'new task')
    await menu()
    await p.run(() => document.querySelector('[data-subagent-model="fake-effort"]').click())
    await until(p, () => document.querySelector('[data-subagent-model="fake-effort"][aria-checked=true]'), 'helper chosen')
    await close()
    await focus()
    await p.type('/later')
    await until(p, () => document.querySelector('.pmt-i.on'), 'send later')
    await p.key('Enter')
    await until(p, () => document.querySelector('.pmt-hold'), 'choose time')
    await p.key('Enter')
    await until(p, () => document.querySelector('.pmt-wait'), 'time set')
    await p.type('Review the code')
    await until(p, () => JSON.parse(localStorage['draft:scheduled-new']).draft.text === 'Review the code', 'saved')
    if (change === 'cleared') {
      await menu()
      await p.run(() => document.querySelector('[data-subagent-model=""]').click())
      await until(p, () => document.querySelector('[data-subagent-model=""][aria-checked=true]'), 'reset to agent default')
      await close()
    }
    await p.open('?empty&still&fake&keep&' + change, true)
    await until(p, () => document.querySelector('.start textarea')?.value === 'Review the code' && document.querySelector('.pmt-wait'), 'restored draft')
    await p.run(() => {
      window.starts = []
      window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.starts.push(r) }
    })
    await menu()
    const selected = await p.run(() => document.querySelector('[data-subagent-model][aria-checked=true]').dataset.subagentModel)
    await close()
    await focus()
    await p.key('Enter')
    await until(p, () => document.querySelector('[data-approve-schedule]'), 'confirmation')
    const reviewed = await p.run(() => document.querySelector('.schedule-review').innerText.includes('Subagents · Other recording'))
    await p.run(() => document.querySelector('[data-approve-schedule]').click())
    await until(p, () => window.starts.length, 'scheduled task')
    const calls = await p.run(() => window.starts)
    assert.deepEqual(calls.map(r => [r.cmd, r.args.account, r.args.model, r.args.text]), [['task.schedule', '', 'fake', 'Review the code']])
    results.push([change, selected, reviewed, calls[0].args.subagent_model ?? null])
  }
  assert.deepEqual(p.errors, [])
  assert.deepEqual(results, [
    ['same', 'fake-effort', true, 'fake-effort'],
    ['revoked', '', false, null],
    ['updated', '', false, null],
    ['cleared', '', false, null],
  ])
})
