// Pictures of a first walk through the app on a messy computer (?real), 125%, dark, without glass. Not a test that passes or fails.
// SHOTS=<folder> node test/walk.mjs <walks, one after the other in one browser> [light]
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'
const str = JSON.stringify, dir = process.env.SHOTS, light = process.argv.includes('light')
let only = ''
mkdirSync(dir, { recursive: true })
await withEdge(async (p) => {
  let n = 0
  const shot = async (name) => { await wait(450); writeFileSync(join(dir, `${only}${light ? '-light' : ''}-${String(++n).padStart(2, '0')}-${name}.png`), await p.shot()) }
  const open = async (q = '?real', keep = false) => { await p.media({ 'prefers-color-scheme': light ? 'light' : 'dark' }); await p.size(1536, 864, 1.25); await p.open(q, keep); if (!keep) { await p.run(() => localStorage.setItem('settings', JSON.stringify({ v: 1, glass: 0 }))); await p.open(q + '&keep', true) } await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts', 20000); await wait(400) }
  const at = async (s, i = 0) => p.run(`(() => { const l = typeof ${str(s)} === 'string' && ${str(s)}.startsWith('=') ? [...document.querySelectorAll('button, a, [role=button], [role=menuitem], [role=tab], [role=option], [role=radio]')].filter((b) => b.getClientRects().length && ((b.innerText || '').trim() || b.getAttribute('aria-label') || b.title || '').startsWith(${str(s)}.slice(1))) : [...document.querySelectorAll(${str(s)})]; const e = l.at(${i}); if (!e) return null; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
  const click = async (s, i = 0, button = 'left') => { let a; for (let k = 0; k < 60 && !(a = await at(s, i)); k++) await wait(50); if (!a) { await shot('MISSING'); throw new Error('Not there: ' + s) } const [x, y] = a, send = (type, o) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button, clickCount: 1, ...o }); await send('mouseMoved', { button: 'none' }); await send('mousePressed'); await send('mouseReleased'); await wait(200) }
  const box = async (t) => { await click('.box textarea'); await p.type(t) }, chat = (t, i = 0, b) => p.run(`[...document.querySelectorAll('.nav.task')].filter((b) => b.title === ${str(t)}).at(${i})?.setAttribute('data-w', '')`).then(() => click('[data-w]', 0, b)).then(() => p.run(`document.querySelector('[data-w]')?.removeAttribute('data-w')`))
  const o = { p, shot, open, click, box, chat, wait, at, str, until }
  const file = await import('./walks.mjs')
  for (only of process.argv.slice(2).filter((x) => x !== 'light')) { n = 0; try { await file.walks[only](o); console.log('done', only) } catch (e) { console.log('STOPPED', only, e.message); await shot('stopped') } if (p.errors.length) console.log('ERRORS', p.errors.splice(0)) }
})
