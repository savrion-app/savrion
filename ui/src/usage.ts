import { clock, took } from './kit/kit'
import type { Seen } from './accounts'
import { agentName, keep } from './store'
import type { AgentInfo, Limit } from './types'

/// How much of a plan is used. The fullest limit counts, and a number from before the last reset isn't true anymore.
const current = (l: Limit) => !l.resets || Date.parse(l.resets) > Date.now()
export const fullest = (a: Pick<Seen, 'limits'>): Limit | null => a.limits.filter(current).sort((x, y) => y.used - x.used)[0] ?? null

/// The first number seen of each limit since it last started again. The speed since then says when it runs out.
/// Read when first needed, so that what was kept before the start counts.
type Rates = Record<string, { resets: string | null; used: number; at: number }>
let kept: Rates | null = null
const rates = () => (kept ??= keep.get<Rates>('rates', {}))
/// When the limit runs out at the speed of use so far, as a time. Null: not known yet, or not before it starts again anyway.
export function runsOut(kind: string, l: Limit, now = Date.now()): number | null {
  const first = rates(), k = `${kind} ${l.name}`, f = first[k]
  if (!f || f.resets !== l.resets || l.used < f.used) { first[k] = { resets: l.resets, used: l.used, at: now }; keep.set('rates', first); return null }
  // Less than 10 minutes or a few percent says too little about the speed.
  const rate = (l.used - f.used) / (now - f.at)
  if (now - f.at < 10 * 60_000 || l.used - f.used < 3 || l.used >= 100) return null
  const out = now + (100 - l.used) / rate
  return l.resets && out >= Date.parse(l.resets) ? null : out
}
/// Next to a ring: when it runs out. When it starts again only counts once most is used: before that it reads as if it is all gone.
export function usageWords(kind: string, l: Limit): string {
  const out = runsOut(kind, l), back = l.resets ? clock(l.resets) : null
  if (l.used >= 100) return back ? `used up until ${back}` : 'used up'
  // A fresh plan: when it starts again says nothing yet.
  if (l.used <= 0) return 'nothing used yet'
  return out ? `runs out around ${clock(new Date(out).toISOString())}` : back && l.used >= 75 ? `starts again at ${back}` : `${Math.round(l.used)}% used`
}
/// Why a plan that is there has no number to show. Null: there is a number, or no plan to speak of (an agent that is off, signed
/// out, added by you or paid per use). Only what Savrion really saw: an old number from before the reset isn't shown as now.
export function unknownWhy(a: Pick<AgentInfo, 'kind' | 'limits' | 'version' | 'found' | 'signed_in' | 'acp' | 'key'>): string | null {
  if (fullest(a) || a.acp || a.kind === 'fake' || !a.found || a.version === null || a.signed_in === false || (a.key?.used && !a.key.plan)) return null
  const gone = a.limits.map((l) => l.resets).filter((x): x is string => !!x).sort().at(-1)
  return gone ? `Started again at ${clock(gone)}. The new number comes with its next answer` : 'Not known yet. It comes with its first answer'
}
/// On pointing: how much is used, and how long until it starts again.
export const usagePeek = (l: Limit, now = Date.now()) => `${Math.round(l.used)}%${l.resets && Date.parse(l.resets) > now ? ` · resets in ${took(Date.parse(l.resets) - now)}` : ''}`
/// Only current limits belong in the ring's title.
export const usageTitle = (a: Pick<AgentInfo, 'limits'>) => a.limits.filter(current).map((x) => `${x.name}: ${Math.round(x.used)}% used${x.resets ? `, starts again at ${clock(x.resets)}` : ''}`).join('\n')
/// Match the engine's UTC timestamps. Date.parse alone silently rolls February 31 into March.
export function validHoldTime(at?: string | null): boolean {
  if (!at || !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|\+00:00)$/.test(at)) return false
  const ms = Date.parse(at)
  return ms >= 0 && new Date(ms).toISOString().startsWith(at.slice(0, 19))
}
/// Even a damaged time keeps the message held until the user lets it go.
export function heldWords(q: { until?: string | null; limit?: string | null }) {
  if (q.until == null) return ''
  if (!validHoldTime(q.until)) return 'Held · Invalid time'
  return q.limit ? `Goes at ${clock(q.until)}, when the ${q.limit.toLowerCase()} limit starts again` : `Goes at ${clock(q.until)}`
}

/// When a move that waits happens, in words.
export const movingWhen = (m: { at: string | null; limit: string | null }, from: string) => (m.at ? `at ${clock(m.at)}${m.limit ? `, or sooner when ${agentName(from as 'claude')} is used up` : ''}` : `when ${agentName(from as 'claude')} is used up`)
