import { agentPrefs, effortName, keep, modelOf, startEffort } from './store'
import type { AgentInfo, AgentKind, Effort, Model } from './types'

/// What a new task starts with, as Settings shows it: only read by the pages of the settings.
/// Your last pick in the box where you write. It counts for the next new task with that agent.
export type Last = { agent: AgentKind; model: string | null; effort: Effort | null } | null
export const lastPick = () => keep.get<Last>('choice', null)
/// The model and effort that a new task with this agent gets, as the box where you write works it out. `box`: your last pick
/// there differs from what Settings says for the agent.
export function startOf(a: AgentInfo, last: Last) {
  const mine = modelOf(a.kind, agentPrefs.model[a.kind] ?? null, a.models) ?? modelOf(a.kind, null, a.models), was = last?.agent === a.kind ? last : null
  const m = (was?.model ? modelOf(a.kind, was.model, a.models) : undefined) ?? mine
  const effort = was?.effort && m?.efforts.includes(was.effort) ? was.effort : startEffort(a.kind, m)
  return { m, effort, box: !!was && (m?.id !== mine?.id || effort !== startEffort(a.kind, m)) }
}
/// The agent of the next new task: the one you used last, while it's there and on. Else the first one that is ready.
export function nextAgent(all: AgentInfo[], last: Last) {
  const on = all.filter((a) => !agentPrefs.off.includes(a.kind) && a.version !== null)
  return on.find((a) => a.kind === last?.agent) ?? on.find((a) => a.signed_in !== false) ?? on[0]
}
export const said = (m: Model | undefined, e: Effort | null) => [m?.name, e && effortName[e]].filter(Boolean).join(', ')
