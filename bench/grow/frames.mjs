// Whether letting go of what moved changes a single picture: node bench/grow/frames.mjs <programs, built with the demo as their page> <out folder>. Only a try-out, never to merge.
// In the real window. Every movement is held and put forward 20 ms at a time, with a picture of each step, and ends as it would by itself. Each scene
// runs four times: twice as before the repair (what is finished stays), twice with it. Twice, to see what differs by itself.
// Then the same scenes at their own speed: what each element looks like when its movement ends, and one and two pictures later.
import { createHash } from 'node:crypto'
import { appendFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { sleep, windows, withWindow } from '../../ui/test/window/kit.mjs'
import { withEdge } from '../../ui/test/edge.mjs'

const out = process.argv[3], str = JSON.stringify; mkdirSync(out, { recursive: true })
const log = (l) => { console.log(l); appendFileSync(join(out, 'frames.txt'), l + '\n') }
const HOOK = `(() => {
  const cancel = Animation.prototype.cancel, animate = Element.prototype.animate; window.old = false; window.kept = 0; window.gone = 0; window.ends = []; window.watch = false
  // As before the repair: what is finished isn't taken off, except what was taken off then too (what stays as it ended).
  Animation.prototype.cancel = function () { const t = this.effect?.target, stays = this.effect?.getTiming().fill === 'forwards'; if (this.playState === 'finished' && (!stays || !t?.isConnected)) { if (window.old) { window.kept++; return } window.gone++ } return cancel.call(this) }
  const pic = (e) => { const c = getComputedStyle(e); return [c.opacity, c.transform, c.translate, c.scale, c.clipPath, c.height, c.width, c.filter, c.backgroundColor, c.boxShadow].join(' | ') }
  Element.prototype.animate = function (f, o) {
    const a = animate.call(this, f, o), e = this
    if (window.watch && !o?.pseudoElement) a.addEventListener('finish', () => {
      const others = () => e.getAnimations().filter((x) => x !== a).length, n0 = others(), s0 = pic(e)
      requestAnimationFrame(() => { const s1 = pic(e); requestAnimationFrame(() => { window.ends.push({ on: e.className?.baseVal ?? e.className, there: e.isConnected, others: n0 + others(), same: s0 === s1 && s1 === pic(e), s0, s1 }) }) })
    })
    return a
  }
  // Holds everything that moves, and puts it forward.
  window.held = new Map(); window.step = 0
  window.hold = () => { for (const a of document.getAnimations()) if (!held.has(a)) { held.set(a, step); a.pause() } }
  window.forward = async () => {
    hold(); const l = [...held]; step++
    for (const [a, from] of l) { if (a.playState === 'idle' || a.playState === 'finished') { held.delete(a); continue } const end = a.effect?.getComputedTiming().endTime ?? 0; if (end === Infinity) { a.currentTime = 0; continue } const at = (step - from) * 20; if (at >= end) { held.delete(a); a.finish() } else a.currentTime = at }
    const two = () => new Promise((f) => requestAnimationFrame(() => requestAnimationFrame(f))); await two(); hold(); await two(); return held.size
  }
  // How long an agent works counts on, and would be another picture each time.
  const at = Date.now(), Was = Date; if (!window.stoppedClock) window.Date = class extends Was { constructor(...a) { if (a.length) super(...a); else super(at) } static now() { return at } }
  // The words of the demo come when the script says so, a piece at a time.
  const later = window.setTimeout; window.gates = []; window.setTimeout = (f, ms, ...a) => ms === 77 ? (gates.push(f), 0) : later(f, ms, ...a)
  const s = document.createElement('style'); s.textContent = '*::-webkit-scrollbar-thumb { background: transparent !important } * { caret-color: transparent !important; cursor: none !important }'; document.head.append(s)
  return 1
})()`
const row = (t) => `[...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(${str(t)}))`
const open = (t) => `${row(t)}.click()`, key = (k, m = '') => `(document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: ${str(k)}, bubbles: true, cancelable: true, ${m} }))`
const panel = `document.querySelector('[data-shot=panel]').click()`, A = 'Where do we round', B = 'Upgrade to Vite 8'
// before: gets ready, at its own speed. act: what is looked at. mid: [step, what is done halfway].
const scenes = [
  { name: 'a chat opens', before: [open(A), open(B), open(A)], act: open(B) },
  { name: 'another chat, halfway', before: [open(B), open(A)], act: open(B), mid: [4, open(A)] },
  { name: 'the right card comes', before: [open(A), `document.querySelector('.panel') && ${panel}`], act: panel, after: `document.querySelector('.panel') || ${panel}` },
  { name: 'the right card goes', before: [open(A), `document.querySelector('.panel') || ${panel}`], act: panel, after: `document.querySelector('.panel') || ${panel}` },
  { name: 'the right card turns back halfway', before: [open(A), `document.querySelector('.panel') || ${panel}`], act: panel, mid: [4, panel] },
  { name: 'search closes', before: [open(A), key('k', 'ctrlKey: true')], needs: '.scrim', act: key('Escape') },
  { name: 'a menu closes', before: [open(A), `(() => { const b = ${row(A)}, r = b.getBoundingClientRect(); b.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 40, clientY: r.y + 8 })) })()`], needs: '.menu', act: key('Escape') },
  { name: 'a menu opens', before: [open(A)], act: `(() => { const b = ${row(A)}, r = b.getBoundingClientRect(); b.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 40, clientY: r.y + 8 })) })()`, after: key('Escape') },
  { name: 'a waiting message goes', fresh: true, say: B, needs: '.me.waits', act: `[...document.querySelectorAll('.me.waits')].find((x) => x.innerText.includes('Goes away')).querySelector('[aria-label=Cancel]').click()` },
  { name: 'part of an answer folds', before: [open(A), open(B), `document.querySelector('.chat-mid button[aria-expanded=false]:not([aria-haspopup])')?.click()`], needs: '.chat-mid button[aria-expanded=true]:not([aria-haspopup])', act: `document.querySelector('.chat-mid button[aria-expanded=true]:not([aria-haspopup])').click()` },
  { name: 'the overview comes', before: [open(A)], act: `document.querySelector('.side .nav:not(.task)').click()` },
  { name: 'settings go', before: [open(A), key(',', 'ctrlKey: true')], needs: '.set-in', act: key('Escape') },
  { name: 'the words at the bottom go', fresh: true, before: [open(A), `(() => { const b = ${row('Faster photo')}, r = b.getBoundingClientRect(); b.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 40, clientY: r.y + 8 })) })()`, `[...document.querySelectorAll('.menu .mi, .menu button')].find((x) => x.innerText.trim().startsWith('Archive')).click()`], needs: '.toast', act: `[...document.querySelectorAll('.toast button')].at(-1).click()` },
]
// Words that come in while an agent writes. every: a piece each so many steps. again: on its own chat, until all of it is there.
const W = 'Where do we round', line = 'Every price is rounded once, to whole cents, right before it is saved, so two sums never differ. ', write = (text, size) => `void savrionDemo.stream(${str(W)}, ${str(text)}, ${size}, window.free ? 16 : 77)`
const first = 'Only once, right before the price is saved.', long = Array.from({ length: 40 }, (_, i) => `${i + 1}. ${line}`).join('\n\n'), code = 'This is how it is done now.\n\n```ts\n' + Array.from({ length: 40 }, (_, i) => `export const part${i} = (cents: number) => Math.round(cents * ${i + 1})`).join('\n') + '\n```\n\nAnd that is all.'
const drain = `(async () => { for (let n = 0; n < 4000 && (gates.length || document.querySelector('.send.run')); n++) { gates.shift()?.(); await new Promise((f) => setTimeout(f, 4)) } })()`, words = { before: [open(W)], end: drain, words: true }
if (process.env.WORDS) scenes.length = 0
scenes.push(
  { ...words, name: 'the first words', act: write(first, 8), every: 4 },
  { ...words, name: 'a long answer', act: write(long, 60), every: 2, pre: 30 },
  { ...words, name: 'a code block', act: write(code, 70), every: 2, pre: 12 },
  { ...words, name: 'a stop halfway', act: write(long, 60), every: 2, pre: 20, mid: [12, `(() => { gates.length = 0; document.querySelector('.send.run').click() })()`], end: `(gates.length = 0, 1)` },
  { ...words, name: 'scrolling up while it writes', act: write(long, 60), every: 2, pre: 30, mid: [10, `(() => { const c = document.querySelector('[data-chat]'); c.dispatchEvent(new WheelEvent('wheel', { deltaY: -240, bubbles: true })); c.scrollTop -= 240 })()`] },
)
let bad = 0
// EDGE=1: in Edge without a window, to try the scenes on a PC.
const shown = (use) => process.env.EDGE ? withEdge(async (p) => { await p.size(1366, 820); await p.media({ 'prefers-reduced-motion': 'no-preference' }); await p.open('?full&still&motion'); await use({ main: { run: p.run, type: p.type, key: p.key, shot: async (f) => writeFileSync(f, await p.shot()), until: async (f, what, ms = 15_000) => { for (const t = Date.now(); !(await p.run(f)); await sleep(60)) if (Date.now() - t > ms) throw new Error('Waited too long for: ' + what) } } }) }) : withWindow(() => '<!doctype html>', use, {}, undefined, { programs: process.argv[2] })
await shown(async (w) => {
  const m = w.main, run = (f) => m.run(f)
  if (windows && !process.env.EDGE) { await m.send('Emulation.setDeviceMetricsOverride', { width: 1366, height: 820, deviceScaleFactor: 1, mobile: false }); await m.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }] }) }
  const fresh = async () => { await run(`void (setTimeout(() => { location.href = location.pathname + '?full&still&motion' }, 50))`); await sleep(1500); await m.until(`document.querySelectorAll('.nav.task').length > 3 && document.documentElement.dataset.parts !== undefined && !!document.querySelector('.box textarea')`, 'the demo', 40_000); await sleep(1500); await run(HOOK) }
  await fresh(); log(`look: ${str(await run(`({ w: innerWidth, h: innerHeight, reduce: matchMedia('(prefers-reduced-motion: reduce)').matches, agent: navigator.userAgent, ...document.documentElement.dataset })`))}`)
  const ready = async (s) => {
    if (s.words || s.fresh) await fresh() // Every answer stays in its chat, so each run begins with a new page.
    if (s.say) { await run(open(s.say)); await sleep(700); await run(`document.querySelector('.box textarea').focus()`); await m.type('Goes away'); await sleep(80); await m.key('Enter'); await m.until(`[...document.querySelectorAll('.me.waits')].some((x) => x.innerText.includes('Goes away'))`, 'it waits') }
    for (const b of s.before ?? []) { await run(`void (${b})`); await sleep(700) }
    if (s.needs) await m.until(`!!document.querySelector(${str(s.needs)})`, `${s.name}: ${s.needs}`)
    await run(`document.activeElement?.blur?.()`); await sleep(900)
  }
  for (const s of scenes) if (!process.env.ONLY || new RegExp(process.env.ONLY).test(s.name)) try {
    const runs = []; let moved = 0, gone = 0, kept = 0
    // The first one only warms up: what is read once stands ready afterwards.
    for (const way of ['warm', 'old', 'new', 'old', 'new']) {
      await ready(s); await run(`(window.free = false, window.old = ${way === 'old'}, window.kept = window.gone = 0, held.clear(), window.step = 0, 1)`)
      const pics = []; await run(`(() => { ${s.act}; return new Promise((f) => queueMicrotask(() => setTimeout(() => { hold(); f(1) }))) })()`)
      if (s.pre) { for (let i = 0; i < s.pre; i++) await run('(gates.shift()?.(), new Promise((f) => setTimeout(() => { hold(); f(1) }, 20)))'); for (let i = 0; i < 25; i++) await run('forward()') }
      const last = 34
      for (let i = 0; i < last; i++) {
        if (s.mid?.[0] === i) await run(`(() => { ${s.mid[1]}; return new Promise((f) => setTimeout(() => { hold(); f(1) })) })()`)
        if (s.every && i % s.every === 0) await run('(gates.shift()?.(), new Promise((f) => setTimeout(() => { hold(); f(1) }, 20)))')
        const n = await run('forward()'); if (way !== 'warm') { moved = Math.max(moved, n); const f = join(out, 'now.png'); await m.shot(f); pics.push(readFileSync(f)) }
      }
      await run('(() => { for (const a of held.keys()) a.play(); held.clear(); return 1 })()'); if (s.after) await run(`void (${s.after})`); if (s.end) await run(`(${s.end}, 1)`); if (s.words) await sleep(1500); await sleep(500)
      const n = await run('[window.kept, window.gone]'); if (way === 'old') kept += n[0]; if (way === 'new') gone += n[1]
      await run('(window.old = false, 1)'); if (way !== 'warm') runs.push(pics)
    }
    const [o1, n1, o2, n2] = runs, sha = (b) => createHash('sha1').update(b).digest('hex'), off = (x, y) => x.flatMap((b, i) => (sha(b) === sha(y[i]) ? [] : [i]))
    const self = off(o1, o2), a = off(o1, n1), b = off(o2, n2), steps = new Set(o1.map(sha)).size
    log(`${s.name}: ${o1.length} steps, ${steps} different pictures, ${moved} moving at once; taken off with the repair ${gone}, kept without ${kept}; differ by themselves ${str(self)}, with against without ${str(a)} and ${str(b)}`)
    if (steps < 3 || !gone) { log(`  NOTHING TO SEE in: ${s.name}`); bad++ }
    for (const i of new Set([...self, ...a, ...b])) for (const [k, l] of Object.entries({ o1, n1, o2, n2 })) writeFileSync(join(out, `${s.name.replace(/\W+/g, '-')}-${i}-${k}.png`), l[i])
    // One of each step, to look at.
    for (let i = 0; i < n1.length; i += 3) writeFileSync(join(out, `seen-${s.name.replace(/\W+/g, '-')}-${String(i).padStart(2, '0')}.png`), n1[i])
  } catch (e) { bad++; log(`BROKE ${s.name}: ${e.message}`); try { await m.shot(join(out, `broke-${s.name.replace(/\W+/g, '-')}.png`)) } catch { /* only a picture */ } await fresh() }
  // At its own speed.
  await fresh()
  for (const way of ['old', 'new']) {
    const l = []
    for (let i = 0; i < 3; i++) for (const s of scenes) if (new RegExp(process.env.OWN ?? process.env.ONLY ?? '').test(s.name)) try { await ready(s); await run(`(window.old = ${way === 'old'}, window.free = true, window.watch = true, window.ends = [], 1)`); await run(`void (${s.act})`); if (s.mid) { await sleep(90); await run(`void (${s.mid[1]})`) } await sleep(900); if (s.words) await m.until(`!document.querySelector('.send.run')`, 'the end of the answer', 40_000).catch(() => {}); if (s.after) { await run(`void (${s.after})`); await sleep(500) } l.push(...await run('window.ends')); await run('(window.watch = false, 1)') } catch (e) { log(`BROKE at its own speed, ${s.name}: ${e.message}`); bad++; await fresh() }
    const here = l.filter((x) => x.there), alone = here.filter((x) => !x.others), jump = alone.filter((x) => !x.same)
    log(`at its own speed, ${way === 'old' ? 'without' : 'with'} the repair: ${l.length} ends, ${here.length} on an element that stays, ${alone.length} with nothing else moving on it, ${jump.length} that look different afterwards; with something else moving too ${here.length - alone.length}`)
    for (const j of jump.slice(0, 12)) log(`  ${j.on}: ${j.s0}  ->  ${j.s1}`)
  }
})
rmSync(join(out, 'now.png'), { force: true })
if (bad) { log(`${bad} scenes say nothing`); process.exitCode = 1 }
