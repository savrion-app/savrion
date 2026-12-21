import { world } from './store'
import type { AgentInfo, AgentKind, Id } from './types'

/// More than one account of Claude Code or Codex. "" is the usual one.

/// An agent as it is with one of its accounts: whether that one is signed in, and its own limits.
export type Seen = AgentInfo & { account?: Id }
export type PickAccount = { of: (a: AgentKind) => Id; set: (a: AgentKind, id: Id) => void }

export const usualName = (a: AgentInfo | undefined) => a?.usual || 'Usual account'
const infoOf = (k: AgentKind) => world.agents.find((a) => a.kind === k)
export const accountName = (k: AgentKind, id: Id | undefined) => { const a = infoOf(k); return id ? a?.accounts?.find((x) => x.id === id)?.name ?? 'An account that is gone' : usualName(a) }
export function asAccount(a: AgentInfo, id: Id | undefined): Seen {
  const x = id ? a.accounts?.find((o) => o.id === id) : undefined
  return x ? { ...a, account: x.id, signed_in: x.signed_in ?? null, limits: x.limits, resets: x.resets, models: x.models.length ? x.models : a.models } : a
}
/// All of them, the usual one first. One item when there is no other.
export const eachAccount = (a: AgentInfo): Seen[] => [a, ...(a.accounts ?? []).map((x) => asAccount(a, x.id))]
/// What new tasks of a project use.
export const accountOf = (k: AgentKind, project: Id | undefined): Id => (project && infoOf(k)?.accounts?.find((x) => x.projects.includes(project))?.id) || ''
/// What the speed of use is kept by.
export const rateKey = (a: Seen) => (a.account ? `${a.kind} ${a.account}` : a.kind)
