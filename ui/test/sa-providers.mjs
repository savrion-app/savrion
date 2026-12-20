import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const there = (selector) => until(p, `document.querySelector(${JSON.stringify(selector)})`, selector)
  const click = async (selector) => {
    await there(selector)
    await p.run((s) => document.querySelector(s).click(), selector)
  }
  const open = async (mode) => {
    await p.size(1440, 900)
    await p.open('?full&still&subagents&' + mode)
    await click('.nav.task[title^="Dark mode"]')
    await click('.subs-l .line')
    await there('.sa-h [data-planet="week"]')
  }
  const badges = (selector) => p.run((s) => [...document.querySelectorAll(s + ' [data-provider]')].map(e => e.dataset.provider), selector)
  for (const past of [false, true]) {
    await p.size(1440, 900)
    await p.open('?full&still&subagents&mixedproviders&reroutehelpers' + (past ? '&pasthelper' : ''))
    await click('.nav.task[title^="Dark mode"]')
    await click('.subs-l .line')
    if (past) await click('.sa-all [aria-label="Finished"] .sa-g')
    const row = '[data-sa="week"]'
    await click(row)
    await there('.sa-o .sa-facts')
    if (!past) {
      assert.match(await p.run(s => document.querySelector(s).title, row), /GPT-6\.2 Sol/)
      await p.run(() => dispatchEvent(new Event('demo-reroute')))
      await until(p, `!document.querySelector('[data-sa="week"]').title.includes('GPT-6.2 Sol')`, 'old model removed')
    }
    await p.run(() => dispatchEvent(new Event('demo-catalog')))
    await until(p, `document.querySelector('[data-sa="week"]').title.includes('Updated model 1') && document.querySelector('.sa-o .sa-facts')?.textContent.includes('Updated model 1')`, 'catalog update in list and details')
    await click('.sa-o .acts .b')
    await there('.sv-h .sv-facts')
    await p.run(() => dispatchEvent(new Event('demo-catalog')))
    await until(p, `document.querySelector('.sv-h .sv-facts')?.textContent.includes('Updated model 2')`, 'catalog update in chat')
    assert.deepEqual(p.errors, [])
    console.log('ok  A later catalog updates the model of a ' + (past ? 'finished' : 'working') + ' subagent')
  }
  await open('oneprovider')
  assert.deepEqual(await badges('.sa-all'), [], 'one confirmed provider plus fake and unknown helpers')
  await open('mixedproviders')
  assert.deepEqual(await badges('[data-sa="week"]'), ['codex'])
  assert.deepEqual(await badges('[data-sa="print"]'), ['claude'])
  assert.deepEqual(await badges('[data-sa="other"]'), [], 'do not infer the provider from a model')
  assert.deepEqual(await badges('[data-sa="contrast"]'), [], 'no pretend agent badge')
  await there('[data-sa="week"] [data-provider] svg[aria-label="Codex"]')
  await click('[data-sa="week"]')
  await there('.sa-asked small')
  assert.equal(await p.run(() => document.querySelector('.sa-asked small').innerText), 'What Codex asked it')
  await click('.sa-o .acts .b')
  await there('.sv-h [data-provider="codex"]')
  await p.size(420, 740)
  await there('[data-w="narrow"] .sv-h')
  const narrow = await p.run(() => {
    const header = document.querySelector('.sv-h')
    return { state: header.innerText.includes('Working'), fits: header.scrollWidth <= header.clientWidth }
  })
  await p.size(480, 740)
  const large = await p.run(() => {
    const header = document.querySelector('.sv-h')
    const s = document.createElement('style')
    s.textContent = ':root { font-size: 12.5% !important }'
    document.head.append(s)
    const fits = header.innerText.includes('Working') && header.scrollWidth <= header.clientWidth
    s.remove()
    return fits
  })
  assert.ok(large, 'working state and controls fit with doubled text')
  await p.size(1440, 900)
  await click('.sv-h .b')
  await p.run(() => [...document.querySelectorAll('.side > .nav')].find(e => e.innerText.trim().startsWith('Overview')).click())
  await there('.ov-s [data-planet="week"]')
  const labels = await p.run(() => [...document.querySelectorAll('.ov-s .orbit-planet')].map(e => e.closest('[role="img"]')?.ariaLabel))
  const activity = await p.run(() => [...document.querySelectorAll('.ov-helpers .ov-face')].map(e => [e.getAttribute('aria-description'), e.title]))
  assert.deepEqual(activity, [
    ['Writing Lesson.tsx', 'Week view · Working · Codex · Writing Lesson.tsx'],
    ['Try it at phone width', 'Print and small screens · Working · Claude · Try it at phone width'],
    ['Reading parent.ts', 'Find other places with fixed colours · Working · Reading parent.ts'],
  ])
  const countFits = await p.run(() => {
    const status = document.querySelector('.ov-s:has([data-planet="week"])')
    status.style.width = '125px'
    const count = status.querySelector('small')
    return count.innerText.includes('5 subagents') && count.getBoundingClientRect().right <= status.getBoundingClientRect().right + 1
  })
  assert.deepEqual({ ...narrow, labels, countFits }, {
    state: true, fits: true, countFits: true,
    labels: ['Week view · Working · Codex', 'Print and small screens · Working · Claude', 'Find other places with fixed colours · Working'],
  })
  assert.deepEqual(p.errors, [])
  console.log('ok  Only mixed tasks show confirmed helper providers')

  await p.open('?full&still&subagents&latehelpers&childfirst&mixedproviders')
  await click('.nav.task[title^="Dark mode"]')
  await click('.subs-l .line')
  await there('[data-sa="other-mail"]')
  await there('.subs-l .line-t em')
  const slots = () => p.run(() => ['.subs-l .line', '[data-sa="other-mail"]'].map(selector => {
    const icon = document.querySelector(selector + ' .orbit-planet')
    return [icon.offsetWidth, icon.offsetHeight]
  }))
  assert.equal(await p.run(() => document.querySelectorAll('[data-planet="other-mail"]').length), 0,
    'a child arriving before its parent must not briefly wear the parent’s planet')
  assert.deepEqual(await slots(), [[16, 16], [24, 24]])
  assert.deepEqual(await badges('[data-sa="other-mail"]'), ['claude'])
  assert.deepEqual(await badges('[data-sa="week"]'), ['codex'])
  await p.run(() => dispatchEvent(new Event('demo-release')))
  await there('[data-sa="other"] [data-planet]')
  await there('.subs-l [data-planet="other-mail"]')
  await there('[data-sa="other-mail"] [data-planet]')
  assert.deepEqual(await slots(), [[16, 16], [24, 24]])
  const [parent, child, line] = await p.run(() => ['[data-sa="other"]', '[data-sa="other-mail"]', '.subs-l'].map(selector =>
    document.querySelector(selector + ' [data-planet]').dataset.variant))
  assert.notEqual(parent, child)
  assert.equal(child, line)
  assert.deepEqual(await badges('[data-sa="other-mail"]'), ['claude'])
  assert.deepEqual(await badges('[data-sa="week"]'), ['codex'])
  assert.deepEqual(p.errors, [])
  console.log('ok  A live nested helper gets one stable planet when the list arrives')

  for (const late of [false, true]) {
    await p.open('?full&still&subagents&mixedproviders&rewindhelpers' + (late ? '&latehelpers' : ''))
    await click('.nav.task[title^="Dark mode"]')
    await click('.subs-l .line')
    await there(late ? '.sa-all' : '.sa-h [data-provider="codex"]')
    if (!late) await there('.subs-l .line-t em')
    await p.run(() => dispatchEvent(new Event('demo-rewind')))
    await until(p, "document.querySelector('.subs-l')?.innerText.includes('1 subagent working')", 'rewound task')
    const activity = await p.run(() => document.querySelector('.subs-l .line-t em')?.innerText)
    assert.ok(!activity || activity === 'After rewind', 'old activity remained after rewind: ' + activity)
    await until(p, "document.querySelector('.sa-n')?.innerText === 'After rewind'", 'fresh helper with a reused id')
    await until(p, "document.querySelector('.subs-l .line-t em')?.innerText === 'After rewind'", 'activity for the new chat')
    if (late) await p.run(async () => {
      dispatchEvent(new Event('demo-release'))
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))
    })
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.sa-n')].map(e => e.innerText)), ['After rewind'])
    assert.deepEqual(await badges('.sa-all'), [], 'old providers disappear with the previous chat')
    assert.deepEqual(p.errors, [])
    console.log('ok  Rewind drops old helpers' + (late ? ' even with a late reply' : ''))
  }
})
