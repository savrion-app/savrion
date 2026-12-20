import type { Hold } from './prompt'
import type { Call } from './types'

export type First = Extract<Call, { cmd: 'task.start' }>['args']
export type Destination = { folder: string; agent: string; account: string; modelName: string | null; helper?: string }

// Approval applies to this exact request. Never fall back to the project's current account.
export async function reviewFirst(args: First, hold: Hold | null, resolve: (a: First) => Destination | null,
  approve: (a: First, where: Destination, hold: Hold | null) => Promise<boolean>, clock = Date.now) {
  if (typeof args.account !== 'string' || !firstCall(args, hold, clock())) return null
  const where = resolve(args)
  if (!where) return null
  const before = JSON.stringify([args, hold, where])
  if (await approve(args, where, hold) !== true || before !== JSON.stringify([args, hold, resolve(args)])) return null
  return firstCall(args, hold, clock())
}

// Older engines reject an unknown command. An extra field on task.start could be ignored.
export function firstCall(args: First, hold?: Hold | null, now = Date.now()): Call | null {
  if (!hold) return { cmd: 'task.start', args }
  const at = Date.parse(hold.until ?? '')
  return at > now && new Date(at).toISOString() === hold.until ? { cmd: 'task.schedule', args: { ...args, at } } : null
}
