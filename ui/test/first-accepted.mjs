import assert from 'node:assert/strict'
import { withEdge, until } from './edge.mjs'

for (const which of ['reload', 'leave', 'ime']) await withEdge(async p => {
  await p.size(1440, 900)
  await p.cdp('Network.enable')
  await p.cdp('Network.setCacheDisabled', { cacheDisabled: true })
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `
    window.requestIdleCallback = () => 1
    window.sends = []
    window.heard = r => { if (['task.start', 'task.send'].includes(r.cmd)) sends.push(r.args.text) }
  ` })
  p.slow(/[\\/]task-title-[\w-]+\.js$/)
  const first = 'Start my first task'
  const follow = 'Unsent follow up'
  const next = 'Separate new task'
  try {
    await p.open('?empty&still')
    await until(p, () => document.activeElement?.matches('.start textarea'), 'new task')
    await p.type(first)
    await p.key('Enter')
    await until(p, () => document.querySelector('.nav.task') && document.activeElement?.matches('.box.waits textarea'), 'acknowledged first task with delayed controls')
    const id = await p.run(() => document.querySelector('.nav.task').dataset.key)
    assert(id && id !== 'new')
    const saved = () => p.run(k => JSON.parse(localStorage.getItem('draft:' + k)), id)
    if (which === 'ime') {
      // The title finishes loading while Chromium still has an uncommitted composition.
      await p.cdp('Input.imeSetComposition', { text: 'とう', selectionStart: 2, selectionEnd: 2 })
      await until(p, () => document.querySelector('.box.waits textarea')?.value === 'とう', 'active composition')
      p.slow()
      await until(p, () => performance.getEntriesByType('resource').some(r => /\/task-title-[\w-]+\.js$/.test(r.name) && r.responseEnd > 0), 'title received')
      await p.run(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))))
      assert.equal(await p.run(() => document.activeElement.closest('.box.waits')?.querySelector('textarea').value), 'とう')
      await p.type('東京')
      await until(p, () => document.querySelector('.chat .box:not(.waits) textarea')?.value === '東京', 'committed text, once')
      assert.equal(await saved(), '東京')
      assert.deepEqual(await p.run(() => sends), [first])
    } else {
      await p.type(follow)
      assert.equal(await p.run(() => document.activeElement.value), follow)
      assert.deepEqual(await p.run(() => sends), [first])
      if (which === 'reload') {
        // Simulate closing the page without ever allowing the held module to complete.
        await p.open('?empty&still&keep', true)
        await until(p, () => document.querySelector('.start textarea'), 'new page after shutdown')
        const newText = await p.run(() => document.querySelector('.start textarea').value)
        assert.deepEqual({ newText, follow: await saved() }, { newText: '', follow })
        assert.deepEqual(await p.run(() => sends), [])
      } else {
        await p.run(() => [...document.querySelectorAll('.side > .nav')][2].click())
        await until(p, () => JSON.parse(localStorage.view || '{}').at === 'overview' && !document.querySelector('.box.waits'), 'Overview unmounted the first editor')
        await p.run(() => document.querySelector('.side > .nav').click())
        await until(p, () => document.activeElement?.matches('.start textarea'), 'new empty composer')
        assert.equal(await p.run(() => document.activeElement.value), '')
        await p.type(next)
        await p.key('Enter')
        await until(p, () => sends.length >= 2, 'independent task accepted while the first chat controls remain stalled', 5000)
        assert.deepEqual(await p.run(() => sends), [first, next])
        assert.equal(await saved(), follow)
        p.slow()
        await until(p, () => document.querySelector('.nav.task.on')?.title === 'Separate new task' && document.querySelector('.chat .box:not(.waits) textarea'), 'second task stays selected')
        assert.equal(await p.run(() => document.querySelector('.chat textarea').value), '')
        await p.run(k => document.querySelector('.nav.task[data-key="' + k + '"]').click(), id)
        await until(p, () => document.querySelector('.chat textarea')?.value === 'Unsent follow up', 'first follow-up restored once')
        assert.deepEqual(await p.run(() => sends), [first, next])
      }
    }
    assert.deepEqual(p.errors, [])
    console.log('ok  task controls held', which)
  } finally { p.slow() }
})
