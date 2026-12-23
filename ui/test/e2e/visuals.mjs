// Charts and small visuals in an answer, drawn by the web view of this system. A visual stands in a frame without scripts, so only
// a picture of the window shows what is in it.
import { assert, sleep, str } from './lib.mjs'
import { chat, drawn, words } from './things.mjs'

const chart = (x) => '```chart | ' + JSON.stringify(x) + ' | ```'
const ANSWER = ['Here they are.', '', chart({ type: 'bar', title: 'Visits', labels: ['Mon', 'Tue', 'Wed'], values: [3, 5, 4], unit: 'visits' }), '', chart({ type: 'line', title: 'Lessons', labels: ['Jan', 'Feb', 'Mar'], series: [{ name: '2026', values: [10, 30, 20] }] }), '',
  '```svg | <svg viewBox="0 0 400 120" xmlns="http://www.w3.org/2000/svg"><title>A sign</title><rect width="400" height="120" fill="#c8285a"/></svg> | ```', '',
  '```visual 210 | <title>Two halves</title><style>.a,.b{height:90px}.a{background:#1c6b78}.b{background:#e8a37a}</style><div class="a"></div><div class="b"></div> | ```', '',
  chart({ type: 'bar', labels: ['a', 'b'], values: [1] }), '', '```visual | <button onclick="go()">Go</button><script>go()</script> | ```', '', 'That is all of them.'].join(' | ')
const box = (title) => `[...document.querySelectorAll('[data-chat] .drawn')].find((b) => b.querySelector('figcaption')?.innerText.startsWith(${str(title)}))`

export default [
  ['charts and visuals in an answer', async (t) => {
    await chat(t, {}, { say: `say: ${ANSWER}`, until: /That is all of them/ })
    /// Only what is near the view is drawn, so it looks from the top down.
    const show = async (what, name) => {
      for (let y = 0, i = 0; !(await t.run(`!!(${what})`)); i++) { if (i === 60) throw new Error(`${name} isn't there`); y = await t.run(`(() => { const c = document.querySelector('[data-chat]'), end = ${y} > c.scrollHeight; c.scrollTop = end ? 0 : ${y}; return end ? 0 : ${y} + 250 })()`); await sleep(120) }
      await t.run(`(() => { const e = ${what}; document.querySelector('[data-look]')?.removeAttribute('data-look'); e.dataset.look = ''; e.scrollIntoView({ block: 'center' }) })()`)
    }
    await show(box('Visits'), 'the bars'); assert.equal(await t.run(`document.querySelectorAll('[data-look] svg .vz-bar').length`), 3)
    assert.ok(await t.run(`[...document.querySelectorAll('[data-look] .vz-bar')].every((b) => b.getBBox().height > 5)`), 'each with a height')
    await show(box('Lessons'), 'the line'); assert.ok(await t.run(`document.querySelector('[data-look] svg .vz-line').getTotalLength() > 50`))
    // Really in colour on the screen, from a frame that can do nothing.
    await show(box('A sign'), 'the drawing'); await drawn(t, '[data-look]', [[200, 40, 90]], 'the drawing', 0.3)
    await show(box('Two halves'), 'the visual'); assert.deepEqual(await t.run(`(() => { const f = document.querySelector('[data-look] iframe'); return [f.getAttribute('sandbox'), f.contentDocument] })()`), ['', null])
    await drawn(t, '[data-look] iframe', [[28, 107, 120], [232, 163, 122]], 'both halves of the visual', 0.2)
    // What is broken says why and is its code.
    await show(`[...document.querySelectorAll('.vz-no')].find((e) => e.innerText.includes('needs a script'))`, 'the second broken one'); await show(`[...document.querySelectorAll('.vz-no')].find((e) => e.innerText.includes('a number for each name'))`, 'the first broken one')
    assert.match(await words(t, '[data-look] > p'), /^This chart can’t be drawn: it doesn’t have a number for each name, so here is its code\.$/); assert.match(await words(t, '[data-look] .codebox'), /"values"/)
    await show(`[...document.querySelectorAll('.vz-no')].find((e) => e.innerText.includes('needs a script'))`, 'the visual with a script'); assert.match(await words(t, '[data-look] .codebox'), /onclick="go\(\)"/)
  }, { limit: 180 }],
]
