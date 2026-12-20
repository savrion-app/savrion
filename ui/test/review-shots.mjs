// Pictures of Review and Overview for the owner: dark and light, 1366 and 900 wide, with comments, Run it, long names, clashes,
// failed checks, many tasks, nothing at all, keyboard focus, the merge with Undo and discarding. Headless Edge, the demo, no window.
// SAVRION_DEMO=<demo build> node test/review-shots.mjs [only-this-name]   OUT=<folder> THEMES=dark WIDTHS=1366
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const out = process.env.OUT ?? 'C:/Users/Jelte/Projects/astrion/notes/designs/claude/review'
const themes = (process.env.THEMES ?? 'dark,light').split(','), widths = (process.env.WIDTHS ?? '1366,900').split(',').map(Number)
const only = process.argv[2], str = JSON.stringify
mkdirSync(out, { recursive: true })

await withEdge(async (p) => {
  const spot = (s, i = 0) => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].filter((x) => x.offsetParent).at(${i}); if (!e) throw new Error('Not there: ' + ${str(s)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
  const textSpot = (s, t) => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].find((x) => x.offsetParent && x.innerText.trim().startsWith(${str(t)})); if (!e) throw new Error('Not there: ' + ${str(t)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + Math.min(60, r.width / 2), r.y + r.height / 2] })()`)
  const mouse = (type, x, y, more = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1, ...more })
  const click = async ([x, y]) => { await mouse('mouseMoved', x, y, { button: 'none' }); await mouse('mousePressed', x, y); await mouse('mouseReleased', x, y); await wait(120) }
  const hover = async ([x, y]) => { await mouse('mouseMoved', x, y, { button: 'none' }); await wait(260) }
  const away = () => mouse('mouseMoved', 2, 400, { button: 'none' })
  const there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms)
  const task = async (t) => { await there('.nav.task'); await click(await textSpot('.nav.task', t)); await wait(400) }
  const overview = async () => { await click(await textSpot('.side .nav', 'Overview')); await there('.ov'); await wait(500) }
  let name = '', count = 0
  const shot = async (n) => { await away(); await wait(250); writeFileSync(join(out, `${name}-${n}.png`), await p.shot()); count++ }
  const shotHere = async (n) => { await wait(250); writeFileSync(join(out, `${name}-${n}.png`), await p.shot()); count++ }
  const open = async (q, w) => { await p.size(w, 820); await p.open(q); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts', 20000); await wait(400) }
  /// Three comments in two files, the way a person writes them.
  const comments = async () => {
    for (const [i, text] of [[3, 'Why is the old call still here? This would charge twice.'], [6, 'Keep the key in one place, not two.'], [-1, '']]) {
      if (i < 0) break
      await click(await spot('.review .num', i)); await there('.review textarea'); await p.type(text); await p.key('Enter'); await wait(150)
    }
    await p.key('j'); await wait(400)
    await click(await spot('.review .sect:nth-of-type(2) .num, .review .sect + .sect .num', 2)); await there('.review textarea'); await p.type('Does this survive a restart of the server?'); await p.key('Enter'); await wait(150)
    await p.run(() => { const s = document.querySelector('.review .seg button[aria-checked=false]'); s?.click() })
    await p.run(() => document.activeElement?.blur()); await wait(200)
  }
  const steps = {
    // ---------- Review
    'review-comments': async (w) => { await open('?full&still&site&seen', w); await task('Fix double charge'); await there('.review .num'); await comments() ; await shot('review-comments') },
    'review-message': async (w) => { await open('?full&still&site&seen', w); await task('Fix double charge'); await there('.review .num'); await comments(); if (w > 1000) { await click(await textSpot('.tray .more', 'See the message')); await shot('review-message') } },
    'review-run-slot': async (w) => { await open('?full&still&site&seen', w); await task('Fix double charge'); await there('.review .sect'); await wait(400); await shot('review-run-slot') },
    'review-run-hover': async (w) => { if (w < 1000) return; await open('?full&still&site&seen', w); await task('Fix double charge'); await there('.runit'); await hover(await spot('.runit-b')); await shotHere('review-run-hover') },
    'review-failed-checks': async (w) => { await open('?full&still&failnow', w); await task('Fix double charge'); await there('.review .sect'); await wait(400); await shot('review-failed-checks') },
    'review-conflict': async (w) => { await open('?full&still&clash', w); await task('Fix double charge'); await wait(600); if (!(await p.run(() => !!document.querySelector('.review')))) await p.run(() => [...document.querySelectorAll('.b')].find((b) => /Review|Read the changes/.test(b.innerText))?.click()); await wait(600); await shot('review-conflict') },
    'review-long': async (w) => { await open('?full&still&long&site&seen', w); await task('Fix double charge'); await there('.review .num'); await comments(); await shot('review-long') },
    'review-keyboard': async (w) => { await open('?full&still&site', w); await task('Fix double charge'); await there('.review .num'); await click(await spot('.review .num', 3)); await p.type('Why twice?'); await p.key('Enter'); await wait(150); await p.run(() => document.activeElement?.blur()); await p.key('j'); await p.key('n'); await p.key('n'); await wait(300); await p.key('Tab'); await p.run(() => { const b = [...document.querySelectorAll('.review .bar .b')].find((x) => /Send back/.test(x.innerText)); b?.focus() }); await shotHere('review-keyboard') },
    'review-menu': async (w) => { await open('?full&still', w); await task('Fix double charge'); await there('.review .sect'); await click(await spot('.review [aria-label="Which changes you see, and how"]')); await there('.menu'); await shotHere('review-menu') },
    'review-merging': async (w) => { await open('?full&still', w); await task('Fix double charge'); await there('.review .sect'); await wait(400); await p.key('M', { ctrl: true, shift: true }); await until(p, `document.body.innerText.includes('Nothing is merged yet')`, 'counting'); await shot('review-merging') },
    'review-discard': async (w) => { await open('?full&still', w); await task('Fix double charge'); await there('.review .sect'); await wait(300); if (w > 1000) await click(await textSpot('.review .bar .b', 'Discard')); else { await click(await spot('.review [aria-label="Which changes you see, and how"]')); await click(await textSpot('.menu .mi', 'Discard')) } await wait(500); await shotHere('review-discard') },
    'review-empty': async (w) => {
      // Review of a chat that changed nothing: the place is kept when the page goes, and the window comes back there.
      await open('?full&still', w); await overview()
      const id = await p.run(() => [...document.querySelectorAll('.ov-task')].find((x) => x.innerText.includes('Where do we'))?.dataset.row)
      if (!id) throw new Error('no such row')
      await p.run((id) => addEventListener('pagehide', () => localStorage.setItem('view', JSON.stringify({ at: 'review', task: id }))), id)
      await p.open('?full&still&keep', true); await until(p, `document.querySelector('.review')`, 'review', 15000); await wait(600); await shot('review-empty')
    },
    // ---------- Overview
    'overview': async (w) => { await open('?full&still', w); await overview(); await shot('overview') },
    'overview-hover-ready': async (w) => { await open('?full&still', w); await overview(); await hover(await textSpot('.ov-task.ov-need', 'Fix double charge')); await shotHere('overview-hover-ready') },
    'overview-hover-waiting': async (w) => { await open('?full&still', w); await overview(); await hover(await textSpot('.ov-task.ov-need', 'Try the migration')); await shotHere('overview-hover-waiting') },
    'overview-focus': async (w) => { await open('?full&still', w); await overview(); await p.run(() => document.querySelector('.ov-run.ov-task .ov-n')?.focus()); await p.key('Tab'); await p.key('Tab', { shift: true }); await shotHere('overview-focus') },
    'overview-many': async (w) => { await open('?tasks&still', w); await overview(); await shot('overview-many') },
    'overview-long': async (w) => { await open('?full&still&long', w); await overview(); await hover(await spot('.ov-task.ov-need', 1)); await shotHere('overview-long') },
    'overview-calm': async (w) => { await open('?full&still&calm', w); await overview(); await shot('overview-calm') },
    'overview-empty': async (w) => { await open('?empty&still', w); await overview(); await shot('overview-empty') },
    'overview-conflict': async (w) => { await open('?full&still&clash', w); await overview(); await hover(await textSpot('.ov-task.ov-need', 'Fix double charge')); await shotHere('overview-conflict') },
    'overview-failed-checks': async (w) => { await open('?full&still&failnow', w); await overview(); await hover(await textSpot('.ov-task.ov-need', 'Fix double charge')); await shotHere('overview-failed-checks') },
    'overview-merging': async (w) => { await open('?full&still', w); await overview(); await hover(await textSpot('.ov-task.ov-need', 'Fix double charge')); await click(await textSpot('.ov-task.ov-need .ov-more .b', 'Merge')); await until(p, `document.querySelector('[data-merge]')`, 'merging', 8000); await shot('overview-merging') },
  }
  for (const theme of themes) for (const w of widths) {
    await p.media({ 'prefers-color-scheme': theme })
    name = `${theme}-${w}`
    for (const [k, f] of Object.entries(steps)) {
      if (only && !k.startsWith(only)) continue
      try { await f(w) } catch (e) { console.error(`${name} ${k}: ${e.message}`) }
    }
  }
  if (p.errors.length) console.error('Page errors:', p.errors.slice(0, 5))
  console.log(`${count} pictures in ${out}`)
})
