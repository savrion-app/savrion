// Pictures of the usage graph on Settings, Usage: one account, two accounts of one agent, Claude and Codex, and a plan whose pace
// isn't known yet. Dark and light, 1366 and 900 wide, plus the hover and the table. Headless Edge with the demo; nothing opens on the screen.
// SAVRION_DEMO=<demo build> OUT=<folder> TAG=<r1> [ONLY=<substring>] node ui/test/usagegraph-shots.mjs
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const out = process.env.OUT ?? join(import.meta.dirname, '../node_modules/.usagegraph-shots'), tag = process.env.TAG ?? 'r1', only = process.env.ONLY
mkdirSync(out, { recursive: true })
const cases = {
  one: '?full&still&use=58,,off&burn',
  two: '?full&still&use=58,20@3.9,off&burn',
  mixed: '?full&still&use=58,,40&burn',
  early: '?full&still&use=58,,off',
}
await withEdge(async (p) => {
  const failed = []
  for (const theme of ['dark', 'light']) for (const [w, h] of [[1366, 820], [900, 700]]) for (const [name, q] of Object.entries(cases)) {
    const file = (x = '') => join(out, `${tag}-${name}${x}-${theme}-${w}.png`)
    if (only && !file().includes(only)) continue
    try {
      await p.size(w, h); await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' })
      await p.open(q); await until(p, () => document.querySelector('.side-b .nav'), 'the app')
      await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
      await until(p, () => [...document.querySelectorAll('.side-l .nav')].some((b) => b.innerText.trim() === 'Usage'), 'Usage in the list')
      await p.run(() => [...document.querySelectorAll('.side-l .nav')].find((b) => b.innerText.trim() === 'Usage').click())
      await until(p, () => document.querySelector('.burn-g svg'), 'the graph'); await wait(400)
      writeFileSync(file(), await p.shot())
      if (name !== 'early') {
        // Hover where the first account runs out, or else a little after now.
        const xy = await p.run(() => { const g = document.querySelector('.burn-g'), r = g.getBoundingClientRect(), dots = [...g.querySelectorAll('circle.dot')]; const d = dots[1] ?? dots[0]; const b = d.getBoundingClientRect(); return [b.x + b.width / 2, r.y + r.height / 2] })
        await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: xy[0], y: xy[1] }); await wait(300)
        writeFileSync(file('-hover'), await p.shot())
        await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 })
        if (name === 'two') { await p.run(() => [...document.querySelectorAll('.burn [role=radio]')].find((b) => b.innerText === 'Table').click()); await wait(300); writeFileSync(file('-table'), await p.shot()) }
      }
      console.log('saved', file())
    } catch (e) { failed.push(`${name} ${theme} ${w}: ${e.message}`); console.error('FAILED', name, theme, w, e.message) }
  }
  if (p.errors.length) console.error(p.errors)
  if (failed.length) process.exitCode = 1
})
