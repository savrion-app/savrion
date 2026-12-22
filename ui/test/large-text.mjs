// Text at 200%: the model menu still shows several models.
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
  assert.deepEqual(p.errors, [])
})
