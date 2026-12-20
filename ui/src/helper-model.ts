import { agentPrefs, world } from './store'
import type { AgentKind } from './types'

export type Helper = { id: string; version: string }
export function validHelper(choice: Helper, kind: AgentKind, account: string) {
  return helperModels(kind, account).some(m => m.id === choice.id) && world.agents.find(a => a.kind === kind)?.version === choice.version
}

// Only the recording adapter currently supports a separate default for helpers.
// A normal model list, including one inherited from the usual account, is not permission.
export function helperModels(agent: AgentKind, account: string) {
  const a = world.agents.find(x => x.kind === agent)
  if (agent !== 'fake' || account !== '' || !a?.version || !a.signed_in || agentPrefs.off.includes(agent)) return []
  if (!a.subagent_models?.length) return []
  const allowed = new Set(a.subagent_models), seen = new Set<string>()
  for (const { id } of a.models) {
    if (seen.has(id)) allowed.delete(id)
    seen.add(id)
  }
  return a.models.filter(m => m.id && allowed.has(m.id))
}
