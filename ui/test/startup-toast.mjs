import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{
    window.mergeScans = 0
    const query = document.querySelectorAll
    document.querySelectorAll = function (selector) {
      if (selector === '[data-merge]') window.mergeScans++
      return query.call(this, selector)
    }
  }` })
  await p.open('?full&still')
  await until(p, 'document.documentElement.hasAttribute("data-parts") && document.querySelector(".toast-a")', 'app startup')
  const idle = await p.run(() => {
    const area = document.querySelector('.toast-a')
    return { scans: window.mergeScans, positioned: !!area.style.bottom, empty: !area.childElementCount }
  })
  for (const title of ['Upgrade', 'Fix broken anchors']) {
    await p.run(t => [...document.querySelectorAll('.nav.task')].find(x => x.title.startsWith(t)).focus(), title)
    await p.key('P', { ctrl: true, shift: true })
    await until(p, "document.querySelector('.toast-a .toast')?.innerText.includes('is pinned')", 'pin notification')
    assert.ok(await p.run(t => {
      const area = document.querySelector('.toast-a'), box = area.getBoundingClientRect()
      return area.innerText.includes(t) && area.style.bottom && box.top > 0 && box.bottom < innerHeight &&
        Math.abs(box.left - document.querySelector('.app > main').getBoundingClientRect().left) < 1
    }, title), 'first visible notification fits over the work area')
    await p.run(() => [...document.querySelectorAll('.toast .b')].find(b => b.innerText.startsWith('Undo')).click())
    await until(p, "!document.querySelector('.toast-a .toast, [data-line=pins]')", 'Undo clears notification and pin')
  }
  assert.deepEqual(p.errors, [])
  assert.deepEqual(idle, { scans: 0, positioned: false, empty: true })
  console.log('ok  Empty notifications skip startup layout. Both visible notifications fit and Undo works.')

  // The pending merge has its own row in Review. Leaving Review makes the countdown visible here.
  await p.run(() => document.querySelector('.nav.task[title^="Fix double"]').click())
  await until(p, `[...document.querySelectorAll('.review .bar .b')].some(b => b.innerText.startsWith('Merge into') && b.ariaDisabled !== 'true')`, 'merge ready')
  await p.run(() => [...document.querySelectorAll('.review .bar .b')].find(b => b.innerText.startsWith('Merge into')).click())
  await until(p, "document.body.innerText.includes('Nothing is merged yet')", 'countdown in Review')
  assert.equal(await p.run(() => document.querySelectorAll('.toast-m').length), 0, 'no duplicate in Review')
  await p.run(() => document.querySelector('.side > .nav').click())
  await until(p, "document.querySelector('.toast-a')?.innerText.includes('merges into')", 'countdown when elsewhere')
  await until(p, "document.querySelector('.toast-a')?.innerText.includes('merged into')", 'completion when elsewhere')
  assert.deepEqual(p.errors, [])
  console.log('ok  Background merge countdown and completion appear once')
})
