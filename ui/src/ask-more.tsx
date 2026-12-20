import { Menu } from './kit/kit'
import { piece } from './part'
import { tell } from './ask'
import { showSubs } from './subagents-open'
import { shownText } from './shown'
import { Signal, sTrouble, trouble, useSignal, world } from './store'
import type { Problem, Task } from './types'
import { go } from './ui'

/// The parts of asking that only a chat, a question card or a stopped task need. Here, so that the first script stays small.

/// The way out of a problem that a task ended with.
export const outOf = (p: Problem, t: Task) => { trouble.now = { problem: p, project: world.projects.get(t.project), folder: p.detail ?? '' }; sTrouble.fire() }
/// A plan as the agent wrote it: the words before, the numbered steps, the words after. Null when it has no list of steps.
export type PlanStep = { title: string; rest: string; file: string | null }
const numbered = /^\s{0,3}\d{1,3}[.)]\s+(.*)$/
export function planOf(text: string): { intro: string; steps: PlanStep[]; outro: string } | null {
  const lines = text.split('\n'), first = lines.findIndex((l) => numbered.test(l))
  if (first < 0) return null
  const raw: string[] = []
  let j = first
  for (; j < lines.length; j++) {
    const l = lines[j], m = numbered.exec(l)
    if (m) raw.push(m[1])
    else if (/^\s+\S/.test(l) && raw.length) raw[raw.length - 1] += ' ' + l.trim()
    else if (!l.trim() && numbered.test(lines[j + 1] ?? '')) continue
    else break
  }
  if (raw.length < 2) return null
  const steps = raw.map((t) => {
    const m = /^\*\*(.+?)\*\*[,:]?\s*(.*)$/.exec(t), title = m ? m[1] : t, rest0 = m ? m[2] : ''
    // A path at the end is the file of that step. It stands on the right, the words stay on the left.
    const f = /[:,]?\s*`([^`\s]+[./][^`\s]+)`\s*\.?$/.exec(rest0)
    return { title, rest: f ? rest0.slice(0, f.index) : rest0, file: f ? f[1] : null }
  })
  return { intro: lines.slice(0, first).join('\n').trim(), steps, outro: lines.slice(j).join('\n').trim() }
}
/// What you said about the steps of an open plan, before you answer it. The chat row and the card share it.
export type PlanEdit = { notes: Map<number, string>; out: Set<number>; editing: number | null }
export const planEdits = new Map<string, PlanEdit>(), sPlan = new Signal()
export function usePlanEdit(q: string): [PlanEdit, (f: (e: PlanEdit) => void) => void] {
  useSignal(sPlan)
  const e = planEdits.get(q) ?? { notes: new Map(), out: new Set(), editing: null }
  return [e, (f) => { const n = { notes: new Map(e.notes), out: new Set(e.out), editing: e.editing }; f(n); planEdits.set(q, n); sPlan.fire() }]
}
const Asker = piece(() => import('./subagents-planet').then((m) => m.Asker))
/// Says which subagent asks, when it isn't the agent itself.
export const AskedBy = ({ t }: { t: Task }) => t.asked_by ? <p className="asked-by"><Asker task={t.id} id={t.asked_by.helper} />Asked by the subagent <button type="button" className="link" onClick={() => { go({ at: 'chat', task: t.id }); showSubs(t.id, t.asked_by!.helper) }}>{shownText(t.asked_by.title || 'without a name')}</button></p> : null
/// Asked before work is thrown away. Not for work in your own folder: that Undo looks first, and can be taken back.
export function UndoTurn({ task, commit, files, close }: { task: Task; commit: string; files: number; close: () => void }) {
  return <Menu className="confirm" label="Undo the files" close={close} head={<p>Put {files === 1 ? 'the file' : 'all files'} back as {files === 1 ? 'it was' : 'they were'} before this message? The chat stays.</p>}
    items={[{ t: 'Put them back', icon: 'undo-2', do: () => void tell({ cmd: 'task.restore', args: { task: task.id, commit } }, 'The files are back as they were') }, { t: 'Keep them', icon: 'x' }]} />
}

