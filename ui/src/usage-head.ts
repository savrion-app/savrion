import { clock, took } from './kit/kit'
import type { Limit } from './types'
import type { LimitNow } from './usage'

/// The sentence of the Usage page about a limit. It comes from the same state and words as the sidebar (usage.ts),
/// and only says more: when it runs out compared with the reset, or that it lasts until the reset.
export function limitHead(n: LimitNow, l: Limit): string {
  if (n.state === 'soon' && n.out) return `Out around ${clock(new Date(n.out).toISOString())}${l.resets ? `, ${took(Date.parse(l.resets) - n.out)} before the reset` : ''}`
  if (n.state === 'lasts') return `Should last until the reset at ${n.back}`
  return n.line[0].toUpperCase() + n.line.slice(1)
}
