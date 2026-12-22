import { clock, took } from './kit/kit'
import { timeOf } from './times'
import { accountName, rateKey, type Seen } from './accounts'
import { agentName } from './store'
import type { AgentKind, Limit, UsageLimit } from './types'
import { limitNow, pace, type LimitNow } from './usage'

/// The usage graph of Settings, Usage: how full each plan got in its current window, and where it goes at the pace of now.
/// Only what was seen: the start of the window (a window starts empty), the highest number of each hour the chats saw, the number the
/// pace is measured from, and the number of now. The pace and when it runs out come from usage.ts, so the graph says what the sidebar says.

const HOUR = 3_600_000
/// How long a window is, by the name the agent gives its limit.
export const windowOf = (name: string): number | null => (name === '5 hours' ? 5 * HOUR : name === 'Week' ? 7 * 24 * HOUR : null)
const fresh = (l: Limit, now: number) => !l.resets || Date.parse(l.resets) > now
/// The limit a plan row shows first: the 5 hours, else the first one.
export const mainLimit = (a: Seen, now: number): Limit | undefined => { const list = a.limits.filter((l) => fresh(l, now)); return list.find((l) => l.name === '5 hours') ?? list[0] }

/// seen: a number that was seen. now: the number of now. start: a window starts empty. ahead: at this pace. back: the window starts again.
/// takes: it takes over from an account that ran out.
export type Point = { t: number; v: number; is: 'start' | 'seen' | 'now' | 'ahead' | 'back' | 'takes' }
export type Line = {
  key: string; kind: AgentKind; who: string; slot: number; limit: Limit; now: LimitNow
  start: number; reset: number; used: number
  /** Up to now, every point a number that was seen. */ seen: Point[]
  /** After now, at this pace. Empty when the pace isn't known. */ ahead: Point[]
  /** When it reaches 100% at this pace: its own pace, or the pace it takes over. */ out: number | null
  /** It takes over when another account of the same agent runs out. */ takes: boolean
  /** Percent an hour, when known, and since when it is measured. */ rate: number | null; since: number | null
  /** The pace isn't measured yet: `rate` is the average since its window began. */ rough: boolean
}
/// How the agent's accounts together end at this pace.
/// out: all used up at `at`. back: one that ran out starts again at `at`, before the rest is used up. lasts: the one in use reaches its reset at `at`.
/// full: used up now, until `at`. unknown: the pace isn't known yet.
export type End = { is: 'out' | 'back' | 'lasts' | 'full' | 'unknown'; at: number | null; who: string }
export type Panel = { kind: AgentKind; lines: Line[]; end: End; /** Accounts with a plan but no reset time: no window to draw. */ blind: string[] }

/// The numbers of one window: the start, the highest of each hour (at the end of that hour, or now), the first number the pace counts
/// from, and now. An hour that began before the window can hold numbers of the window before, so it is left out. A number higher than
/// a later one belongs to another window too.
export function seenOf(history: UsageLimit[], kind: AgentKind, account: string, l: Limit, start: number, now: number, first: { at: number; used: number } | null): Point[] {
  const at: Point[] = [{ t: start, v: 0, is: 'start' }]
  for (const h of history) if (h.agent === kind && (h.account ?? '') === account && h.name === l.name && h.hour * HOUR >= start && h.hour * HOUR < now) at.push({ t: Math.min((h.hour + 1) * HOUR, now), v: h.used, is: 'seen' })
  if (first && first.at > start && first.at < now) at.push({ t: first.at, v: first.used, is: 'seen' })
  at.push({ t: now, v: l.used, is: 'now' })
  at.sort((a, b) => a.t - b.t || a.v - b.v)
  const out: Point[] = []
  for (const p of at) {
    const last = out.at(-1)
    if (last && p.v < last.v) continue
    if (last && p.t === last.t) { if (p.is === 'now' || p.v > last.v) out[out.length - 1] = p; continue }
    out.push(p)
  }
  // The number of now is the newest; anything seen as higher before it was from before a reset.
  return out.filter((p) => p.v <= l.used || p.is === 'now')
}

/// One panel for each agent, its accounts in the order of the plan rows. `slots` gives each account its colour, by its place among all plans.
export function panelsOf(plans: Seen[], history: UsageLimit[], now: number): Panel[] {
  const kinds = [...new Set(plans.map((a) => a.kind))]
  return kinds.map((kind) => {
    const blind: string[] = [], lines: Line[] = []
    const mine = plans.filter((a) => a.kind === kind), many = mine.length > 1
    for (const a of mine) {
      const l = mainLimit(a, now), len = l && windowOf(l.name), who = many ? accountName(a.kind, a.account) : agentName(a.kind)
      if (!l) continue
      if (!l.resets || !len) { blind.push(who); continue }
      const reset = Date.parse(l.resets), start = reset - len, k = rateKey(a), p = pace(k, l, now), n = limitNow(k, l, now)
      lines.push({ key: k, kind, who, slot: plans.indexOf(a), limit: l, now: n, start, reset, used: Math.min(100, Math.max(0, l.used)), seen: seenOf(history, kind, a.account ?? '', l, start, now, p.first), ahead: [], out: null, takes: false, rate: p.rate === null ? null : p.rate * HOUR, since: p.first?.at ?? null, rough: false })
    }
    // No pace measured for any of them yet: the average of the window so far is a rough one, and better than an empty way ahead.
    if (lines.every((l) => l.rate === null)) for (const l of lines) if (l.used >= 2 && l.used < 100 && now - l.start >= HOUR / 6) { l.rate = (l.used / (now - l.start)) * HOUR; l.rough = true }
    return { kind, lines, end: ahead(lines, now), blind }
  }).filter((p) => p.lines.length || p.blind.length)
}

/// Draws the way ahead into the lines, and says how it ends. The account in use goes on at its pace. When it runs out, the account with
/// the most room takes over at that same pace, and so on. It stops at the first moment that settles it: the account in use reaches its
/// reset first, an account that ran out starts again, or all are used up. Two accounts used at once each go on at their own pace.
export function ahead(lines: Line[], now: number): End {
  const busy = lines.filter((x) => x.rate && x.used < 100), name = (x: Line) => x.who
  const until = (reset: number, from: number, v: number, rate: number) => { const full = from + ((100 - v) / rate) * HOUR; return full < reset ? { t: full, v: 100, out: true } : { t: reset, v: v + ((reset - from) / HOUR) * rate, out: false } }
  if (!busy.length) {
    const full = lines.filter((x) => x.used >= 100).sort((a, b) => a.reset - b.reset)[0]
    return full && lines.every((x) => x.used >= 100) ? { is: 'full', at: full.reset, who: name(full) } : { is: 'unknown', at: null, who: '' }
  }
  if (busy.length > 1) {
    for (const x of busy) { const e = until(x.reset, now, x.used, x.rate!); x.ahead = [{ t: now, v: x.used, is: 'now' }, { t: e.t, v: e.v, is: 'ahead' }]; x.out = e.out ? e.t : null }
    const first = busy.filter((x) => x.out).sort((a, b) => a.out! - b.out!)[0]
    return first ? { is: 'out', at: first.out, who: name(first) } : { is: 'lasts', at: Math.min(...busy.map((x) => x.reset)), who: name(busy[0]) }
  }
  const rate = busy[0].rate!, done: Line[] = []
  let x = busy[0], t = now, v = x.used, reset = x.reset
  x.ahead = [{ t: now, v: x.used, is: 'now' }]
  for (;;) {
    const e = until(reset, t, v, rate)
    x.ahead.push({ t: e.t, v: e.v, is: 'ahead' })
    if (!e.out) return { is: 'lasts', at: reset, who: name(x) }
    x.out = e.t; done.push(x)
    const back = done.filter((d) => d.reset <= e.t).sort((a, b) => a.reset - b.reset)[0]
    if (back && back !== x) return { is: 'back', at: back.reset, who: name(back) }
    // The one with the most room when this one runs out. A window that started again by then is empty.
    const left = lines.filter((o) => !done.includes(o) && o !== x && !o.rate).map((o) => ({ o, v: o.reset <= e.t ? 0 : o.used })).filter((o) => o.v < 100).sort((a, b) => a.v - b.v)[0]
    if (!left) return { is: 'out', at: e.t, who: name(x) }
    const next = left.o
    next.takes = true
    next.ahead = [{ t: now, v: next.used, is: 'now' }]
    if (next.reset <= e.t) {
      // Its window starts again while it waits: from then it is empty, and a new window begins when it is used.
      next.ahead.push({ t: next.reset, v: next.used, is: 'ahead' }, { t: next.reset, v: 0, is: 'back' })
    }
    next.ahead.push({ t: e.t, v: left.v, is: 'takes' })
    x = next; t = e.t; v = left.v; reset = next.reset <= e.t ? e.t + (windowOf(next.limit.name) ?? 5 * HOUR) : next.reset
  }
}

/// Near now a time says enough, also just past midnight. Only a week's window needs its day too.
export const at = (ms: number) => (Math.abs(ms - Date.now()) < 12 * HOUR ? timeOf(ms) : clock(new Date(ms).toISOString()))
/// The sentence over a panel. It says the end that matters first, then how it gets there.
export const story = (p: Panel): string => (p.lines.some((l) => l.rough) ? `Rough estimate. ${told(p)}` : told(p))
function told(p: Panel): string {
  const { lines, end } = p, one = lines.length === 1, x = lines.find((l) => l.rate && l.ahead.length), takes = lines.filter((l) => l.takes)
  if (!lines.length) return ''
  if (end.is === 'unknown') {
    const full = lines.filter((l) => l.used >= 100)
    if (full.length) return `${full.map((l) => l.who).join(' and ')} ${full.length > 1 ? 'are' : 'is'} used up until ${at(Math.min(...full.map((l) => l.reset)))}. The pace of the others isn’t known yet`
    return 'Too early to tell the pace'
  }
  if (end.is === 'full') return one ? `Used up until ${at(end.at!)}` : `All used up. ${end.who} starts again at ${at(end.at!)}`
  if (!takes.length) {
    if (end.is === 'lasts') return one ? `Should last until the reset at ${at(end.at!)}` : `${end.who} should last until its reset at ${at(end.at!)}`
    const who = one ? '' : `${end.who} `
    const reset = lines.find((l) => l.who === end.who)!.reset
    return `${one ? 'Runs' : `${who}runs`} out around ${at(end.at!)}, ${took(reset - end.at!)} before the reset`
  }
  // The run-out times are on the graph; the sentence says what they add up to.
  const order = [x!, ...takes].map((l) => l.who), over = order.slice(1).map((n, i) => `${n} takes over when ${order[i]} runs out${i ? '' : ` at ${at(x!.out!)}`}`).join(', ')
  if (end.is === 'back') return `Enough room: ${over}, and ${end.who} is back at ${at(end.at!)}`
  if (end.is === 'lasts') return `Enough room: ${over}, and lasts until its reset at ${at(end.at!)}`
  return `Room until about ${at(end.at!)}: ${over}`
}
