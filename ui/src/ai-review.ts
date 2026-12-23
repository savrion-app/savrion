import { isReady } from './composer'
import { count } from './kit/kit'
import { shown, shownName } from './shown'
import { agentName, agentPrefs, ask, busy, keep, Signal, world } from './store'
import type { AgentInfo, AgentKind, AiReview, FindingWeight, Id, Problem, ReviewFinding, Task } from './types'
import { go } from './ui'

/// What an agent found in the changes of a task, because you asked it to look. The engine has the last one until it restarts;
/// this window keeps it with what you did with each, until the next one.

export type Done = 'sent' | 'ignored'
type Kept = { review: AiReview; done: Record<number, Done> }
/// `by`: who looks now. `said`: why the last try gave nothing.
export type Look = { by: AgentKind | null; kept: Kept | null; said: string | null }

const looks = new Map<Id, Look>(), key = (task: Id) => 'aireview:' + task
export const sLooks = new Signal()
const put = (task: Id, to: Partial<Look>) => { looks.set(task, { ...lookOf(task), ...to }); sLooks.fire() }
const got = (task: Id, review: AiReview | null) => {
  if (!review || review.id === lookOf(task).kept?.review.id) return put(task, { by: null })
  const kept = { review, done: {} }
  keep.set(key(task), kept); put(task, { by: null, kept, said: null })
}

export function lookOf(task: Id): Look {
  const l = looks.get(task)
  if (l) return l
  const first = { by: null, kept: keep.get<Kept | null>(key(task), null), said: null }
  looks.set(task, first)
  return first
}

const asked = new Set<Id>()
/// Once per task: one that another window started, or this one before it was loaded again.
export async function catchUp(task: Id) {
  if (asked.has(task)) return
  asked.add(task)
  try {
    let r = await ask({ cmd: 'task.review.read', args: { task, wait: false } })
    if (r.is !== 'ai_review' || lookOf(task).by) return
    if (r.agent) { put(task, { by: r.agent }); r = await ask({ cmd: 'task.review.read', args: { task, wait: true } }) }
    if (r.is === 'ai_review') got(task, r.review)
  } catch { asked.delete(task); put(task, { by: null }) }
}

export async function look(t: Task, agent: AgentKind) {
  if (lookOf(t.id).by) return
  put(t.id, { by: agent, said: null })
  const model = agent === t.agent ? t.model : agentPrefs.model[agent] ?? null
  try {
    const r = await ask({ cmd: 'task.review', args: { task: t.id, agent, model } })
    if (r.is === 'ai_review') got(t.id, r.review)
  } catch (p) { put(t.id, { by: null, said: (p as Problem).text }) }
}
/// Whether an agent can look at the changes now, and the way there from elsewhere: the page with the changes asks who looks.
export const canAsk = (t: Task) => t.lines.files > 0 && !t.deleted && !t.spot && !busy(t) && t.state !== 'question' && t.state !== 'merging' && t.state !== 'merged'
export const asks = { task: null as Id | null }
export function askLook(t: Task) { asks.task = t.id; setTimeout(() => { asks.task = null }, 5000); go({ at: 'review', task: t.id }); sLooks.fire() }
export const stopLook = (task: Id) => void ask({ cmd: 'task.aside.stop', args: { task } }).catch(() => {})

export function mark(task: Id, which: number[], as: Done | null) {
  const { kept } = lookOf(task)
  if (!kept) return
  const done = { ...kept.done }
  for (const i of which) if (as) done[i] = as; else delete done[i]
  const now = { ...kept, done }
  keep.set(key(task), now); put(task, { kept: now })
}

/// Only agents that can't change anything without a yes, because here nobody gives one.
export const canLook = (a: AgentInfo) => isReady(a) && (!a.acp || (a.acp.on && a.acp.asks_first)) && !agentPrefs.off.includes(a.kind)
/// The agent that didn't make the changes comes first: it looks with fresh eyes.
export const lookers = (t: Task) => world.agents.filter(canLook).sort((a, b) => Number(a.kind === t.agent) - Number(b.kind === t.agent))

export const weightName: Record<FindingWeight, string> = { high: 'Serious', medium: 'Worth a look', low: 'Small' }
export const whereOf = (f: ReviewFinding) => shownName(f.file) + (f.line ? `, line ${f.line}` : '')

/// What goes to the agent of the task. The words are another agent's, so they stand in quotes and the message says whose they are.
export function fixWords(by: AgentKind, list: ReviewFinding[]) {
  const one = list.length === 1, what = one ? 'this' : `these ${count(list.length, 'thing')}`
  return `${agentName(by)} looked at your changes and found ${what}. Check first whether ${one ? 'it’s' : 'each is'} right, then fix ${one ? 'it' : 'what is'}:\n\n${list.map((f, i) => `> ${one ? '' : `${i + 1}. `}${whereOf(f)}: ${shown(f.text)}`).join('\n')}`
}
export const answerWords = (by: AgentKind, text: string) => `${agentName(by)} looked at your changes and said this. Check first whether it’s right, then fix what is wrong:\n\n${text.trim().split(/\r?\n/).map((l) => `> ${shown(l)}`).join('\n')}`
