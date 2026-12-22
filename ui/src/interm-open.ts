import { isEarly, terms } from './store'
import type { Id, Task, TermInfo } from './types'
import { say } from './ui'

/// A chat in the agent's own terminal, instead of here: only what the menu has to know at once, because this is in the first script.
/// The way there and back is in interm-go.ts, and the screen in interm.tsx. Those are read when you go.

/// The terminal where this chat goes on, if it does.
export const agentTerm = (task: Id): TermInfo | undefined => { for (const t of terms.values()) if (t.agent && t.task === task) return t }

/// Only agents whose own program opens a chat by its number, and saves it in a file that Savrion can read back. The engine looks
/// again and says why when it can't; what is known here isn't offered at all.
export const canTerm = (t: Task) => (t.agent === 'claude' || t.agent === 'codex') && !isEarly(t.id) && !t.spot && !t.deleted && !t.put.archived && !t.question && !t.moving && !t.subagents
  && ['ready', 'answered', 'done', 'stopped', 'failed'].includes(t.state) && !t.model?.startsWith('openrouter:') && !(t.put.from && !t.put.from.on) && !agentTerm(t.id)

const went = (f: (m: typeof import('./interm-go')) => void) => void import('./interm-go').then(f, () => say('That didn’t open. Try again.', { bad: true }))
export const toTerm = (t: Task) => went((m) => void m.toTerm(t))
export const back = (id: Id) => went((m) => m.back(id))
