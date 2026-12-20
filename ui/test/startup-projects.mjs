// Open each view and let pagehide save it. Each reload starts with a fresh module graph.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  await p.open('?full&still')
  await until(p, 'document.querySelectorAll(".side > .nav")[2]', 'sidebar')
  await until(p, 'document.documentElement.hasAttribute("data-parts")', 'idle preload')
  assert.ok(await p.run(() => performance.getEntriesByType('resource').some(r => /\/project-filter-.*\.js$/.test(r.name))), 'project filter loads separately before navigation')
  await p.run(() => document.querySelectorAll('.side > .nav')[2].click())
  await until(p, 'document.querySelector(".views")', 'views')
  const project = "document.querySelectorAll('.side .nav[aria-pressed]')[1]"
  for (const [index, at] of ['overview', 'pulls', 'issues'].entries()) {
    await p.run(i => document.querySelectorAll('.views button')[i].click(), index)
    await until(p, `document.querySelectorAll('.views button')[${index}]?.ariaCurrent === 'page'`, 'open ' + at)
    await p.open('?full&still&keep', true)
    await until(p, `document.querySelectorAll('.views button')[${index}]?.ariaCurrent === 'page' && ${project}`, at)
    await p.run(`${project}.focus()`)
    await p.key('Enter')
    await until(p, `${project}.ariaPressed === 'true' && document.querySelector('.ov-chip')`, 'filter on')
    assert.ok(await p.run(`document.activeElement === ${project}`))
    await p.key(' ')
    await until(p, `${project}.ariaPressed === 'false' && !document.querySelector('.ov-chip')`, 'filter off')
    assert.deepEqual(p.errors, [])
    console.log(at, 'restored and filtered by keyboard')
  }
})
