import { rateKey, type Seen } from './accounts'
import { clock } from './kit/kit'
import { agentName } from './store'
import { fullest, type LimitNow, limitNow } from './usage'

/// An agent's plan as one ring, and what waits for a time. The first screen shows none of it; usage.ts still gives them on.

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
