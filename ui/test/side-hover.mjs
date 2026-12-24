// The list of tasks isn't a button: with the mouse on it only the row under the mouse gets a colour, also when the list is longer than fits.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const failed = []
await withEdge(async (p) => {
  const mouse = (type, x, y) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1 })
  for (const theme of ['light', 'dark']) for (const w of [1100, 560]) for (const glass of w === 1100 ? [true, false] : [true]) {
    const name = `${theme}, ${w} wide${glass ? '' : ', without glass'}`
    try {
      await p.media({ 'prefers-color-scheme': theme }); await p.size(w, 560); await p.open('?full&still'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen')
      if (!(await p.run(`!!document.querySelector('.side .side-l')`))) await p.run(`document.querySelector('.show-side').click()`)
      await until(p, `document.querySelector('.side-l.more .nav.task')`, 'a list that is longer than fits'); if (!glass) await p.run(() => { delete document.documentElement.dataset.glass })
      const color = () => p.run(() => { const row = document.querySelectorAll('.side-l .nav.task:not(.on, [aria-current])')[1], r = row.getBoundingClientRect(); return { theme: document.documentElement.dataset.theme, list: getComputedStyle(row.closest('.side-l')).backgroundColor, row: getComputedStyle(row).backgroundColor, at: [r.left + r.width / 2, r.top + r.height / 2] } })
      await mouse('mouseMoved', w - 5, 300); await wait(400); const off = await color(); assert.equal(off.theme, theme)
      await mouse('mouseMoved', ...off.at); await wait(100); const on = await color(); await mouse('mousePressed', ...off.at); await wait(100); const down = await color(); await mouse('mouseReleased', w - 5, 300)
      assert.deepEqual([on.list, down.list], [off.list, off.list], 'the list stays as it is'); assert.notEqual(on.row, off.row, 'the row under the mouse gets its colour')
      console.log(`ok   ${name}: list ${off.list}, row ${off.row} → ${on.row}`)
    } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 300)}`) }
  }
  // Long text that is cut has the class too. A real button with it still answers the mouse.
  try {
    await mouse('mouseMoved', 5, 5); await p.run(() => { for (const [tag, cls, top] of [['div', 'sa-long cut more', 100], ['button', 'more', 300]]) { const e = document.createElement(tag); e.className = cls; e.id = tag + '-t'; e.style.cssText = `position: fixed; z-index: 999; left: 100px; top: ${top}px; width: 100px; height: 100px; transition: none`; document.body.append(e) } })
    const color = (id) => p.run((id) => getComputedStyle(document.getElementById(id)).backgroundColor, id)
    for (const [id, top, changes] of [['div-t', 150, false], ['button-t', 350, true]]) { const off = await color(id); await mouse('mouseMoved', 150, top); await wait(100); assert.equal(await color(id) !== off, changes, id) }
    console.log('ok   text that is cut, and a real button')
  } catch (e) { failed.push('cut'); console.log(`NOT  text that is cut, and a real button: ${e.message.slice(0, 300)}`) }
})
if (failed.length) process.exit(1)
