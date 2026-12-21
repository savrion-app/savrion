import { clock, took } from './kit/kit'
import type { Limit } from './types'
import type { LimitNow } from './usage'

/// The sentence of the Usage page about a limit. It comes from the same state and words as the sidebar (usage.ts),
/// and only says more: when it runs out compared with the reset, or that it lasts until the reset. How much is used comes first.
export function limitHead(n: LimitNow, l: Limit): string {
  if (n.state === 'soon' && n.out) return `${n.pct}% used, out around ${clock(new Date(n.out).toISOString())}${l.resets ? `, ${took(Date.parse(l.resets) - n.out)} before the reset` : ''}`
  if (n.state === 'lasts') return `${n.pct}% used, should last until the reset at ${n.back}`
  return n.line[0].toUpperCase() + n.line.slice(1)
}
