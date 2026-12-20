// Pictures of the menus, the narrow window, toasts and empty states, for the design notes. Headless, nothing shows on screen.
// OUT=<folder> TAG=before|after SAVRION_DEMO=<demo build> node test/menus-shots.mjs
import { mkdirSync, writeFileSync } from 'node:fs'
import { until, withEdge, wait } from './edge.mjs'
const out = (process.env.OUT ?? 'C:/Users/Jelte/Projects/astrion/notes/designs/claude/menus/') + (process.env.TAG ?? 'after') + '/'
mkdirSync(out, { recursive: true })
const themes = (process.env.THEMES ?? 'dark,light').split(','), widths = (process.env.WIDTHS ?? '1366,900').split(',').map(Number)
const only = process.env.ONLY ? new RegExp(process.env.ONLY) : null
const log = []
await withEdge(async (p) => {
  let pre = ''
  const J = JSON.stringify
  const shot = async (name) => { if (only && !only.test(name)) return; await wait(450); writeFileSync(out + pre + name + '.png', await p.shot()) }
  const clickText = (sel, t) => p.run(`(() => { const e = [...document.querySelectorAll(${J(sel)})].find(x => x.offsetParent && x.innerText.trim().startsWith(${J(t)})); if (!e) return false; e.click(); return true })()`)
  const center = (sel, t) => p.run(`(() => { const e = [...document.querySelectorAll(${J(sel)})].find(x => x.offsetParent && (!${J(t)} || x.innerText.trim().startsWith(${J(t)}))); if (!e) return null; e.scrollIntoView({block:'center'}); const r = e.getBoundingClientRect(); return [r.x + Math.min(r.width/2, 120), r.y + r.height/2] })()`)
  const mouse = (type, xy, button = 'none', clickCount = 0) => p.cdp('Input.dispatchMouseEvent', { type, x: xy[0], y: xy[1], button, clickCount })
  const rclick = async (sel, t) => { const xy = await center(sel, t); if (!xy) { log.push(`${pre}no ${sel} ${t}`); return false } await mouse('mouseMoved', xy); await mouse('mousePressed', xy, 'right', 1); await mouse('mouseReleased', xy, 'right', 1); return true }
  const esc = async () => { await p.key('Escape'); await wait(150) }
  const start = async (q) => { await p.open(q); await until(p, () => document.querySelector('.side-b .nav, main'), 'app'); await wait(700) }
  const sideways = () => p.run(() => [...document.querySelectorAll('main *, .app *')].filter((e) => e.offsetParent && e.scrollWidth > e.clientWidth + 2 && /auto|scroll/.test(getComputedStyle(e).overflowX) && !e.closest('pre,.diff,.dl,.term,.xterm,code,.tablewrap,.codebox')).map((e) => e.className).slice(0, 5))
  const cutOff = () => p.run(() => document.documentElement.scrollWidth > innerWidth + 1 || document.body.scrollWidth > innerWidth + 1)
  for (const theme of themes) for (const w of widths) {
    pre = `${theme}-${w}-`
    await p.size(w, 820); await p.media({ 'prefers-color-scheme': theme })
    await start('?full&still&autos')
    // Menus
    await rclick('.nav.task', 'Where do we round'); await shot('01-task-menu-question'); await esc()
    await rclick('.nav.task', 'Fix double'); await shot('02-task-menu-changes'); await esc()
    await rclick('.side-p, .nav.cl-head', 'tidepool'); await shot('03-project-menu'); await esc()
    await clickText('.nav', 'More'); await shot('04-more-menu'); await esc()
    await clickText('.nav.task', 'Fix double'); await wait(500); await clickText('button', 'Chat'); await wait(500)
    await rclick('.row[data-i] .me, .row[data-i] [class*=me]', ''); await shot('05-message-menu'); await esc()
    await rclick('.row[data-i] .md p, .row[data-i] p', ''); await shot('06-answer-menu'); await esc()
    // Main screens
    log.push(`${pre}chat sideways=${J(await sideways())} cut=${await cutOff()}`); await shot('10-chat')
    if (await clickText('button', 'Review')) { await wait(700); log.push(`${pre}review sideways=${J(await sideways())} cut=${await cutOff()}`); await shot('11-review') }
    await clickText('.nav', 'Overview'); await wait(600); log.push(`${pre}overview sideways=${J(await sideways())} cut=${await cutOff()}`); await shot('12-overview')
    await clickText('.nav', 'Automations'); await wait(600); log.push(`${pre}autos sideways=${J(await sideways())} cut=${await cutOff()}`); await shot('13-automations')
    await clickText('.nav', 'Settings'); await wait(700); log.push(`${pre}settings sideways=${J(await sideways())} cut=${await cutOff()}`); await shot('14-settings')
    await clickText('.side-l .nav', 'Permissions'); await wait(500); await shot('15-settings-permissions')
    // Toasts
    await start('?full&still'); await clickText('.nav.task', 'Where do we round'); await wait(600)
    await rclick('.nav.task', 'Faster photo'); await clickText('.menu .mi', 'Archive'); await wait(300); await shot('20-toast-undo')
    await start('?full&still&refuse'); await clickText('.nav.task', 'Where do we round'); await wait(600)
    await p.key('F2'); await wait(300); await p.key('a', { ctrl: true }); await p.type('Rounding rules'); await p.key('Enter'); await wait(1200); await shot('22-toast-retry')
    await start('?full&still&refuse'); await clickText('.nav.task', 'Where do we round'); await wait(400)
    await p.run(() => document.querySelector('.box textarea')?.focus()); await p.type('Round down instead'); await p.key('Enter'); await wait(1200); await shot('21-toast-refused')
    // Empty states
    await start('?empty&still'); await shot('30-empty-first')
    await start('?full&still&autos'); await p.key('k', { ctrl: true }); await p.type('zzqqx'); await shot('31-search-none'); await esc(); await esc()
    await start('?full&still'); await clickText('.nav', 'Automations'); await wait(600); await shot('32-automations-none')
    await start('?full&still&noplugs'); await clickText('.nav', 'Plugins'); await wait(700); await shot('33-plugins-none')
    await start('?full&still'); await clickText('.nav', 'Plugins'); await wait(700)
    await p.run(() => { const i = [...document.querySelectorAll('input')].find((x) => x.offsetParent && x.getAttribute('aria-label') === 'Search plugins'); i?.focus() }); await p.type('zzqqx'); await wait(300); await shot('34-plugins-search-none')
  }
  log.push('errors: ' + J(p.errors.slice(0, 10)))
})
console.log(log.join('\n'))
