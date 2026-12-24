import { battery } from './battery'
import { busy, early, sAny, world } from './store'
import { settings, sSettings } from './theme'
import { DUR, EASE, sUi, sView, ui, view } from './ui'
import './motion.css'

/// Movement between screens. It only looks at what React has done and never holds it up: the new screen stands in its
/// place and works before anything moves. The next switch ends whatever still moves. No other file has to know of it.

const root = document.documentElement, reduce = matchMedia('(prefers-reduced-motion: reduce)')
/// 2: everything, 1: only fades, 0: changes happen at once.
/// What comes after the first paint: the light of the planet, sparks and rolling numbers. See light.ts.
let light: typeof import('./light') | null = null
export const much = () => (document.hidden || reduce.matches || root.dataset.motion === 'off' ? 0 : root.dataset.motion === 'less' ? 1 : 2)
export const one = (q: string, from: ParentNode = document) => from.querySelector<HTMLElement>(q)
const all = (q: string) => [...document.querySelectorAll<HTMLElement>(q)]
/// -1 with the sidebar on the right: then what comes from the side comes from the other one.
export const side = () => (root.dataset.side === 'right' ? -1 : 1)

// ---------- moving

/// What moves now, and how to tidy up after it.
const live = new Map<Animation, () => void>()
export function end(only = (_: Animation) => true) { for (const [a, tidy] of live) if (only(a)) { a.onfinish = null; a.cancel(); tidy(); live.delete(a) } }
/// What closed is gone as soon as you go on: by typing, or by the next menu or window.
const gone = () => end((a) => !!((a.effect as KeyframeEffect).target as Element | null)?.closest('.leaving:not(.start)'))
/// A menu that closes because you type is out of the way at once.
let typed = -1e3
function typing(e: Event) { gone(); if (e.type === 'input' || (e as KeyboardEvent).key?.length === 1) typed = performance.now() }
export function run(el: Element | null, f: Keyframe[] | Keyframe, duration: number, o: KeyframeAnimationOptions = {}, tidy = () => {}) {
  if (!el) return
  const a = el.animate(f as Keyframe[], { duration, easing: EASE, ...o })
  live.set(a, tidy)
  // Taken off once it is done, except what has to stay as it ended: on Linux the page otherwise keeps more memory for every chat you open.
  // Its end is told a moment later, and it can have started again by then.
  a.onfinish = () => { live.delete(a); tidy(); if (a.playState === 'finished' && (o.fill !== 'forwards' || !el.isConnected)) a.cancel() }
  return a
}
const fade = (el: Element | null, ms: number, from = 0.3) => run(el, [{ opacity: from }, {}], ms)
/// From `x`, `y` to where it stands. In whole pixels of the screen, because letters between two pixels look blurred.
function slide(el: Element | null, x: number, y: number, ms: number) {
  const whole = (v: number) => Math.round(v * devicePixelRatio) / devicePixelRatio
  x = whole(x); y = whole(y)
  const n = Math.round(Math.max(Math.abs(x), Math.abs(y)) * devicePixelRatio)
  if (!n || much() < 2) return
  let easing = 'linear(0'
  for (let left = n; left > 0;) {
    const by = Math.ceil(left / 12), t = (1 - ((left - by / 2) / n) ** 0.25) * 100
    easing += `, ${1 - left / n} ${t}%, ${1 - (left -= by) / n} ${t}%`
  }
  return run(el, [{ transform: `translate(${x}px, ${y}px)` }, { transform: 'none' }], ms, { easing: easing + ', 1)' })
}
const settle = (q: string, x: number, y: number, ms: number) => all(q).forEach((el) => { fade(el, ms); slide(el, x, y, ms) })

/// React let go of this part of the screen. It stands there a moment longer, for the eye only.
/// What closes goes evenly. With the curve of what comes in, most of it would be gone within three frames, and that looks like no
/// motion at all.
const OUT = { ms: 170, easing: 'cubic-bezier(.4, 0, .6, 1)' }
/// `at`: goes in front of this one, for what fades where it stood.
export function leave(el: HTMLElement, into: Element, to: Keyframe | Keyframe[], ms: number, easing = EASE, at: Node | null = null) {
  el.inert = true; el.classList.add('leaving')
  for (const x of [el, one('[role=dialog]', el), one('.menu', el)]) for (const k of ['data-part', 'aria-modal', 'role']) x?.removeAttribute(k)
  // No second one with the same name while the next one opens.
  for (const x of el.querySelectorAll('[id]')) if (!x.closest('svg')) x.removeAttribute('id')
  into.insertBefore(el, at?.parentNode === into ? at : null)
  run(el, much() < 2 ? { opacity: 0 } : to, ms, { fill: 'forwards', easing }, () => el.remove())
}

// ---------- another page, chat or tab

const pages = ['overview', 'pulls', 'issues', 'pull', 'new', 'chat', 'review', 'send', 'settings'], tabs = ['look', 'layout', 'keys', 'agents', 'models', 'computers', 'rules', 'usage', 'resources', 'privacy', 'project']
export const turn = () => one('.horizon .turn'), list = () => one('.side[aria-label=Tasks] .side-l')
const row = () => one('.side .nav.task.on')
/// What has to be known of the old screen, just before React takes it away.
const look = () => ({ v: last, row: row(), sent: !!one('.box.waits') })
let last = view(), was: ReturnType<typeof look> | null = null, at = -1e3, late: number | null = null
/// The sidebar is built again now and then. Its planet and its place in the list go on where they were.
let planet: HTMLElement | null = null, angle = '', scrolled = 0
const remember = () => { planet = turn(); angle = planet?.style.transform || angle; scrolled = list()?.scrollTop ?? scrolled }
function carryOn() {
  const t = turn(), l = list()
  // Without its slow turn for one frame, so it stands at once where it was.
  if (t && angle && t !== planet) { t.style.transition = 'none'; t.style.transform = angle; requestAnimationFrame(() => requestAnimationFrame(() => { t.style.transition = '' })) }
  if (l && scrolled && !l.scrollTop) l.scrollTop = scrolled
}

function enter(o: NonNullable<typeof was>) {
  const a = o.v, b = view(), quick = performance.now() - at < 250, ms = DUR.base
  at = performance.now(); late = null
  if (o.sent && b.at === 'chat') return arrived()
  end()
  // Quickly through ten chats: they just stand there, otherwise every one would flash.
  if (quick || !much()) return
  // What was there already comes in with its chat, and doesn't move on its own.
  for (const x of all('.dock > div:has(> .card), .dock > .strip, .size')) x.getAnimations().forEach((y) => y.finish())
  const task = 'task' in b ? b.task : null, title = one('.title-l')
  if (a.at === 'settings' && b.at === 'settings') {
    const d = Math.sign(tabs.indexOf(b.page) - tabs.indexOf(a.page)), tab = tabs.indexOf(a.page) < 2 && tabs.indexOf(b.page) < 2
    settle('.set-in', tab ? 8 * d : 0, tab ? 0 : 6 * d, ms)
    if (!tab) fade(title, ms)
  } else if (a.at === 'new' && b.at === 'new') {
    // Only the project changed, so the sun doesn't rise again. While an agent works it glows without end, and that can't be finished.
    one('.sky')?.getAnimations({ subtree: true }).forEach((x) => { if (x.effect?.getComputedTiming().endTime !== Infinity) x.finish() })
  } else if (task && 'task' in a) {
    if (a.task === task) return all('.body > *').forEach((x) => fade(x, ms))
    const A = world.tasks.get(a.task), B = world.tasks.get(task), to = row()
    // Without both of them in the sidebar, the newest is on top.
    late = to && o.row?.isConnected && to !== o.row ? (o.row.compareDocumentPosition(to) & Node.DOCUMENT_POSITION_FOLLOWING ? 6 : -6) : A && B && A.created < B.created ? -6 : 6
    if (one('.chat-mid:not(.loading), .review')) { settle('.chat-mid > .scroll, .review-m', 0, late, ms); late = null }
    all('.panel > :not(.grip), .review > .bar, .dock > :not(.box)').forEach((x) => fade(x, ms))
    fade(title, ms)
  } else {
    const d = Math.sign(pages.indexOf(b.at) - pages.indexOf(a.at)) * 8 * side()
    settle('.body > *', d, 0, ms); fade(title, ms)
    if (a.at === 'settings' || b.at === 'settings') all('.side > :not(.side-t, .side-l), .side-l > :not(.horizon)').forEach((x) => fade(x, ms))
    if (one('.chat-mid.loading')) late = 0
  }
}
/// The first message: the box glides down, and the sun goes on along the edge and comes up in the sidebar.
let glide: { x: number; y: number; at: number } | null = null
function sent(start: HTMLElement, body: HTMLElement) {
  end()
  start.style.width = body.clientWidth + 'px'
  if (!light?.travel(start, body)) leave(start, body, { opacity: 0 }, DUR.slow)
  behind(start)
  const from = one('.box', start)!.getBoundingClientRect(), to = one('.dock .box')!.getBoundingClientRect()
  glide = { x: from.left - to.left, y: from.top - to.top, at: performance.now() }
  down(one('.dock')!); fade(one('.chat-mid'), DUR.slow)
}

/// The old screen fades above the new chat and below the box.
const behind = (start: HTMLElement) => one('.chat')!.insertBefore(start, one('.dock'))
function down(dock: HTMLElement) {
  dock.style.cssText = 'position: relative; z-index: 3'
  const a = run(dock, {}, DUR.slow, {}, () => { dock.style.cssText = '' }), b = slide(dock, glide!.x, glide!.y, DUR.slow)
  for (const x of [a, b]) if (x) x.currentTime = performance.now() - glide!.at
}
/// The task is there. When that was fast, the box is still on its way and goes on.
function arrived() {
  if (glide && performance.now() - glide.at < DUR.slow) { down(one('.dock')!); for (const x of live.keys()) { const el = (x.effect as KeyframeEffect).target as HTMLElement; if (el.matches('.start.leaving')) behind(el) } }
  fade(one('.panel'), DUR.base, 0); fade(one('.title-l'), DUR.base)
  // Its planet wasn't there on the start screen.
  const h = one('.horizon > div')
  if (h && much() && !light?.rise(glide?.at ?? 0)) fade(h, DUR.slow, 0)
}

// ---------- the sidebar and the side panel

const MID = 'main :is(.chat-mid, .dock, .start-in, .sky > div)', LEFT = 'main :is(.title-l, .review-m, .set-in, .ov, .panel:not(.over))'
const aside = () => ({ side: one('.app > .side:not(.over, .scrim)'), panel: one('.panel:not(.over)') })
const places = () => new Map([...all(MID).map((el) => { const r = el.getBoundingClientRect(); return [el, r.left + r.width / 2] as const }), ...all(LEFT).map((el) => [el, el.getBoundingClientRect().left] as const)])
let open = { side: ui.side, panel: ui.panel }, before: (ReturnType<typeof aside> & { at: ReturnType<typeof places> }) | null = null
/// What comes in slides in from its side, and the rest glides along. What goes is gone at once and the rest glides into its place:
/// drawing it once more on its way out cost as much as the whole switch.
function toggled(o: NonNullable<typeof before>) {
  const now = aside(), to = places()
  for (const k of ['side', 'panel'] as const) { const b = now[k]; if (b && !o[k]) slide(b, (k === 'side' ? -1 : 1) * side() * b.offsetWidth, 0, DUR.base) }
  for (const [el, x] of to) { const w = o.at.get(el); if (w !== undefined && Math.abs(w - x) >= 1) slide(el, w - x, 0, DUR.base) }
}

// ---------- folding

/// What stands below a line, up to the part that scrolls, as far as it's in view.
/// Only in the chat and the panel: in the sidebar a row that glides gets the click meant for the one that comes in its place.
function below(b: HTMLElement, box: HTMLElement) {
  const out: HTMLElement[] = [], end = box.getBoundingClientRect().bottom
  for (let x: HTMLElement = b; x !== box; x = x.parentElement!) for (let s = x.nextElementSibling as HTMLElement | null; s; s = s.nextElementSibling as HTMLElement | null) {
    if (s.getBoundingClientRect().top > end) break
    out.push(s)
  }
  return out
}
const top = (el: HTMLElement) => el.getBoundingClientRect().top
let fold: { b: HTMLElement; box: HTMLElement; y: number; next: [HTMLElement, number][]; at: number } | null = null
function pressed(e: MouseEvent) {
  const b = (e.target as Element).closest?.<HTMLElement>('button[aria-expanded]:not([aria-haspopup])'), box = b?.closest<HTMLElement>('.scroll')
  fold = null
  if (!b || !box || !much() || b.closest('.leaving')) return
  end()
  fold = { b, box, y: top(b), next: below(b, box).map((el) => [el, top(el)]), at: performance.now() }
}
function folded(f: NonNullable<typeof fold>) {
  const now = below(f.b, f.box), was = new Map(f.next), up = f.y - top(f.b), kept = now.find((x) => was.has(x)), by = kept ? was.get(kept)! - top(kept) : 0
  const opens = f.b.ariaExpanded === 'true', fresh = now.filter((x) => !was.has(x))
  // What was opened can arrive later, such as the lines of a file.
  if (!by && !up && !fresh.length) return
  fold = null
  // Lines that come up from below the end of the chat aren't cut off there.
  const end = one('.size', f.box)
  if (end) { end.style.overflow = 'visible'; run(end, {}, DUR.base, {}, () => { end.style.overflow = '' }) }
  const near = (y: number) => Math.sign(y) * Math.min(Math.abs(y), 240)
  if (up) for (const x of f.box.children) slide(x, 0, near(up), DUR.base)
  for (const x of now) {
    const y = was.get(x)
    if (y !== undefined || !opens) slide(x, 0, near((y === undefined ? by : y - top(x)) - up), DUR.base)
    // Comes up when the lines below have mostly made room.
    else run(x, [{ opacity: 0 }, { opacity: 0, offset: 0.2 }, {}], DUR.base)
  }
}

// ---------- closing

const LAYER = '.menu, .pmt, [data-nested-dialog], .scrim, .toast, .sheet, .over'
/// Tabs and segmented controls whose chosen ground glides (motion.css).
const SLIDES = '.seg, .tabs, .pl-tabs'
const out: [string, () => Keyframe][] = [
  ['.menu, .pmt', () => ({ opacity: 0, transform: 'scale(.96)' })], ['.scrim, [data-nested-dialog]', () => ({ opacity: 0 })], ['.quote, .finder, .latest, .sh-add', () => ({ opacity: 0, transform: 'translateY(4px)' })], ['.toast', () => ({ opacity: 0, transform: 'translateY(8px)' })], ['.sheet', () => ({ opacity: 0, transform: 'translateY(24px)' })],
  ['.side.over', () => ({ opacity: 0, transform: `translateX(${-40 * side()}px)` })], ['.panel.over', () => ({ opacity: 0, transform: `translateX(${40 * side()}px)` })],
]
/// Keeps it exactly where it stood, but outside of what is measured: a chat keeps its length and its place, and nothing makes room.
export function stay(el: HTMLElement, into: HTMLElement, next: Node | null) {
  into.insertBefore(el, next?.parentNode === into ? next : null)
  const r = el.getBoundingClientRect()
  Object.assign(el.style, { position: 'absolute', boxSizing: 'border-box', margin: 0, top: 0, left: 0, width: r.width + 'px', height: r.height + 'px' })
  const at = el.getBoundingClientRect()
  Object.assign(el.style, { top: r.top - at.top + 'px', left: r.left - at.left + 'px' })
  return r
}
/// Rows of Settings and Plugins, and of the overview, that you add or take away one by one.
const ROWS = '.pl, .pl-card, .held, .allow, .cap, .rule, [data-account]'
/// Parents that got something new in the same change: then a row made way for another, such as to be edited.
const filled = new Set<Node>()
/// The line that folded just now, and how many parts went with it.
let shut: HTMLElement | null = null, parts = 0
function closed(el: HTMLElement, into: HTMLElement, next: Node | null) {
  // What folds in an answer closes like a curtain, just ahead of the lines that come up below it.
  if (shut && parts === 1 && into.contains(shut) && into.closest('.rows')) {
    const h = stay(el, into, next).height
    leave(el, into, { opacity: 0 }, OUT.ms, OUT.easing, el.nextSibling)
    if (much() > 1) run(el, [{ clipPath: `inset(0 0 ${Math.max(0, h - 240)}px)` }, { clipPath: `inset(0 0 ${h}px)` }], DUR.base, { fill: 'forwards' })
    return
  }
  if (el.matches('[data-line]')) return faded(el, into)
  // A waiting message that is cancelled. One that is sent stays the same element, and rows that only scroll out of view aren't seen.
  if (into.matches('.rows')) {
    if (went > 3 || !one('.waits', el)) return
    const v = into.closest('.scroll')!.getBoundingClientRect(), r = stay(el, into, next)
    // Marked as leaving, or taking it out again is seen as one more that went, and that never ends.
    if (r.bottom < v.top || r.top > v.bottom) { el.classList.add('leaving'); return el.remove() }
    el.removeAttribute('data-i')
    return leave(el, into, { opacity: 0, transform: 'translateY(6px)' }, OUT.ms, OUT.easing, el.nextSibling)
  }
  if (el.matches(ROWS)) {
    if (went > 3 || filled.has(into) || (el.dataset.key && one(`[data-key="${CSS.escape(el.dataset.key)}"]`))) return
    if (el.matches('.pl-card')) { stay(el, into, next); return leave(el, into, { opacity: 0, transform: 'scale(.98)' }, OUT.ms, OUT.easing, el.nextSibling) }
    // The rows below come up while it fades.
    leave(el, into, {}, OUT.ms, OUT.easing, next)
    const c = getComputedStyle(el)
    el.style.overflow = 'hidden'
    if (much() > 1) run(el, [{ height: c.height, paddingBlock: c.paddingBlock, marginBlock: c.marginBlock }, { opacity: 0, height: 0, minHeight: 0, paddingBlock: 0, marginBlock: 0 }], OUT.ms, { easing: OUT.easing, fill: 'forwards' })
    return
  }
  if (el.dataset.row && into.closest('.ov')) {
    // The overview lets its rows glide by itself. One that only moved to another part isn't gone.
    if (went > 3 || one(`[data-row="${CSS.escape(el.dataset.row)}"]`)) return
    el.removeAttribute('data-row'); stay(el, into, next)
    return leave(el, into, { opacity: 0, transform: `translateX(${-8 * side()}px)` }, DUR.quick, OUT.easing, el.nextSibling)
  }
  if (into.matches('.box, .box > .chips')) {
    if (el.matches('.chips, .qcs, .box-n')) { Object.assign(el.style, { position: 'absolute', left: 0, right: 0, bottom: '100%' }); return leave(el, into, { opacity: 0, transform: 'translateY(-4px)' }, OUT.ms, OUT.easing) }
    // Its neighbours close up while it fades. What takes the place of "Adding a file" stands there at once.
    if (el.matches('.chip') && !filled.has(into)) { leave(el, into, {}, OUT.ms, OUT.easing, next); el.style.overflow = 'hidden'; if (much() > 1) run(el, [{ width: el.offsetWidth + 'px' }, { opacity: 0, width: 0, marginRight: '-' + getComputedStyle(into).columnGap }], OUT.ms, { easing: OUT.easing, fill: 'forwards' }) }
    return
  }
  // The list of / and @ lies above the box, so it may go in its own time.
  if (performance.now() - typed < 100 && !el.matches('.pmt')) return
  if (into.matches('.dock')) {
    // The room for a card is gone already, so it leaves from above what took its place. A next card comes up by itself.
    if (!(el.matches('.strip') || one(':scope > .card', el)) || one(':scope > .strip, :scope > div > .card', into)) return
    const box = one(':scope > .box', into)?.getBoundingClientRect(), chat = into.parentElement!.getBoundingClientRect()
    if (!box) return
    Object.assign(el.style, { position: 'absolute', left: box.left - chat.left + 'px', width: box.width + 'px', bottom: chat.bottom - box.top + 'px' })
    return leave(el, into, { opacity: 0, transform: 'translateY(10px)' }, OUT.ms, OUT.easing)
  }
  const how = out.find(([q]) => el.matches(q))
  // The next words take the place of the ones before.
  if (!how || (said && el.matches('.toast'))) return
  leave(el, into, how[1](), OUT.ms, OUT.easing, el.matches('.toast') ? next : null)
  if (much() > 1) run(one(':scope > :is(.dialog, .menu)', el), { transform: 'scale(.96)' }, OUT.ms, { fill: 'forwards', easing: OUT.easing })
}

// ---------- the sidebar's new rows and a task that is done

/// A line that went fades where it stood. Not when more than three go at once, such as when a project folds: the lines below glide
/// over them. And not when it was out of view.
let went = 0, said = false
function faded(el: HTMLElement, into: HTMLElement) {
  const l = list(), y = lines.get(el), like = into.querySelector<HTMLElement>('[data-line]')
  if (!l || l !== lined || y === undefined || !like || went > 3) return
  // A chat that waited became the real one: its row stands there already, so the old one would be the same chat twice.
  if (early.was.has(one('[data-key]', el)?.dataset.key ?? '')) return
  const top = y - l.scrollTop, from = l.offsetTop
  if (top < from || top > from + l.clientHeight) return
  for (const k of ['data-line', 'data-new']) el.removeAttribute(k)
  Object.assign(el.style, { position: 'absolute', top: top + 'px', left: like.offsetLeft + 'px', width: like.offsetWidth + 'px' })
  leave(el, into, { opacity: 0, transform: `translateX(${-8 * side()}px)` }, DUR.quick, OUT.easing)
}
/// New lines in the sidebar fade in where they belong (style.css), and the lines that make room for them, or move up after one
/// went, glide to their new place instead of jumping. Where each line stood after the last change is kept for that. offsetTop
/// doesn't change when the list scrolls, and a line that only scrolled into view has no old place.
/// Another width or text size moves every line, and that is no reason to glide, so then the places are only written down again.
let lines = new WeakMap<Element, number>(), lined: Element | null = null, sized = ''
function sideMoved() {
  const l = list(), size = `${l?.clientWidth} ${l?.querySelector<HTMLElement>('[data-line=task]')?.offsetHeight}`, fresh = l !== lined || size !== sized
  lined = l; sized = size
  if (!l) return
  const now = new Map<HTMLElement, number>(), v = l.getBoundingClientRect()
  for (const r of l.querySelectorAll<HTMLElement>('[data-line]')) now.set(r, r.offsetTop)
  if (much() > 1 && !fresh) for (const [r, y] of now) {
    const was = lines.get(r)
    if (was === undefined || Math.abs(was - y) < 1 || Math.abs(was - y) > 600) continue
    const b = r.getBoundingClientRect()
    if (Math.max(b.bottom, b.bottom + was - y) > v.top && Math.min(b.top, b.top + was - y) < v.bottom) {
      // A line that is still on its way goes on from where it is seen now.
      let on = 0
      if (r.getAnimations().length) { on = new DOMMatrix(getComputedStyle(r).transform).f; end((a) => (a.effect as KeyframeEffect).target === r) }
      slide(r, 0, was - y + on, DUR.base)
    }
  }
  lines = new WeakMap(now)
}
/// A task is done or ready: its new mark comes up with a small pop, so you see it without reading. A failure or a question only
/// changes its mark; the colour says enough. The signs are those of Mark in kit.tsx (data-s). When many end at once, such as
/// after the computer woke up, only the first few that can be seen pop.
const DONE = '.side-l, .ov', GOOD = ['ready', 'idle', 'done', 'merged']
let popped = 0
function settled(mark: Element) {
  if (much() < 2 || popped >= 3 || !GOOD.includes((mark as HTMLElement).dataset?.s ?? '') || !mark.closest(DONE) || mark.closest('.leaving')) return
  const r = mark.getBoundingClientRect()
  if (!r.width || r.bottom < 0 || r.top > innerHeight) return
  popped++
  run(mark, [{ opacity: 0.4, transform: 'scale(.6)' }, { opacity: 1, transform: 'scale(1.06)', offset: 0.6 }, { transform: 'none' }], DUR.slow)
}
const working = (n: Node) => n instanceof Element && n.getAttribute('data-s') === 'work'

// ---------- the planet

/// While an agent works, the sun of the planet glows a little brighter and back, slowly (motion.css). One small layer that the
/// graphics card fades, nothing else is drawn again. When nothing works it stands still, also in a hidden window, on the battery
/// and with less motion.
let looked = false
/// A sun that is scrolled away or covered stands still too, so the graphics card does nothing for it.
const seen = new IntersectionObserver((all) => { for (const e of all) (e.target as HTMLElement).style.animationPlayState = e.isIntersecting ? '' : 'paused' })
function alive() {
  if (looked) return
  looked = true
  requestAnimationFrame(() => {
    looked = false
    let on = !document.hidden && battery.on !== true && much() > 1
    if (on) { on = false; for (const t of world.tasks.values()) if (busy(t)) { on = true; break } }
    if (on !== root.hasAttribute('data-alive')) root.toggleAttribute('data-alive', on)
    if (on) for (const s of document.querySelectorAll('.sun')) seen.observe(s)
    else seen.disconnect()
  })
}

/// Motion was turned off, here or in the settings of the computer. What was on its way stands in its place at once, also what the
/// chat, the lights and the overview move themselves. Styles that move by themselves already listen to the same switch.
function calmed() {
  if (much() < 2) {
    end()
    for (const a of document.getAnimations()) if (!(a instanceof CSSAnimation || a instanceof CSSTransition)) try { a.finish() } catch { a.cancel() }
  }
  alive()
}

// ---------- theme and colour

/// A whole copy of the window in the old colours costs as much again as the change itself. So for a theme the old ground
/// lies over everything as a thin veil that clears; for a colour only the drawings that carry it are copied.
/// The sidebar going to the other side clears the same way.
let skin = '', colours: [string, string][] = [], turned = -1e3
const skinNow = () => `${root.dataset.theme} ${settings.accent} ${settings.sidebar}`
const read = () => { colours = [...root.computedStyleMap()].flatMap(([k, v]) => (k.startsWith('--') ? [[k, [...v].join('')] as [string, string]] : [])) }
function recolour() {
  const now = skinNow(), old = skin
  if (now === old) return
  const quick = performance.now() - turned < 350
  skin = now; turned = performance.now()
  if (colours.length && much() && !quick) {
    end()
    const el = document.createElement('div')
    el.className = 'old'; el.dataset.theme = old.split(' ')[0]
    for (const [k, v] of colours) el.style.setProperty(k, v)
    const [theme, , place] = old.split(' '), [theme2, , place2] = now.split(' ')
    if (theme !== theme2 || place !== place2) { el.classList.add('veil'); leave(el, document.body, { opacity: 0 }, DUR.base) }
    else {
      for (const x of all('.horizon, .sky, .side-t > svg:first-child')) {
        const r = x.getBoundingClientRect()
        if (r.bottom < 0 || r.top > innerHeight || !r.width) continue
        const c = x.cloneNode(true) as HTMLElement
        // The colours of a drawing are found by name, and the first one with that name counts.
        for (const y of c.querySelectorAll('[id]')) y.id = 'old-' + y.id
        for (const y of c.querySelectorAll('[fill^=url], [stroke^=url], [mask], [clip-path], [filter]')) for (const k of ['fill', 'stroke', 'mask', 'clip-path', 'filter']) { const v = y.getAttribute(k); if (v) y.setAttribute(k, v.replace('url(#', 'url(#old-')) }
        Object.assign(c.style, { position: 'fixed', left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px', margin: 0 })
        el.append(c)
      }
      if (el.children.length) leave(el, document.body, { opacity: 0 }, DUR.base)
    }
  }
  setTimeout(() => { if (skinNow() === now) read() }, 320)
}

// ---------- watching

const el = (n: Node): n is HTMLElement => n instanceof HTMLElement
/// Runs after React has changed the page and before the screen is drawn.
function changed(records: MutationRecord[]) {
  const o = was, t = before
  was = before = null
  if (o) { carryOn(); enter(o) }
  if (t) { carryOn(); if (much() > 1) toggled(t) }
  // Without motion the old places of the sidebar would get old, so they are forgotten.
  if (!much()) { lined = null; return }
  shut = fold && performance.now() - fold.at < 1000 && fold.b.isConnected && fold.b.ariaExpanded === 'false' ? fold.b : null; parts = 0
  if (shut) for (const r of records) if (r.target.contains(shut)) for (const n of r.removedNodes) if (el(n) && !n.isConnected && !n.matches('.leaving')) parts++
  if (fold) { if (performance.now() - fold.at > 1000 || !fold.b.isConnected) fold = null; else folded(fold) }
  let from: HTMLElement | null = null, to: HTMLElement | null = null, moved = false
  const turned = new Set<Node>(), added: [Node, Element][] = []
  popped = went = 0; said = false; filled.clear()
  const fresh: HTMLElement[] = []
  for (const r of records) {
    for (const n of r.removedNodes) if (el(n) && n.matches(`[data-line], .row, [data-row], ${ROWS}`)) went++
    for (const n of r.addedNodes) if (el(n) && !n.matches('.leaving')) {
      if (n.matches('.toast')) said = true
      filled.add(r.target)
      // Those of Plugins and the overview come in by themselves.
      if (n.matches(ROWS) && !n.matches('.pl, .pl-card')) fresh.push(n)
    }
  }
  if (fresh.length < 4) for (const x of fresh) run(x, [{ opacity: 0, transform: much() > 1 ? 'translateY(-4px)' : 'none' }, {}], DUR.base)
  // A new sun, such as on the first screen, is watched too.
  if (root.hasAttribute('data-alive') && records.some((r) => [...r.addedNodes].some((n) => n instanceof Element && (n.matches('.sun') || !!n.querySelector('.sun'))))) alive()
  if (records.some((r) => [...r.addedNodes].some((n) => el(n) && n.matches(LAYER) && !n.matches('.leaving, .toast')))) gone()
  for (const r of records) {
    const p = r.target as HTMLElement
    if (r.type === 'characterData' || r.attributeName === 'aria-valuetext') continue
    if (r.type === 'attributes') {
      if (r.attributeName === 'data-s') { if (r.oldValue === 'work' && !working(p)) settled(p) }
      else if (p.parentElement?.matches(SLIDES)) { if (p.getAttribute(r.attributeName!) === 'true') to = p; else from = p }
      continue
    }
    for (const n of r.removedNodes) if (el(n) && n.matches('.start:not(.leaving)') && one('.box.waits')) sent(n, p); else if (el(n) && !n.isConnected && !n.classList.contains('leaving')) {
      // Some windows have a root of their own, which goes before React has emptied it. So a copy of the window fades.
      const own = p === document.body && one(':scope > .scrim', n)
      if (own) closed(own.cloneNode(true) as HTMLElement, p, null); else if (p.isConnected) closed(n, p, r.nextSibling)
    }
    // A chat that had to be read first comes in when it's there.
    if (late !== null) for (const n of r.addedNodes) if (el(n) && n.matches('.chat-mid:not(.loading)')) { settle('.chat-mid > .scroll', 0, late, DUR.base); late = null; break }
    if (p.closest('.side-l')) {
      moved = true
      if ([...r.removedNodes].some(working)) turned.add(p)
      for (const n of r.addedNodes) if (n instanceof Element) added.push([p, n])
    }
  }
  // A mark that isn't drawn the same way takes the place of the one that turned.
  for (const [p, n] of added) if (turned.has(p) && !working(n)) settled(n)
  if (much() > 1) light?.changed(records)
  // A sidebar that is new, or built again, only has its places written down.
  if (moved || list() !== lined) sideMoved()
  // The ground of the chosen tab glides from the one before.
  if (from && to && from.parentElement === to.parentElement && much() > 1) run(to, [{ transform: `translateX(${from.offsetLeft - to.offsetLeft}px) scaleX(${from.offsetWidth / to.offsetWidth})` }, { transform: 'none' }], DUR.base, { pseudoElement: '::before' })
}

export function beginMotion() {
  skin = skinNow(); setTimeout(read, 1000)
  // React draws in the same task. After that, what was known of the old screen is worth nothing.
  sView.sub(() => { if (!was) { remember(); was = look(); setTimeout(() => { was = null }) } last = view() })
  sUi.sub(() => {
    recolour()
    if (open.side === ui.side && open.panel === ui.panel) return
    open = { side: ui.side, panel: ui.panel }
    if (before) return
    end(); remember()
    before = { ...aside(), at: places() }
    setTimeout(() => { before = null })
  })
  sSettings.sub(recolour)
  document.addEventListener('click', pressed, true)
  for (const e of ['keydown', 'input']) document.addEventListener(e, typing, true)
  document.addEventListener('visibilitychange', () => { if (document.hidden) { end(); root.removeAttribute('data-alive') } else alive() })
  sAny.sub(alive); battery.s.sub(alive); reduce.addEventListener('change', calmed)
  // An agent can work already, and then no change may come for a while.
  alive()
  new MutationObserver(calmed).observe(root, { attributes: true, attributeFilter: ['data-motion'] })
  // Not needed for the first picture, so it comes in a file of its own a moment later.
  requestIdleCallback(() => void import('./light').then((m) => { m.beginLight(); light = m }), { timeout: 1500 })
  new MutationObserver(changed).observe(document.body, { childList: true, subtree: true, characterData: true, characterDataOldValue: true, attributes: true, attributeOldValue: true, attributeFilter: ['aria-selected', 'aria-checked', 'aria-valuetext', 'data-s'] })
}
