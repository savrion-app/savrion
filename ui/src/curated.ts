import type { AgentKind } from './types'

/// The agents that Savrion shows up front. Every other agent it knows stays one search away, under Add an agent.
export const curated: AgentKind[] = ['claude', 'codex', 'acp:gemini', 'acp:antigravity', 'acp:copilot', 'acp:cursor', 'opencode']
/// The same agents as the ids of the ones Savrion knows how to start, in the order they are shown.
export const curatedIds = ['gemini', 'antigravity', 'copilot', 'cursor'] as const

const preset = (a: object) => (a as { acp?: { preset?: string | null } | null }).acp?.preset ?? null
/// One of the curated agents, by its kind or by the known agent it was added from.
export const isCurated = (a: { kind: AgentKind }) => curated.includes(a.kind) || (curatedIds as readonly string[]).includes(preset(a) ?? '')

/// What a list shows: the curated agents, and any other one for which `on` is true, such as one that is installed and on.
export function shownAgents<T extends { kind: AgentKind }>(all: T[], on: (a: T) => boolean): T[] {
  return all.filter((a) => isCurated(a) || on(a))
}
