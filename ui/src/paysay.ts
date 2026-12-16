import { keep } from './store'
import type { AgentInfo } from './types'

/// Whether an agent has something to say before you start: an API key that costs money, or that its program is too old.
export const oldTold = (a: AgentInfo) => `old-told-${a.kind}`
export const agentTells = (a: AgentInfo) => (a.key && !a.key.chosen) || (!!a.old && keep.get<string | null>(oldTold(a), null) !== a.version)
