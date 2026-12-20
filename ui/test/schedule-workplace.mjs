// Use SAVRION_DEMO for the private demo. Compare what is selected, stored, reviewed and sent.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  // The demo engine defaults to a copy under ?copies. Report that default in the
  // snapshot too, so no explicit per-task pick is needed to reproduce this case.
  const projectDefault = () => {
    const clone = window.structuredClone
    window.structuredClone = (value, options) => {
      const answer = clone(value, options)
      if (answer?.t === 'snapshot') {
        const project = answer.snapshot.projects.find(x => x.name === 'tidepool')
        if (project) project.works = 'copy'
      }
      return answer
    }
  }
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: '(' + projectDefault + ')()' })
  const click = async s => {
    await until(p, () => document.querySelector('.start textarea'), 'new task')
    await p.run(s => document.querySelector(s).click(), s)
  }
  const selected = {
    alone: '[aria-label="Folder: No folder"]',
    copy: '[aria-label="Works in its own copy"]',
    folder: '[aria-label="Works in the folder itself"]',
  }
  const wording = { alone: 'Without a project', copy: 'In a separate copy', folder: 'In the project folder' }
  const results = []
  for (const mode of ['alone', 'folder', 'copy']) for (const clear of [false, true]) {
    await p.open('?full&still&copies')
    await until(p, () => document.querySelector('.side > .nav'), 'loaded')
    await p.run(() => document.querySelector('.side > .nav').click())
    await until(p, () => document.querySelector('.start textarea'), 'start')
    if (!await p.run(() => !!document.querySelector('[aria-label="Folder: tidepool"]'))) {
      await click('[aria-label^="Folder:"]')
      await until(p, () => document.querySelector('.menu.projects .mi'), 'projects')
      await p.run(() => [...document.querySelectorAll('.menu.projects .mi')].find(x => x.innerText.startsWith('tidepool')).click())
    }
    await until(p, () => document.querySelector('[aria-label="Works in its own copy"]'), 'copy is the project default')
    if (mode === 'alone') {
      await click('[aria-label^="Folder:"]')
      await until(p, () => document.querySelector('.menu.projects .mi'), 'projects')
      await p.run(() => [...document.querySelectorAll('.menu.projects .mi')].find(x => x.innerText.startsWith('No folder')).click())
    } else if (mode === 'folder') {
      await click('.start .where .pick')
      await until(p, () => document.querySelector('.menu.works .mi[aria-checked="false"]'), 'alternative')
      await click('.menu.works .mi[aria-checked="false"]')
    }
    await until(p, 'document.querySelector(' + JSON.stringify(selected[mode]) + ')', 'selected ' + mode)
    await p.run(() => {
      window.sent = []
      window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.sent.push(r) }
      document.querySelector('.start textarea').focus()
    })
    await p.type('/later')
    await until(p, () => document.querySelector('.pmt-i.on'), 'send later')
    await p.key('Enter')
    await until(p, () => document.querySelector('.pmt-hold'), 'choose a time')
    await p.key('Enter')
    await until(p, () => document.querySelector('.pmt-wait'), 'scheduled')
    await p.type('Preserve the location')
    await until(p, () => JSON.parse(localStorage.getItem('draft:scheduled-new'))?.draft.text === 'Preserve the location', 'saved')
    if (clear) {
      await click('.pmt-wait button')
      await until(p, () => !document.querySelector('.pmt-wait'), 'delay removed')
    }
    const owner = await p.run(() => JSON.parse(localStorage['draft:new:destination']))
    assert.equal(owner.works, mode)
    assert.equal(!!owner.project, mode !== 'alone')
    await p.run(() => document.querySelector('.start textarea').focus())
    await p.key('Enter')
    await until(p, () => document.querySelector('[data-approve-schedule]'), 'confirmation')
    const review = await p.run(() => document.querySelector('.schedule-review').innerText)
    await p.run(() => document.querySelector('[data-approve-schedule]').click())
    await until(p, () => window.sent.length, 'dispatch')
    const calls = await p.run(() => window.sent)
    assert.equal(calls.length, 1)
    const [{cmd, args}] = calls
    assert.equal(args.project, owner.project)
    assert.equal(args.account, owner.account)
    assert.equal(cmd, clear ? 'task.start' : 'task.schedule')
    results.push([mode, clear, review.includes(wording[mode]), args.works])
    assert.deepEqual(p.errors, [])
  }
  assert.deepEqual(results, ['alone', 'folder', 'copy'].flatMap(mode => [false, true].map(clear => [mode, clear, true, mode])))
})
