import type { AgentInfo, AgentKind } from './types'

/// The agents that Savrion shows up front, in this order: in the model menu, at the first start and in Settings, Agents and models.
/// Any other agent shows too once it is installed and on; the rest stay one search away, under Add another agent. Not removed.
export const curated: AgentKind[] = ['claude', 'codex', 'acp:gemini', 'acp:antigravity', 'acp:copilot', 'acp:cursor', 'opencode']
/// The same agents as the ids of the ones Savrion knows how to start, in the order they are shown.
export const curatedIds = ['gemini', 'antigravity', 'copilot', 'cursor'] as const

type Kinded = { kind: AgentKind; acp?: { preset?: string | null } | null }
const preset = (a: Kinded) => a.acp?.preset ?? null
/// The name an agent goes by in that list: the known agent it was added from, or its own kind without `acp:`.
export const curatedId = (a: Kinded) => preset(a) ?? a.kind.replace(/^acp:/, '')
/// One of the curated agents, by its kind or by the known agent it was added from.
export const isCurated = (a: Kinded) => curated.includes(a.kind) || (curatedIds as readonly string[]).includes(preset(a) ?? '')
/// Installed and not switched off.
export const inUse = (a: AgentInfo) => a.found && a.acp?.on !== false
/// Whether an agent is listed up front.
export const upFront = (a: AgentInfo) => isCurated(a) || inUse(a)

const order = curated.map((k) => k.replace(/^acp:/, ''))
const rank = (a: Kinded) => { const i = order.indexOf(curatedId(a)); return i < 0 ? order.length : i }
/// What a list shows: the curated agents in their order, then any other one for which `on` is true (by default: installed and on),
/// in the order they came. Never the test agent.
export function shownAgents<T extends Kinded>(all: T[], on: (a: T) => boolean = inUse as unknown as (a: T) => boolean): T[] {
  return all.filter((a) => a.kind !== 'fake' && (isCurated(a) || on(a))).sort((x, y) => rank(x) - rank(y))
}
/// The ones left out of that list, for a search or Add another agent.
export const moreAgents = <T extends AgentInfo>(all: T[]): T[] => { const s = new Set(shownAgents(all)); return all.filter((a) => a.kind !== 'fake' && !s.has(a)) }
