import { agentName, ask, hears, modelLabel, Signal, soon, useSignal } from './store'
import { shownName, shownText } from './shown'
import { base, count } from './kit/kit'
import { called, pageLine } from './plain'
import type { Id, Problem, Subagent, Task } from './types'

/// The subagents of each task. The engine works the list out and says which one changed; nothing is counted here.

export class Subs {
  all = new Map<Id, Subagent>()
  state: 'loading' | 'ready' | 'failed' = 'loading'
  problem: Problem | null = null
  signal = new Signal()
  constructor(readonly task: Id) { this.read() }
  read() {
    if (this.state === 'failed') { this.state = 'loading'; this.signal.fire() }
    ask({ cmd: 'subagents.read', args: { task: this.task } }).then((r) => {
      if (r.is !== 'subagents') return
      // What was pushed meanwhile can be newer than the answer.
      const now = this.all; this.all = new Map()
      for (const s of r.subagents) { const n = now.get(s.id); this.all.set(s.id, n && n.seq > s.seq ? n : s) }
      for (const [id, s] of now) if (!this.all.has(id)) this.all.set(id, s)
      this.state = 'ready'; this.problem = null; this.signal.fire()
    }, (p: Problem) => { if (this.state !== 'ready') this.state = 'failed'; this.problem = p; this.signal.fire() })
  }
  put(s: Subagent) { const was = this.all.get(s.id); if (was && was.seq > s.seq) return; this.all.set(s.id, s); soon(this.signal) }
}
const known = new Map<Id, Subs>(), KEPT = 12
export function subsOf(task: Id): Subs {
  const s = known.get(task) ?? new Subs(task)
  known.delete(task); known.set(task, s)
  if (known.size > KEPT) known.delete(known.keys().next().value!)
  return s
}
export function useSubs(task: Id) { const s = subsOf(task); useSignal(s.signal); return s }
hears.add((c) => {
  // The engine started again: what it says now is what counts.
  if (!c) { for (const s of known.values()) { s.all = new Map(); s.read() } }
  else if (c.is === 'subagent') known.get(c.task)?.put(c.subagent)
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
export const whatOf = (s: Subagent, t: Task) => [s.role && s.title.trim() ? shownName(s.role) : null, s.model && modelLabel(t.agent, s.model, null), s.tokens !== null && `${kilo(s.tokens)} tokens`].filter((x): x is string => !!x)
export const boss = (s: Subagent, subs: Subs, t: Task) => (s.parent ? nameOf(subs.all.get(s.parent)) : agentName(t.agent))
export const markOf = (s: Subagent) => (s.asks ? 'ask' : s.state === 'working' ? 'work' : s.state === 'done' ? 'ready' : s.state === 'failed' ? 'fail' : 'pause') as 'ask' | 'work' | 'ready' | 'fail' | 'pause'
