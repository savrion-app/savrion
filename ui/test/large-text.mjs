// Text at 200%: the model menu still shows several models, and the card of an agent that isn't signed in keeps its words
// readable with both buttons together. At the normal size both stay as they are.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const start = async (query, w, h, large) => {
    await p.size(w, h); await p.open(query); await until(p, `document.documentElement.dataset.parts !== undefined`, 'every screen')
    if (large) await p.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 12.5% !important }'; document.head.append(s); dispatchEvent(new Event('resize')) })
    await wait(200)
  }
  for (const [w, h, large] of [[1366, 768, true], [1280, 720, true], [1920, 1080, true], [1440, 900, false], [683, 384, false]]) {
    await start('?full&still', w, h, large)
    await p.run(`document.querySelector('.box [data-shot=pick]').click()`); await until(p, `document.querySelector('.pk-list [role=option]')`, 'the model menu'); await wait(250)
    const m = await p.run(() => { const l = document.querySelector('.pk-list'), r = document.querySelector('.menu.pk').getBoundingClientRect(); return { rows: l.clientHeight / l.querySelector('[role=option]').offsetHeight, top: r.top, bottom: r.bottom, H: innerHeight } })
    assert.ok(m.rows >= 4.5, `${w} x ${h}${large ? ', large text' : ''}: ${m.rows.toFixed(1)} rows`); assert.ok(m.top >= 7 && m.bottom <= m.H - 7, JSON.stringify(m))
    console.log(`ok  model menu, ${w} x ${h}${large ? ', text 200%' : ''}: ${m.rows.toFixed(1)} rows`)
  }
  for (const [w, h, large] of [[1024, 768, true], [800, 600, true], [1366, 768, true], [1440, 900, false], [800, 600, false]]) {
    await start('?full&still&signedout', w, h, large); await until(p, `document.querySelector('.start .first-r')`, 'the card')
    const c = await p.run(() => {
      const r = (e) => e.getBoundingClientRect(), card = r(document.querySelector('.start .first-r')), words = r(document.querySelector('.first-r > span')), b = [...document.querySelectorAll('.first-x .b')].map(r)
      return { share: words.width / card.width, apart: Math.abs(b[0].top + b[0].height / 2 - b[1].top - b[1].height / 2), under: b[0].top >= words.bottom - 1, n: b.length, box: r(document.querySelector('.box')).top - card.bottom }
    })
    assert.equal(c.n, 2); assert.ok(c.apart < 2, `the buttons stand on one line: ${JSON.stringify(c)}`); assert.ok(c.share > (c.under ? .8 : .45), `the words have room: ${JSON.stringify(c)}`); assert.ok(c.box >= 0)
    if (w === 1440) assert.ok(!c.under, 'beside the words where there is room')
    console.log(`ok  sign-in card, ${w} x ${h}${large ? ', text 200%' : ''}: buttons ${c.under ? 'under' : 'beside'} the words`)
  }
  assert.deepEqual(p.errors, [])
})
