// The logo left of an answer is whole in every width of the window, and in a wide one nothing moves for it. SHOTS=<folder> keeps pictures.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const shown = (s) => p.run((s) => !!document.querySelector(s)?.checkVisibility(), s)
  for (const width of [480, 620, 760, 1100, 1440]) for (const scheme of ['light', 'dark']) {
    await p.size(width, 800); await p.media({ 'prefers-color-scheme': scheme }); await p.open('?full&still')
    await until(p, `document.querySelector('.box textarea') && document.documentElement.dataset.parts !== undefined`, 'the app', 20000)
    // In a small window the list of chats lies over the work, so it's opened for a moment.
    if (!await shown('.side')) { await p.key('b', { ctrl: true }); await until(p, `document.querySelector('.nav.task')`, 'the list') }
    await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Upgrade to Vite 8')).click()); await until(p, `document.querySelector('[data-chat] .turn-a')`, 'an answer with its logo')
    for (const [what, keys] of [['as it opens', null], ['side bar the other way', { key: 'b', how: { ctrl: true } }], ['side panel too', { key: 'b', how: { ctrl: true, alt: true } }]]) {
      if (keys) await p.key(keys.key, keys.how)
      await wait(350)
      const bad = await p.run(() => {
        const box = document.querySelector('[data-chat]'), b = box.getBoundingClientRect(), from = b.left + box.clientLeft, to = from + box.clientWidth, out = []
        // Icons of a wide table or code scroll with it. All others have to be inside.
        for (const e of box.querySelectorAll('svg, .turn-a')) { const r = e.getBoundingClientRect(); if (r.width && e.checkVisibility() && !e.closest('pre, table, .codebox, figure') && (r.left < from - 0.5 || r.right > to + 0.5)) out.push(`${e.closest('.row')?.className}: ${Math.round(r.left - from)} to ${Math.round(r.right - from)} of ${Math.round(to - from)}`) }
        return out
      })
      assert.deepEqual(bad, [], `${width} wide, ${scheme}, ${what}: every icon is inside the chat`)
      const at = await p.run(() => { const a = document.querySelector('[data-chat] .turn-a'), row = a.parentElement, s = getComputedStyle(row), r = row.getBoundingClientRect(); return { gap: Math.round(r.left + parseFloat(s.paddingLeft) - a.getBoundingClientRect().right), side: parseFloat(s.paddingLeft) - parseFloat(s.paddingRight), free: r.left - row.parentElement.getBoundingClientRect().left } })
      assert.equal(at.gap, 8, 'the logo keeps its distance from the text'); if (at.free > 17) assert.ok(Math.abs(at.side) < 0.1, `${width} wide: with room beside the column nothing moves`)
      // Your message above the answer stays at the top while you scroll, and starts where the words under it start.
      const off = await p.run(() => { const own = document.querySelector('.own i'), row = document.querySelector('[data-chat] .turn-a').parentElement; return own ? Math.abs(own.getBoundingClientRect().left - row.getBoundingClientRect().left - parseFloat(getComputedStyle(row).paddingLeft)) : 0 })
      assert.ok(off < 2, `${width} wide, ${what}: your message at the top is ${off} px off`)
      if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/logo-${width}-${scheme}-${what.replaceAll(' ', '-')}.png`, await p.shot())
    }
    assert.deepEqual(p.errors, [])
  }
  console.log('ok   the logo is whole from 480 to 1440 wide, light and dark, with and without the side bar and the side panel')
})
