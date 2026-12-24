// How the chat keeps its place at the end, and how it moves there.
import type { Row } from './rows'
import { calm, DUR, EASE } from './ui'

const MS = DUR.base
/// Taken off once it is done, for the memory of the page (motion.ts, `run`): while an agent writes, every new line is one more.
const off = (a: Animation) => { if (a.playState === 'finished') a.cancel() }
/// Only you let go of the end. The browser also moves a page by itself, for example when it became shorter, and then the chat stays.
/// `up`: whether you are moving the page upwards, or by hand, right now.
export function hands(b: HTMLElement) {
  let until = 0, held = false, roll = false
  const now = (ms = 700) => { until = Math.max(until, performance.now() + ms) }
  const wheel = (e: WheelEvent) => { if (!e.ctrlKey && e.deltaY < 0) now() }
  // A finger, the scrollbar, selecting past the edge, and the middle button that keeps rolling until the next click.
  const down = (e: PointerEvent) => { if (roll) { roll = false; now(); return } held = true; roll = e.button === 1; now() }
  const lift = () => { if (held) { held = false; now() } }
  const key = (e: KeyboardEvent) => { if (['ArrowUp', 'PageUp', 'Home', 'ArrowDown', 'PageDown', 'End', ' ', 'Tab'].includes(e.key) && b.contains(e.target as Node)) now() }
  const focus = (e: FocusEvent) => { if (e.relatedTarget) now() }
  b.addEventListener('wheel', wheel, { passive: true }); b.addEventListener('pointerdown', down); b.addEventListener('touchmove', () => now(1500), { passive: true }); b.addEventListener('focusin', focus)
  addEventListener('pointerup', lift); addEventListener('pointercancel', lift); addEventListener('blur', lift); addEventListener('keydown', key, true)
  return { up: () => held || roll || performance.now() < until, off: () => { removeEventListener('pointerup', lift); removeEventListener('pointercancel', lift); removeEventListener('blur', lift); removeEventListener('keydown', key, true) } }
}

type Spot = { y: number; h: number }
/// What was in view moves smoothly to its new place. New rows come up from below, and what folds closes from above, so the last row stays at the end.
export class Glide {
  private was = new Map<string, Spot>(); private me: string | null = null; private wide = 0; private tall = 0
  private runs = new Map<Element, { a: Animation; d: number }>(); private flowing = new Set<Animation>()
  /// How far something still is from its place, when it was on its way already.
  private rest(e: Element) { const r = this.runs.get(e); if (!r) return 0; const p = r.a.playState === 'finished' ? 1 : r.a.effect?.getComputedTiming().progress ?? 1; return r.d * (1 - p) }
  private go(e: HTMLElement, d: number) {
    const all = d + this.rest(e); this.runs.get(e)?.a.cancel(); this.runs.delete(e)
    if (Math.abs(all) < 1) return
    // Added to where it stands, so that the length of the page doesn't change.
    const a = e.animate([{ transform: `translateY(${all}px)` }, { transform: 'translateY(0px)' }], { duration: MS, easing: EASE, composite: 'add' })
    this.runs.set(e, { a, d: all }); a.onfinish = () => { if (this.runs.get(e)?.a === a) this.runs.delete(e); off(a) }
  }
  /// Lines that flow end by themselves within a moment, also when you send something; only another size of the window ends them.
  stop(all = false) { for (const r of this.runs.values()) r.a.cancel(); this.runs.clear(); if (all) { for (const a of this.flowing) a.cancel(); this.flowing.clear() } }
  /// A line that an agent writes: added on top of what still moves, so the curve never starts again and the words flow.
  private flow(e: HTMLElement, d: number) {
    const a = e.animate([{ transform: `translateY(${d}px)` }, { transform: 'translateY(0px)' }], { duration: MS, easing: EASE, composite: 'add' })
    this.flowing.add(a); a.oncancel = () => this.flowing.delete(a); a.onfinish = () => { this.flowing.delete(a); off(a) }
  }
  /// After everything stands in its new place. `spot`: the top and height of a row in the view. `from`: how far it was from the end, for a jump to it.
  done(win: HTMLElement, rows: Row[], first: number, last: number, spot: (i: number) => Spot, stick: boolean, from = 0) {
    const was = this.was, now = new Map<string, Spot>(), size = innerWidth !== this.wide || innerHeight !== this.tall; this.wide = innerWidth; this.tall = innerHeight
    const own = rows.findLastIndex((r) => r.k === 'me'), keys = new Set<string>()
    for (let i = first; i < last; i++) { now.set(rows[i].key, spot(i)); keys.add(rows[i].key) }
    const old = (i: number) => was.get(rows[i].key) ?? (i === own && this.me !== null && !rows.some((r) => r.key === this.me) ? was.get(this.me) : undefined)
    this.was = now; this.me = rows[own]?.key ?? null
    if (!stick || calm() || size || !was.size) { if (!stick || size) this.stop(true); return }
    // Your own message, new or grown by what you can do about it, stands in its place at once, right above the box:
    // gliding up from below would put it under the box for a moment, with its buttons where the box is.
    const end = last - 1, mine = rows[end]?.k === 'me' && end === own ? now.get(rows[end].key) : undefined, before = mine && old(end)
    if (mine && (!before || Math.abs(before.h - mine.h) > 1)) {
      this.stop()
      // A new one settles gently into the place it already has: it starts almost there and almost seen.
      const b = before ? null : win.querySelector(`:scope > [data-i="${end}"] .bubble`), a = b?.animate([{ opacity: 0.4, transform: 'translateY(6px) scale(.98)' }, { opacity: 1, transform: 'none' }], { duration: DUR.base, easing: EASE })
      if (a) a.onfinish = () => off(a)
      return
    }
    if (from > 1) { this.stop(); this.go(win, Math.min(from, 480)); return }
    // The last row that was there before says how far everything moved.
    let all = 0, at = last - 1
    for (; at >= first; at--) { const o = old(at); if (!o) continue; const n = now.get(rows[at].key)!; all = n.h < o.h - 24 ? o.y + o.h - n.y - n.h : o.y - n.y; break }
    if (at < first) return
    // One line takes its place at once: it would only move what you are about to click, such as Undo. Words that an agent
    // writes now are the exception: every new line glides up, so the answer flows instead of jumping line by line.
    // Only ever up from below: a hole under the last row would look as if the chat let go of its end.
    // The same when the chat got shorter because something below it grew.
    let low = last - 1
    for (let r = rows[low]; low > first && r.k === 'me' && r.waits; r = rows[low]) low--
    const tail = rows[low], flows = tail?.k === 'say' && tail.live, up = low < last - 1 && flows ? (old(low)?.y ?? 0) - (now.get(tail.key)?.y ?? 0) : 0
    const line = all > 0 && all <= 40 && !flows ? all : 0
    if (all > 40 && all < 900) this.go(win, all)
    else if (flows && all > 0.5 && all <= 40) this.flow(win, all)
    for (const e of win.children as HTMLCollectionOf<HTMLElement>) {
      const i = +(e.dataset.i ?? -1); if (i < first) continue
      // With messages of yours waiting under it only the answer flows, and they stay where they are.
      if (up > 0.5 && up <= 40 && i <= low) { this.flow(e, up); continue }
      // A row that was still on its way is the last one now, because what stood below it folded into it: it stands at the end at once.
      if (i >= at) { this.runs.get(e)?.a.cancel(); this.runs.delete(e); continue }
      const o = old(i), n = now.get(rows[i].key); if (!o || !n) continue
      // Only what stands above something that folded. What moves up makes room at once. When all of it moved up a line at once,
      // this doesn't go up with it first: it glides down from where you saw it.
      const d = o.y + o.h - n.y - n.h - all + line
      if (d < -24 && d > -900) this.go(e, d)
    }
  }
}
