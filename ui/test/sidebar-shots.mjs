// Pictures of the sidebar and of Search, dark and light, wide and at 900. Headless, nothing opens on the screen.
// `npx vite build --mode demo --outDir node_modules/.demo-look --emptyOutDir`, then
// `SAVRION_DEMO=<that folder> SHOTS=<folder> node test/sidebar-shots.mjs`.
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, withEdge, wait } from './edge.mjs'

const out = process.env.SHOTS ?? join(import.meta.dirname, '../node_modules/.shots')
mkdirSync(out, { recursive: true })
const themes = (process.env.THEMES ?? 'dark,light').split(','), widths = (process.env.WIDTHS ?? '1366,900').split(',').map(Number)
const J = JSON.stringify

await withEdge(async (p) => {
  let pre = ''
  const shot = async (name) => { await wait(420); writeFileSync(join(out, pre + name + '.png'), await p.shot()) }
  const start = async (q) => { await p.open(q); await until(p, () => document.querySelector('.side-b .nav'), 'app'); await wait(600) }
  const at = (sel, t) => p.run(`(() => { const e = [...document.querySelectorAll(${J(sel)})].find(x => x.offsetParent && (!${J(t)} || x.innerText.trim().startsWith(${J(t)}))); if (!e) return null; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
  const mouse = (type, xy, button = 'none', clickCount = 0) => p.cdp('Input.dispatchMouseEvent', { type, x: xy[0], y: xy[1], button, clickCount })
  const click = async (sel, t, button = 'left') => { const xy = await at(sel, t); if (!xy) throw new Error(`No ${sel} ${t}`); await mouse('mouseMoved', xy); await mouse('mousePressed', xy, button, 1); await mouse('mouseReleased', xy, button, 1) }
  const hover = async (sel, t) => { const xy = await at(sel, t); if (xy) await mouse('mouseMoved', xy) }
  const away = () => mouse('mouseMoved', [700, 400])
  const clear = () => p.run(() => { const i = document.querySelector('.find-h input'); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(i, ''); i.dispatchEvent(new Event('input', { bubbles: true })) })
  for (const theme of themes) for (const w of widths) {
    pre = `${theme}-${w}-`
    await p.size(w, 820); await p.media({ 'prefers-color-scheme': theme })

    await start('?full&still')
    await shot('01-sidebar')
    await hover('.nav.task', 'Fix double'); await shot('02-hover')
    await click('.nav.task', 'Fix double', 'right'); await shot('03-rightclick'); await p.key('Escape'); await away()
    await p.run(() => document.querySelector('.side-l .nav.task')?.focus()); await p.key('ArrowDown'); await p.key('ArrowDown'); await shot('04-keyboard-focus')

    // Search, after two tasks were open, so that Last opened has its times.
    await click('.nav.task', 'Keys for old'); await wait(300); await click('.nav.task', 'Fix double'); await wait(400)
    await p.key('k', { ctrl: true }); await until(p, () => document.querySelector('.find-h input'), 'search'); await shot('10-search')
    await p.key('ArrowDown'); await p.key('ArrowDown'); await shot('11-search-keyboard')
    await p.type('retry'); await wait(500); await shot('12-search-retry')
    await clear(); await p.type('theme'); await wait(500); await shot('13-search-setting')
    await clear(); await p.type('zzqqx'); await wait(500); await shot('14-search-empty')
    await p.key('Escape')

    await start('?full&pair&still'); await shot('20-clash-nested')
    await start('?full&tasks&still'); await shot('30-5000-tasks')
    await click('.nav.older', 'Older'); await wait(700); await away(); await shot('31-older-open')
    await p.run(() => { const l = document.querySelector('.side-l'); l.scrollTop = 900 }); await wait(300); await shot('32-scrolled')
    await click('.nav.older', 'Older'); await wait(200)
    for (let i = 0; i < 4; i++) { await p.run(() => { const l = document.querySelector('.side-l'); l.scrollTop = l.scrollHeight }); await wait(150) }
    await shot('33-end')
    // The last project's Older opened, and at its end the way back to only the newest.
    await p.run(() => [...document.querySelectorAll('.nav.older[aria-expanded=false]')].at(-1)?.click()); await wait(600)
    for (let i = 0; i < 4; i++) { await p.run(() => { const l = document.querySelector('.side-l'); l.scrollTop = l.scrollHeight }); await wait(150) }
    await hover('.nav.less'); await shot('34-older-end'); await away()
    await start('?full&long&still'); await shot('40-long-names')
  }
})
