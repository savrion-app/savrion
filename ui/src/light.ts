import { needsYou, sAny, sWorld, world } from './store'
import { EASE, view } from './ui'
import { end, leave, much, one, run, side, turn } from './motion'
import './light.css'

/// What moves after the first paint and doesn't have to be there for it: the light of the planet (a shooting star after a merge,
/// a sunrise when nothing needs you, following the mouse, the trip of the sun after the first message), sparks at Max and numbers
/// that roll. motion.ts loads it when the window is idle and calls it from there.

const root = document.documentElement, reduce = matchMedia('(prefers-reduced-motion: reduce)')
const all = (q: string) => [...document.querySelectorAll<HTMLElement>(q)]
const el = (n: Node): n is HTMLElement => n instanceof HTMLElement

// ---------- the light of the planet

/// Little things that light up on their own, apart from what you do. A switch of page doesn't end them; a hidden window does.
const lights = new Set<Animation>()
function glow(el: HTMLElement, f: Keyframe[], ms: number, o: KeyframeAnimationOptions = {}, tidy = () => {}) {
  const a = el.animate(f, { duration: ms, easing: EASE, ...o })
  lights.add(a)
  const done = () => { lights.delete(a); tidy() }
  a.onfinish = done; a.oncancel = done
  return a
}
const dim = () => { for (const a of [...lights]) a.cancel() }
/// A piece of light in `box`, for the eye only. It is gone when its movement ends.
function spot(box: HTMLElement, cls: string) { const i = document.createElement('i'); i.className = cls; i.setAttribute('aria-hidden', 'true'); box.append(i); return i }
/// Where the sun of a planet stands, in the box it lies in: the middle of its brightest light, turned as its planet is turned now.
function sunOf(planet: HTMLElement, box: HTMLElement) {
  const g = planet.querySelector('radialGradient'), t = one('.turn', planet), r = planet.getBoundingClientRect(), b = box.getBoundingClientRect()
  if (!g || !t || !r.width || !planet.offsetWidth) return null
  const cs = getComputedStyle(t), [ox, oy] = cs.transformOrigin.split(' ').map(parseFloat)
  const p = new DOMMatrix(cs.transform).transformPoint({ x: +g.getAttribute('cx')! - ox, y: +g.getAttribute('cy')! - oy })
  // With the sidebar on the right its planet is drawn the other way round, so its sun is counted from the other edge.
  const flip = parseFloat(getComputedStyle(planet).scale) < 0, w = (p.x + ox) * (r.width / planet.offsetWidth)
  return { x: (flip ? r.right - w : r.left + w) - b.left, y: r.top - b.top + (p.y + oy) * (r.height / planet.offsetHeight), w: b.width, h: b.height }
}
/// The planet in view that something should happen on: the sidebar's, or else the big one of the page. `page`: the other way round.
function horizon(page = false): [HTMLElement, HTMLElement] | null {
  const shown = (x: HTMLElement | null) => { const r = x?.getBoundingClientRect(); return !!r && r.width > 0 && r.height > 0 && r.bottom > 0 && r.top < innerHeight }
  const qs = ['.side:not(.leaving) .horizon', 'main .sky:not(.leaving)']
  for (const q of page ? qs.reverse() : qs) {
    const box = one(q), planet = box && one(':scope > div > .planet', box)
    if (box && planet && shown(planet) && shown(box) && getComputedStyle(box).visibility !== 'hidden') return [box, planet]
  }
  return null
}
/// After React has drawn what changed, unless the window is hidden by then.
function soon(f: () => void) { const at = performance.now(); requestAnimationFrame(() => requestAnimationFrame(() => { if (performance.now() - at < 1000 && much() > 1) f() })) }

/// A merge sends one shooting star over the horizon, from the side of the chat down towards the edge.
function star() {
  const h = horizon(), s = h && sunOf(h[1], h[0])
  if (!h || !s) return
  // In the sky above the edge, as far as there is room: in a short sidebar the sun stands close to the top.
  // With the sidebar on the right the chat is on the left, so everything goes the other way.
  const d = side(), big = h[0].matches('.sky'), up = Math.min(big ? 150 : 84, s.y * 0.62), x0 = d > 0 ? Math.min(s.x + (big ? 220 : 80), s.w - 16) : Math.max(s.x - (big ? 220 : 80), 16), y0 = s.y - up
  const x1 = s.x - d * (big ? 90 : 100), y1 = s.y - up * 0.3, a = Math.atan2(y1 - y0, (x0 - x1) * d), el = spot(h[0], 'shoot')
  const at = (k: number, sx: number) => `translate(${x0 + (x1 - x0) * k}px, ${y0 + (y1 - y0) * k}px) scale(${d}, 1) rotate(${-a}rad) scaleX(${sx})`
  glow(el, [{ transform: at(0, 0.2), opacity: 0 }, { transform: at(0.25, 1), opacity: 1, offset: 0.25 }, { transform: at(0.75, 0.8), opacity: 0.9, offset: 0.75 }, { transform: at(1, 0.3), opacity: 0 }],
    1100, { easing: 'cubic-bezier(.3, .2, .6, 1)' }, () => el.remove())
}
/// Nothing needs you any more: the horizon lights up once, like a sunrise.
function sunrise() {
  // On the overview the planet of "Nothing needs you" has just come up: that is where it happens.
  const h = horizon(true), s = h && sunOf(h[1], h[0])
  if (!h || !s) return
  const big = h[0].matches('.sky'), w = big ? 980 : 320, ht = big ? 300 : 150, el = spot(h[0], 'flare')
  Object.assign(el.style, { width: w + 'px', height: ht + 'px', left: s.x - w / 2 + 'px', top: s.y - ht / 2 + 'px' })
  glow(el, [{ transform: 'translateY(22%) scale(.7, .5)', opacity: 0 }, { transform: 'none', opacity: 1, offset: 0.4 }, { transform: 'translateY(-4%) scale(1.06, 1)', opacity: 0 }], 1900, { easing: 'cubic-bezier(.3, .1, .3, 1)' }, () => el.remove())
}
/// What changed in the tasks: a merge, or the last one that needed you.
let states = new Map<string, string>(), needs = -1
function tasksChanged() {
  let merged = false, n = 0
  for (const t of world.tasks.values()) {
    const was = states.get(t.id)
    if (was && was !== 'merged' && t.state === 'merged' && !t.deleted) merged = true
    if (needsYou(t)) n++
  }
  states = new Map([...world.tasks.values()].map((t) => [t.id, t.state]))
  if (merged) soon(star)
  if (needs > 0 && !n) soon(sunrise)
  needs = world.ready ? n : -1
}

/// On the start screen the light of the planet follows your mouse a little, slowly. Turning the planet moves its sun along the edge.
let follow = 0, mx = 0
function pointed(e: PointerEvent) {
  mx = e.clientX
  if (follow || e.pointerType === 'touch' || (view().at !== 'new' && world.projects.size)) return
  follow = requestAnimationFrame(() => {
    follow = 0
    const t = one('main :is(.start, .first):not(.leaving) > .sky .turn')
    if (!t || much() < 2) return
    const r = t.closest('.sky')!.getBoundingClientRect(), k = Math.max(-1, Math.min(1, (mx - r.left - r.width / 2) / (r.width / 2 || 1)))
    const deg = (Math.round(k * 2.4 * 20) / 20).toFixed(2) + 'deg'
    if (t.style.rotate !== deg) t.style.rotate = deg
  })
}

// ---------- the effort slider

/// Max throws a few sparks from the knob, when it gets there.
function sparks(bar: HTMLElement) {
  const at = parseFloat(bar.style.getPropertyValue('--at')) || 0, x = 15 + (bar.clientWidth - 30) * at
  for (let i = 0; i < 8; i++) {
    // Up and away from the end of the bar, never down over the names of the steps.
    const el = spot(bar, 'spark'), a = (-172 + i * 25 + ((i * 37) % 9)) * Math.PI / 180, d = 26 + ((i * 5) % 3) * 5, p = (r: number) => `translate(${x + Math.cos(a) * r}px, ${15 + Math.sin(a) * r}px)`
    glow(el, [{ transform: p(12) + ' scale(1.2)', opacity: 1 }, { opacity: 1, offset: 0.35 }, { transform: p(d) + ' scale(.4)', opacity: 0 }],
      480 + (i % 3) * 70, { delay: 140, easing: 'cubic-bezier(.15, .7, .3, 1)', fill: 'backwards' }, () => el.remove())
  }
}

// ---------- numbers

/// Where a number counts something. Elsewhere `data-roll` asks for the same.
const COUNT = '.ov-h > em, .ov-fold em, .ov-count, .mring .ring > b, .nav.use small, [data-roll]'
const num = (s: string) => { const m = /\d[\d,]*(?:\.\d+)?/.exec(s); return m ? +m[0].replace(/,/g, '') : NaN }
/// The number rolls up or down: the old one goes, the new one comes from the other side. Its letters stay where they are for the layout.
function roll(el: HTMLElement, was: string) {
  const now = el.textContent ?? '', a = num(was), b = num(now)
  if (isNaN(a) || isNaN(b) || a === b || !el.isConnected) return
  end((x) => (x.effect as KeyframeEffect).target === el)
  const d = b > a ? 1 : -1
  el.dataset.was = was; el.dataset.now = now; el.classList.add('rolling')
  // Both end together and leave nothing behind: a movement whose pseudo-element is gone would never finish, and never let the window rest.
  let both: (Animation | undefined)[] = []
  const tidy = () => { el.classList.remove('rolling'); delete el.dataset.was; delete el.dataset.now; for (const x of both) x?.cancel(); both = [] }
  both = [run(el, [{ transform: `translateY(${0.8 * d}em)`, opacity: 0 }, { transform: 'none', opacity: 1 }], 220, { pseudoElement: '::before', fill: 'forwards' }),
    run(el, [{}, { transform: `translateY(${-0.8 * d}em)`, opacity: 0 }], 220, { pseudoElement: '::after', fill: 'forwards' }, tidy)]
}

// ---------- the first message

/// The sky of the start screen stays a little longer than its words, while the sun goes on along the edge towards the sidebar.
export function travel(start: HTMLElement, body: HTMLElement) {
  const t = much() > 1 ? one('.sky .turn', start) : null
  if (!t) return false
  const from = getComputedStyle(t).transform
  leave(start, body, [{ opacity: 1 }, { opacity: 1, offset: 0.65 }, { opacity: 0 }], 560); run(one('.start-in', start), { opacity: 0 }, 340, { fill: 'forwards' })
  run(t, [{ transform: from }, { transform: `rotate(${-24 * side()}deg)` }], 560, { easing: 'cubic-bezier(.35, 0, .75, .6)', fill: 'forwards' })
  return true
}
/// ... and comes up in the sidebar, from the side of the chat. A sidebar on the right draws its planet the other way round, and so its turn too.
export function rise(began: number) {
  const h = one('.horizon > div'), t = turn()
  if (!h || !t || much() < 2) return false
  const delay = Math.max(0, 180 - (performance.now() - began))
  run(h, [{ opacity: 0 }, {}], 420, { delay, fill: 'backwards' })
  run(t, [{ transform: 'rotate(26deg)' }, {}], 560, { delay, fill: 'backwards', easing: 'cubic-bezier(.15, .6, .25, 1)' })
  return true
}

// ---------- watching

/// What React changed, after motion.ts saw it: numbers that changed, and the effort slider reaching Max.
export function changed(records: MutationRecord[]) {
  const counts = new Map<HTMLElement, string>(), lost = new Map<Node, string>()
  for (const r of records) {
    const p = r.target as HTMLElement
    if (r.type === 'characterData') {
      const c = p.parentElement
      if (c?.matches(COUNT) && !counts.has(c)) counts.set(c, [...c.childNodes].map((x) => (x === p ? r.oldValue : x.textContent)).join(''))
    } else if (r.type === 'attributes') { if (r.attributeName === 'aria-valuetext' && p.matches('.bar[role=slider]') && p.ariaValueText === 'Max' && r.oldValue !== 'Max') sparks(p) }
    else {
      // A number that comes as a new element, with a key of its own. Gone from the page, it no longer matches what stood around it.
      for (const n of r.removedNodes) if (el(n) && !n.childElementCount && !lost.has(p)) lost.set(p, n.textContent ?? '')
      for (const n of r.addedNodes) if (el(n) && n.matches(COUNT) && lost.has(p)) counts.set(n, lost.get(p)!)
    }
  }
  for (const [c, was] of counts) roll(c, was)
}

export function beginLight() {
  document.addEventListener('visibilitychange', () => { if (document.hidden) dim() })
  sAny.sub(tasksChanged); sWorld.sub(tasksChanged); tasksChanged()
  document.addEventListener('pointermove', pointed, { passive: true })
  // Whatever still shines stops at once when you turn motion off.
  new MutationObserver(() => { if (!much()) { dim(); for (const t of all('.sky .turn[style*=rotate]')) t.style.rotate = '' } }).observe(root, { attributes: true, attributeFilter: ['data-motion'] })
  reduce.addEventListener('change', () => { if (reduce.matches) dim() })
}
