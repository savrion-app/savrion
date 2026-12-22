// What was drawn is what you see: the line under the box of a new task, and the ring of a plan.
// node test/exact.mjs, after npm run demo
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  await p.size(1440, 900, 1.25); await p.open('?full&still&infolder'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'the screens')
  await p.run(() => document.querySelector('[data-folder]').click()); await until(p, `[...document.querySelectorAll('.menu .mi')].some((b) => b.innerText.includes('tidepool'))`, 'the folders')
  await p.run(() => [...document.querySelectorAll('.menu .mi')].find((b) => b.innerText.includes('tidepool')).click()); await until(p, `document.querySelector('.where .pick') && document.querySelector('.fr-ex button .i')`, 'the choices'); await until(p, `document.querySelectorAll('.box-u .pick').length === 3`, 'the folder, the place and the branch'); await wait(500)
  const at = await p.run(() => {
    const x = (s) => document.querySelector(s).getBoundingClientRect().x, names = [...document.querySelectorAll('.box-u .pick')], t = document.querySelector('.start .box textarea')
    return { text: t.getBoundingClientRect().x + parseFloat(getComputedStyle(t).paddingLeft), folder: x('[data-folder] > .i'), idea: x('.fr-ex button .i'), colours: [...new Set(names.map((b) => getComputedStyle(b).color))], gaps: names.map((b) => { const [i, n] = b.children; return Math.round(n.getBoundingClientRect().x - i.getBoundingClientRect().right) }), cut: names.filter((b) => b.children[1].scrollWidth > b.children[1].clientWidth + 1).map((b) => b.innerText) }
  })
  assert.ok(Math.abs(at.folder - at.text) <= 1.5 && Math.abs(at.idea - at.text) <= 1.5, `one left edge: ${JSON.stringify(at)}`)
  assert.equal(at.colours.length, 1, 'the choices are equally loud'); assert.deepEqual(at.gaps, [6, 6, 6]); assert.deepEqual(at.cut, [], 'with room for it a name is whole')
  // Violet while there is room and amber from 85%. In between they would mix to pink.
  await p.open('?full&still&marks&use=0,78,84,85,x'); await until(p, `document.querySelectorAll('.nav.use .gauge').length >= 4`, 'the rings'); await wait(900)
  const ring = await p.run(() => [...document.querySelectorAll('.nav.use .gauge')].map((g) => g.style.getPropertyValue('--g'))), amber = ring.map((c) => c.includes('--g-amb'))
  assert.deepEqual(amber.slice(1, 4), [false, false, true], ring.join(' | ')); assert.deepEqual(p.errors, [])
  console.log('ok   the line under a new task, and the rings')
})
