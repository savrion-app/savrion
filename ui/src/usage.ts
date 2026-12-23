import { clock, count, took } from './kit/kit'
import { rateKey, type Seen } from './accounts'
import { agentName, keep, Signal, useSignal } from './store'
import type { AgentInfo, Limit } from './types'

/// How much of a plan is used. The fullest limit counts, and a number from before the last reset isn't true anymore.
const current = (l: Limit) => !l.resets || Date.parse(l.resets) > Date.now()
export const fullest = (a: Pick<Seen, 'limits'>): Limit | null => a.limits.filter(current).sort((x, y) => y.used - x.used)[0] ?? null

/// One clock for every place that shows usage, on the whole minute: the sidebar, the menus, Agents, Overview and Usage say the
/// same minute, also when they are drawn at different moments. It moves on at the next whole minute, only while something shows it.
export const sMinute = new Signal()
let minute = 0, ears = 0, tick: ReturnType<typeof setTimeout> | undefined
const listen = sMinute.sub
sMinute.sub = (f) => {
  const off = listen(f); ears++
  if (tick === undefined) { minute = whole(); next() }
  return () => { off(); ears--; if (!ears) { clearTimeout(tick); tick = undefined; minute = 0 } }
}
const whole = () => Math.floor(Date.now() / 60_000) * 60_000
function next() { tick = setTimeout(() => { tick = undefined; minute = whole(); if (ears) { next(); sMinute.fire() } else minute = 0 }, 60_000 - (Date.now() % 60_000) + 20) }
/// Now for usage, on the whole minute. Without anything that shows it, each read is fresh.
export function usageNow() {
  return ears && minute ? minute : whole()
}
/// Draws again when the minute of usageNow moves on.
export const useUsageNow = () => { useSignal(sMinute); return usageNow() }

/// The first number seen of each limit since it last started again. The speed since then says when it runs out.
/// Read when first needed, so that what was kept before the start counts.
type Rates = Record<string, { resets: string | null; used: number; at: number }>
let kept: Rates | null = null
const rates = () => (kept ??= keep.get<Rates>('rates', {}))
/// One agent writes the same moment in more than one way, and a second can be rounded.
const sameTime = (a: string | null, b: string | null) => a === b || (!!a && !!b && Math.abs(Date.parse(a) - Date.parse(b)) < 60_000)
/// How fast a limit fills, from the first number seen since it last started again.
/// `out`: when it runs out at that speed, if before the reset. `known`: the speed is known well enough to say it lasts.
/// `rate`: that speed in percent per millisecond, only when known. `first`: the number it is measured from (also the usage graph shows it).
export function pace(kind: string, l: Limit, now = usageNow()): { out: number | null; known: boolean; rate: number | null; first: { at: number; used: number } | null } {
  const first = rates(), k = `${kind} ${l.name}`, f = first[k], reset = l.resets ? Date.parse(l.resets) : Infinity
  if (!f || !sameTime(f.resets, l.resets) || l.used < f.used) { first[k] = { resets: l.resets, used: l.used, at: now }; keep.set('rates', first); return { out: null, known: false, rate: null, first: { at: now, used: l.used } } }
  const grew = l.used - f.used, out = grew > 0 ? now + (100 - l.used) / (grew / (now - f.at)) : Infinity
  // Less than 10 minutes says too little about the speed, and so does no use at all: the next task can be fast.
  // A few percent is too little to say when it runs out, but enough to say that it lasts, when even that speed reaches the reset first.
  const known = now - f.at >= 10 * 60_000 && l.used < 100 && grew > 0 && (grew >= 3 || out >= reset)
  return { out: known && out < reset ? out : null, known, rate: known ? grew / (now - f.at) : null, first: { at: f.at, used: f.used } }
}

/// What one limit says, in every place that shows it: the sidebar, the menus, Agents, Overview and Usage (its sentence is in usage-head.ts,
/// read with that page).
/// full: used up. soon: runs out before the reset. fresh: nothing used. lasts: the speed so far reaches the reset. used: the speed isn't known yet.
export type LimitState = 'full' | 'soon' | 'fresh' | 'lasts' | 'used'
export type LimitNow = {
  state: LimitState; /** 0 to 100, whole. */ pct: number; /** The colour of its ring. */ tone: '' | 'soon' | 'full'; out: number | null
  /** When it starts again, as a time. */ back: string | null
  /** In a list next to the ring, and on hover in the sidebar: always something. */ line: string
  /** In the sidebar: only what matters, else empty. */ short: string
}
export function limitNow(kind: string, l: Limit, now = usageNow()): LimitNow {
  const { out, known } = pace(kind, l, now), pct = Math.round(Math.min(100, Math.max(0, l.used))), back = l.resets ? clock(l.resets) : null
  const state: LimitState = l.used >= 100 ? 'full' : out ? 'soon' : l.used <= 0 ? 'fresh' : known && back ? 'lasts' : 'used'
  const tone = state === 'full' ? 'full' : state === 'soon' || pct >= 85 ? 'soon' : ''
  const outAt = out ? clock(new Date(out).toISOString()) : '', usedUp = back ? `used up until ${back}` : 'used up'
  const line = state === 'full' ? usedUp : state === 'fresh' ? 'nothing used yet' : `${pct}% used${state === 'soon' ? `, out around ${outAt}` : state === 'lasts' ? `, should last until ${back}` : back ? `, starts again at ${back}` : ''}`
  const short = state === 'full' ? usedUp : state === 'soon' ? `out around ${outAt}` : pct < 75 ? '' : state === 'lasts' ? 'lasts until the reset' : `${pct}%${back ? `, resets ${back}` : ''}`
  return { state, pct, tone, out, back, line, short }
}
/// Why a plan that is there has no number to show. Null: there is a number, or no plan to speak of (an agent that is off, signed
/// out, added by you or paid per use). Only what Savrion really saw: an old number from before the reset isn't shown as now.
export function unknownWhy(a: Pick<AgentInfo, 'kind' | 'limits' | 'version' | 'found' | 'signed_in' | 'acp' | 'key'>): string | null {
  if (fullest(a) || a.acp || a.kind === 'fake' || !a.found || a.version === null || a.signed_in === false || (a.key?.used && !a.key.plan)) return null
  const gone = a.limits.map((l) => l.resets).filter((x): x is string => !!x).sort().at(-1)
  return gone ? `Started again at ${clock(gone)}. The new number comes with its next answer` : 'Not known yet. It comes with its first answer'
}
/// On pointing: how much is used, and how long until it starts again.
export const usagePeek = (l: Limit, now = usageNow()) => `${Math.round(l.used)}%${l.resets && Date.parse(l.resets) > now ? ` · resets in ${took(Date.parse(l.resets) - now)}` : ''}`
/// How many saved resets this account has, and until when. Empty: none, or its agent doesn't tell. Using one is in resets.tsx.
export const savedLine = ({ resets: r }: Pick<AgentInfo, 'resets'>) => { const by = r?.list[0]?.until; return r?.count ? `${count(r.count, 'saved reset')}${by ? `, ${r.count > 1 ? 'the first ' : ''}to use by ${clock(by)}` : ''}` : '' }
/// Only current limits belong in the ring's title.
export const usageTitle = (a: Pick<AgentInfo, 'limits' | 'resets'>) => [...a.limits.filter(current).map((x) => `${x.name}: ${Math.round(x.used)}% used${x.resets ? `, starts again at ${clock(x.resets)}` : ''}`), savedLine(a)].filter(Boolean).join('\n')
/// An agent's plan as one ring: its fullest limit. Null: it reported none.
/// The speed is kept per account, so that every place reads the same speed.
export const planNow = (a: Seen): LimitNow | null => { const l = fullest(a); return l && limitNow(rateKey(a), l) }
/// Match the engine's UTC timestamps. Date.parse alone silently rolls February 31 into March.
export function validHoldTime(at?: string | null): boolean {
  if (!at || !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|\+00:00)$/.test(at)) return false
  const ms = Date.parse(at)
  return ms >= 0 && new Date(ms).toISOString().startsWith(at.slice(0, 19))
}
/// A limit in a sentence: the 5-hour limit, the week limit.
export const limitWord = (name: string) => `${name.toLowerCase().replace(/^(\d+) hours$/, '$1-hour')} limit`
/// Even a damaged time keeps the message held until the user lets it go.
export function heldWords(q: { until?: string | null; limit?: string | null }) {
  if (q.until == null) return ''
  if (!validHoldTime(q.until)) return 'Held · Invalid time'
  return q.limit ? `Goes at ${clock(q.until)}, when the ${limitWord(q.limit)} starts again` : `Goes at ${clock(q.until)}`
}

/// When a move that waits happens, in words.
export const movingWhen = (m: { at: string | null; limit: string | null }, from: string) => (m.at ? `at ${clock(m.at)}${m.limit ? `, or sooner when ${agentName(from as 'claude')} is used up` : ''}` : `when ${agentName(from as 'claude')} is used up`)
