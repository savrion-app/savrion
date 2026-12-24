import { useLayoutEffect, useSyncExternalStore } from 'react'
import { planetVariants } from './orbit'
import { agentName, ask, hears, modelLabel, Signal, soon, sTask, useSignal, world } from './store'
import { shownName, shownText } from './shown'
import { count } from './kit/kit'
import { base } from './kit/more'
import { called, pageLine } from './plain'
import type { Id, Problem, Subagent, Task } from './types'

/// The subagents of each task. The engine works the list out and says which one changed; nothing is counted here.

export class Subs {
  all = new Map<Id, Subagent>()
  state: 'loading' | 'ready' | 'failed' = 'loading'
  problem: Problem | null = null
  signal = new Signal()
  viewers = 0
  private variants?: ReturnType<typeof planetVariants>
  private providers?: Set<NonNullable<Subagent['agent']>>
  // Count every confirmed launcher, including finished and filtered-out helpers.
  get mixed() {
    if (!this.providers) {
      this.providers = new Set()
      for (const { agent } of this.all.values()) if (agent && agent !== 'fake') this.providers.add(agent)
    }
    return this.providers.size > 1
  }
  // The engine gives creation order. Filtering, sorting, and changes of state don't alter it.
  variant(id: Id) {
    this.variants ??= planetVariants(this.all.keys())
    return this.variants.get(id)
  }
  constructor(readonly task: Id, readonly chat = world.tasks.get(task)?.chat) { this.read() }
  read() {
    if (this.state === 'failed') { this.state = 'loading'; this.signal.fire() }
    const current = () => known.get(this.task) === this && world.tasks.get(this.task)?.chat === this.chat
    ask({ cmd: 'subagents.read', args: { task: this.task } }).then((r) => {
      if (!current() || r.is !== 'subagents') return
      // What was pushed meanwhile can be newer than the answer.
      const now = this.all; this.all = new Map(); this.variants = undefined; this.providers = undefined
      // Refresh memoized rows even when their live update wins. The initial
      // read gives them their final planet and may reveal their parent.
      for (const s of r.subagents) { const n = now.get(s.id); this.all.set(s.id, n && n.seq > s.seq ? { ...n } : s) }
      for (const [id, s] of now) if (!this.all.has(id)) this.all.set(id, { ...s })
      this.state = 'ready'; this.problem = null; this.signal.fire()
    }, (p: Problem) => { if (!current()) return; if (this.state !== 'ready') this.state = 'failed'; this.problem = p; this.signal.fire() })
  }
  put(s: Subagent) {
    const was = this.all.get(s.id)
    if (was && was.seq > s.seq) return
    if (was?.agent !== s.agent) {
      // Only a correction can remove the last occurrence of a provider.
      if (was?.agent && was.agent !== 'fake') this.providers = undefined
      else if (s.agent && s.agent !== 'fake') this.providers?.add(s.agent)
    }
    if (!was) this.variants?.add(s.id)
    this.all.set(s.id, s); soon(this.signal)
  }
}
const known = new Map<Id, Subs>(), KEPT = 12
export function subsOf(task: Id, chat = world.tasks.get(task)?.chat): Subs {
  const cached = known.get(task)
  const s = cached && cached.chat === chat ? cached : new Subs(task, chat)
  known.delete(task); known.set(task, s)
  return s
}
// Overview can show more than twelve tasks at once. Keep mounted subscriptions alive.
function trim() {
  for (const [id, s] of known) {
    if (known.size <= KEPT) break
    if (!s.viewers) known.delete(id)
  }
}
export function useSubs(task: Id) {
  // Rewinding keeps the task id but starts a different chat with its own sequence numbers.
  const chat = useSyncExternalStore(sTask(task).sub, () => world.tasks.get(task)?.chat)
  const s = subsOf(task, chat)
  useSignal(s.signal)
  useLayoutEffect(() => {
    s.viewers++
    if (known.size > KEPT) queueMicrotask(trim)
    return () => { s.viewers--; if (known.size > KEPT) queueMicrotask(trim) }
  }, [s])
  return s
}
hears.add((c) => {
  // After restart, mounted views reload. Don't read histories for dormant tasks.
  if (!c) { for (const s of known.values()) soon(s.signal); known.clear() }
  else if (c.is === 'subagent') {
    const s = known.get(c.task)
    if (s && s.chat === world.tasks.get(c.task)?.chat) s.put(c.subagent)
  }
})

// ---------- in words

export const works = (s: Subagent) => s.state === 'working'
export const nameOf = (s: Subagent | undefined) => shownText(s?.title.trim() || s?.role || 'Subagent')
/// What it does right now. Never more than the agent told.
export function doing(s: Subagent): string {
  if (s.asks) return 'Waits for your answer'
  const x = s.step
  if (!x || !s.doing) return s.said ? shownText(flat(s.said)) : s.steps ? 'Thinking' : 'Just started'
  if (x.kind === 'page') return shownName(pageLine(x.title, 'run'))
  const f = shownName(base((x.file ?? x.title).replace(/\\/g, '/')))
  return x.kind === 'edit' ? `Writing ${f}` : x.kind === 'read' && x.file ? `Reading ${f}` : x.kind === 'read' ? `Reading ${shownName(x.title)}` : x.why ? shownText(x.why) : x.kind === 'command' ? `Running ${shownName(called(x))}` : shownName(x.title)
}
/// One line of text out of Markdown.
export const flat = (t: string) => t.replace(/^#+\s*/gm, '').replace(/\*\*|`/g, '').replace(/\[([^\]]+)\]\([^)]*\)/g, '$1').replace(/\s+/g, ' ').trim()
const kilo = (n: number) => (n < 1000 ? String(n) : n < 999_500 ? `${Math.round(n / 1000)}k` : `${(n / 1e6).toFixed(1)}M`)
export const workOf = (s: Subagent) => [s.steps > 0 && count(s.steps, 'step'), s.files > 0 && count(s.files, 'file')].filter((x): x is string => !!x)
export const whatOf = (s: Subagent, t: Task) => [s.role && s.title.trim() ? shownName(s.role) : null, s.model && modelLabel(s.agent ?? t.agent, s.model, null), s.tokens !== null && `${kilo(s.tokens)} tokens`].filter((x): x is string => !!x)
export const boss = (s: Subagent, subs: Subs, t: Task) => (s.parent ? nameOf(subs.all.get(s.parent)) : agentName(s.agent ?? t.agent))
export const stateOf = (s: Subagent) => s.asks ? 'Needs you' : ({ working: 'Working', done: 'Done', failed: 'Failed', stopped: 'Stopped' })[s.state]
