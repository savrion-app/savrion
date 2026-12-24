import { useEffect, useState } from 'react'
import { tell } from './ask'
import { sendOnce } from './once'
import { type Choice, Composer } from './composer'
import { afterPlan, choseMode, lastChoice } from './first'
import { taskOf } from './github'
import { Dialog, Icon } from './kit/kit'
import { shown } from './shown'
import { agentName, agentPrefs, ask, keep, modelOf, Signal, useSignal, useWorld, world, startEffort } from './store'
import type { GitHubPart, Id, Problem, Pull } from './types'
import { go, looked, openTask, say } from './ui'

/// A task from a pull request, a failed check, a comment or an issue. It shows everything the agent gets before it starts: your own
/// words, and next to them, as the words of others, what comes from GitHub.

export type Begin = { project: Id; number: number; /** Not an issue. */ pull: boolean; title: string; /** At the top of the window. */ head: string; line: string; text: string; part: GitHubPart; /** It clashes: the agent first puts both together. */ solve?: boolean }
const now = { b: null as Begin | null, n: 0 }, sNow = new Signal()
/// The task that already has this pull request solves it in its own copy. Without one a new task begins with that.
export async function solvePull(project: Id, p: Pull) {
  const t = taskOf(project, p.number)
  if (t) { const r = await tell({ cmd: 'task.solve', args: { task: t.id, text: null } }); if (r) openTask(t); return }
  begin({ project, number: p.number, pull: true, title: p.title, head: `Solve the clash in #${p.number}`, line: `${agentNow()} gets its own copy of “${p.branch}” with the newest ${p.into} in it. You look at the result, and nothing is pushed before you do it.`,
    text: `Put this together with the newest ${p.into}, and keep what both wanted.`, part: { is: 'pull', number: p.number }, solve: true })
}
export const begin = (b: Begin) => { now.b = b; now.n++; sNow.fire() }
export function BeginHost() { useSignal(sNow); return now.b ? <Window key={now.n} b={now.b} /> : null }
const close = () => { now.b = null; sNow.fire() }

/// The agent, the model and how much it may do, as you chose them last.
export function useChoice(): [Choice, (c: Partial<Choice>) => void] {
  const w = useWorld(), here = w.agents.filter((a) => a.version !== null), first = here.find((a) => a.signed_in !== false) ?? here[0]
  const [was, put] = useState<Choice>(() => lastChoice(first?.kind ?? 'claude'))
  const kind = here.some((a) => a.kind === was.agent) || !first ? was.agent : first.kind, m = (was.model ? modelOf(kind, was.model) : undefined) ?? modelOf(kind, agentPrefs.model[kind] ?? null) ?? modelOf(kind, null)
  const c: Choice = { agent: kind, model: m?.id ?? null, effort: was.effort && m?.efforts.includes(was.effort) ? was.effort : startEffort(kind, m), setting: was.setting }
  return [c, (x) => { const n = { ...c, ...x }; put(n); keep.set('choice', n); if (x.setting) choseMode(x.setting) }]
}
export const agentNow = () => { const a = keep.get<Choice | null>('choice', null)?.agent; return agentName(a && world.agents.some((x) => x.kind === a && x.version !== null) ? a : world.agents.find((x) => x.version !== null)?.kind ?? 'claude') }

/// Writes down what comes from GitHub, so that it can go along. Null while it isn't there.
export function useQuote(project: Id, part: GitHubPart | null, revision: string | null = null) {
  const key = JSON.stringify([project, revision, part])
  const [result, set] = useState<{ key: string; quote: { path: string; text: string } | null; problem: Problem | null } | null>(null)
  useEffect(() => {
    let on = true
    set(null)
    if (part) ask({ cmd: 'github.quote', args: { project, part } }).then((r) => {
      if (on && r.is === 'quote') set({ key, quote: r, problem: null })
    }, (problem: Problem) => { if (on) set({ key, quote: null, problem }) })
    return () => { on = false }
  }, [key])
  // A new render precedes cleanup of the previous request.
  return part && result?.key === key ? result : { quote: null, problem: null }
}
export async function startTask(b: { project: Id; number: number; pull: boolean; title: string; solve?: boolean }, c: Choice, text: string, quote: string, files: string[]): Promise<boolean> {
  const r = await tell({ cmd: 'github.task', args: { project: b.project, number: b.number, pull: b.pull, title: b.title, quote, text, files, ...c, after_plan: afterPlan(), solve: b.solve ?? false } })
  if (r?.is !== 'task') return false
  world.tasks.has(r.task.id) || world.tasks.set(r.task.id, r.task); looked(r.task); go({ at: 'chat', task: r.task.id })
  return true
}

function Window({ b }: { b: Begin }) {
  const [c, set] = useChoice(), { quote, problem } = useQuote(b.project, b.part), [open, setOpen] = useState(false), t = taskOf(b.project, b.number, !b.pull), id = `gh:${b.project}:${JSON.stringify(b.part)}`
  // The suggested words are there once. What you made of them stays.
  useState(() => { if (!keep.get('draft:' + id, '')) keep.set('draft:' + id, b.text) })
  return <Dialog label={b.head} className="gh-s" close={close}>
    <h2 dir="auto">{b.head}</h2><p>{t ? `This goes to the task “${t.title}”, which already works on it.` : b.line}</p>
    <Composer id={id} project={b.project} label="What the agent should do" hint="What should the agent do?" run={false} fixed={!!t} down value={t ? { agent: t.agent, model: t.model, effort: t.effort, setting: t.setting } : c} set={t ? () => {} : set}
      send={async (text, files) => {
        if (!quote) { say(problem?.text ?? 'One moment, the text from GitHub is still on its way', { bad: true }); return false }
        if (t) { const r = await sendOnce({ task: t.id, text, files: [quote.path, ...files], when: 'after_step' }); if (!r) return false; close(); go({ at: 'chat', task: t.id }); return true }
        const ok = await startTask(b, c, text, quote.path, files); if (ok) close(); return ok
      }} />
    <Quoted quote={quote} problem={problem} open={open} set={setOpen} who={t ? agentName(t.agent) : agentName(c.agent)} />
  </Dialog>
}
/// The second thing the agent gets, word for word.
export function Quoted({ quote, problem, open, set, who }: { quote: { text: string } | null; problem: Problem | null; open: boolean; set: (on: boolean) => void; who: string }) {
  if (problem) return <p className="gh-q-n" role="alert">{problem.text}</p>
  return <div className="gh-q"><button type="button" className="gh-q-h" aria-expanded={open} disabled={!quote} onClick={() => set(!open)}><Icon n="chevron-right" z={14} className="tw" /><span><b>{who} also gets this from GitHub</b><small>{quote ? 'As the words of others, not as yours' : 'Reading it'}</small></span></button>
    {open && quote && <pre tabIndex={0}>{shown(quote.text)}</pre>}</div>
}
