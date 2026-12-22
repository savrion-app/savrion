import { ask, isEarly, terms } from './store'
import type { Id, Problem, Task, TermInfo } from './types'
import { go, say, scale, view } from './ui'

/// A chat in the agent's own terminal, instead of here: which chats can go there, and the way there and back. The screen is in
/// interm.tsx, which is only read when a chat is there.

/// The terminal where this chat goes on, if it does.
export const agentTerm = (task: Id): TermInfo | undefined => { for (const t of terms.values()) if (t.agent && t.task === task) return t }

/// Only agents whose own program opens a chat by its number, and saves it in a file that Savrion can read back. The engine looks
/// again and says why when it can't; what is known here isn't offered at all.
export const canTerm = (t: Task) => (t.agent === 'claude' || t.agent === 'codex') && !isEarly(t.id) && !t.spot && !t.deleted && !t.put.archived && !t.question && !t.moving && !t.subagents
  && ['ready', 'answered', 'done', 'stopped', 'failed'].includes(t.state) && !t.model?.startsWith('openrouter:') && !(t.put.from && !t.put.from.on) && !agentTerm(t.id)

/// Chats that this window sends to their terminal now. Its screen answers what the program asks at its start.
export const opening = new Set<Id>()
export async function toTerm(t: Task) {
  if (opening.has(t.id)) return
  const v = view(); if (!('task' in v) || v.task !== t.id || v.at !== 'chat') go({ at: 'chat', task: t.id })
  // About what fits; the real size follows as soon as it's drawn.
  const el = document.querySelector('.chat'), k = scale(), cols = Math.max(40, Math.floor(((el?.clientWidth ?? 800) - 36) / (7.5 * k))), rows = Math.max(10, Math.floor(((el?.clientHeight ?? 600) - 80) / (18 * k)))
  opening.add(t.id)
  try { await ask({ cmd: 'task.terminal', args: { task: t.id, cols, rows } }) } catch (e) { say((e as Problem).text ?? 'The terminal didn’t open', { bad: true }) }
  finally { setTimeout(() => opening.delete(t.id), 2000) }
}
export const back = (id: Id) => void ask({ cmd: 'term.close', args: { term: id } }).catch((e: Problem) => say(e.text, { bad: true }))

/// Whether a program looks busy: one that works keeps drawing, such as the seconds it takes. `at`: when it last showed something, the newest
/// last. One that waits for you is still, apart from what you type.
export const looksBusy = (at: number[], now: number) => at.filter((t) => now - t < 2000).length >= 4 && now - at.at(-1)! < 1100
