import { appShortcut } from './command'
import { useEffect, useRef, useState } from 'react'
import { base, Menu } from './kit/kit'
import { giveBack } from './composer'
import { ask, shell, Signal, sTrouble, trouble, useSignal, world } from './store'
import { piece } from './part'
import { shown, shownName, shownText } from './shown'
import { showSubs } from './subagents-open'
import type { Given, Problem, Question, Reply, Task } from './types'
import { go, say, speak, unsayAs } from './ui'

/// Sends something and shows in plain words what went wrong, if it did.
export function tell(call: Parameters<typeof ask>[0], done?: string): Promise<Reply | null> {
  unsayAs(againOf(call))
  return ask(call).then((r) => { if (done) say(done); if (call.cmd === 'task.answer') answered(call.args); return r },
    async (p: Problem) => await wayOut(p, call, () => void tell(call, done)) ? tell(call, done) : null)
}
/// These set something to a value, or only read or stop, so doing them twice changes nothing more. When one fails, the
/// small words offer to try again. A message or a new task isn't here: the message box keeps that text.
const again = new Set(['task.set', 'task.pin', 'task.archive', 'task.later', 'task.goes_on', 'task.stop', 'task.program.stop', 'task.checks.stop', 'task.move.cancel', 'subagent.stop',
  'auto.on', 'auto.stop', 'agents.check', 'plugins.check', 'queue.hold', 'project.setup.set', 'project.checks.set', 'away.set', 'awake.set', 'cap.set'])
/// One offer to try again per thing it is about. Anything new you do with that thing takes the old offer away, so a late
/// press can't undo what you chose after it.
const againOf = (call: Parameters<typeof ask>[0]) => { const a = call.args as { task?: string; id?: string; project?: string } | undefined; return 'again ' + (a?.task ?? a?.id ?? a?.project ?? call.cmd) }
/// The way out of a problem that a task ended with.
export const outOf = (p: Problem, t: Task) => { trouble.now = { problem: p, project: world.projects.get(t.project), folder: p.detail ?? '' }; sTrouble.fire() }
/// Some problems have a way out. Then that is asked instead of only said.
function wayOut(problem: Problem, call: Parameters<typeof ask>[0], retry: () => void) {
  if (problem.kind !== 'git_missing' && problem.kind !== 'git_untrusted' && problem.kind !== 'folder_gone') {
    say(problem.text, again.has(call.cmd) ? { act: { t: 'Try again', do: retry }, as: againOf(call) } : {}); return false
  }
  const a = call.args as { project?: string; task?: string; folder?: string }, project = world.projects.get(a.project ?? world.tasks.get(a.task ?? '')?.project ?? '')
  const prompt = { problem, project, folder: a.folder ?? project?.folder ?? '' }
  if (problem.kind === 'folder_gone' || (call.cmd !== 'project.add' && call.cmd !== 'project.move')) { trouble.now = prompt; sTrouble.fire(); return false }
  // Keep the original folder picker waiting for its project. Closing or replacing the prompt cancels the retry.
  return new Promise<boolean>((resolve) => {
    const pending = { ...prompt, again: () => { off(); resolve(true) } }
    const off = sTrouble.sub(() => { if (trouble.now !== pending) { off(); resolve(false) } })
    trouble.now = pending; sTrouble.fire()
  })
}

/// Runs only once at a time, so that a second press does nothing until the reply is there, and what it changed is on the screen.
export function useOnce(): [boolean, (f: () => Promise<unknown>) => void] {
  const [on, setOn] = useState(false), now = useRef(false)
  return [on, (f) => { if (now.current) return; now.current = true; setOn(true); void f().finally(() => setTimeout(() => { now.current = false; setOn(false) }, 400)) }]
}

/// The last answer, wherever you gave it. For 6 seconds you can take it back.
const SECONDS = 6
export const lately = { question: '', task: '', until: 0, given: [] as Given[] }, sLately = new Signal()
function answered(a: { task: string; question: string; given: Given[] }) {
  Object.assign(lately, a, { until: Date.now() + SECONDS * 1000 }); sLately.fire()
  setTimeout(() => sLately.fire(), SECONDS * 1000 + 20)
}
export const canUndo = (q?: string) => Date.now() < lately.until && (!q || q === lately.question)
export async function undoAnswer() {
  const { task, question, given } = lately
  lately.until = 0; sLately.fire()
  const r = await tell({ cmd: 'task.answer.undo', args: { task, question } })
  if (!r) return
  // Words you typed as the answer are yours to change.
  const words = given.at(-1)?.text
  if (words) {
    // Only with the question open again they count as its answer.
    for (let i = 0; i < 20 && !world.tasks.get(task)?.question; i++) await new Promise((r) => setTimeout(r, 50))
    setTimeout(() => giveBack(task, words, []), 60)
  }
  if (r.is === 'text') say(r.text); else speak('Your answer is taken back. The question is open again')
}

// What was chosen for the first parts, while a later part is still open. The chat, the overview and the search share it.
const begun = new Map<string, Given[]>(), sBegun = new Signal(), none: Given[] = []
export function useGiven(q: Question): [Given[], (g: Given[]) => void] {
  useSignal(sBegun)
  return [begun.get(q.id) ?? none, (g) => { begun.set(q.id, g); sBegun.fire() }]
}
export const partOf = (q: Question) => Math.min(begun.get(q.id)?.length ?? 0, q.parts.length - 1)
/// Of a tool's form: these are an answer by themselves, also where more than one can be chosen.
export const alone = (id: string) => id === 'decline' || id === 'skip'
/// All answers so far. A tool's form is refused as a whole, so then the other parts aren't asked.
export const allOf = (q: Question, given: Given[], g: Given) => (g.answers.includes('decline') ? q.parts.map(() => g) : [...given, g])
/// After an answer to a tool: it has it already, so nothing can take it back. And a page opens when you said yes to that.
/// Only our own adapter makes answers with these names; an agent can't.
export const toTool = (q: Question, g: Given) => {
  if (q.kind !== 'choice' || !q.parts[0]?.answers.some((a) => a.id === 'decline')) return
  lately.until = 0; sLately.fire()
  const url = g.answers[0] === 'open-page' ? q.parts[0].answers.find((a) => a.id === 'open-page')?.line : null
  if (url && /^https:\/\//.test(url)) shell()?.openUrl(url)
}
/// A card that just came up doesn't take an answer for a moment, so a key that was meant for something else never decides.
export const GUARD = 600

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
/// Text with `code` in it, as the agent wrote it. Plan steps and what you said about them.
export const inline = (t: string) => t.split(/(`[^`]+`)/).map((x, i) => (x.startsWith('`') && x.endsWith('`') && x.length > 2 ? <code key={i}>{shown(x.slice(1, -1))}</code> : shown(x)))

/// The plan in the chat. As long as it waits for you, each step has Comment and Leave out.
export const PlanRow = piece(() => import('./plan').then((m) => m.PlanRow))

const Asker = piece(() => import('./subagents-planet').then((m) => m.Asker))
/// Says which subagent asks, when it isn't the agent itself.
export const AskedBy = ({ t }: { t: Task }) => t.asked_by ? <p className="asked-by"><Asker task={t.id} id={t.asked_by.helper} />Asked by the subagent <button type="button" className="link" onClick={() => { go({ at: 'chat', task: t.id }); showSubs(t.id, t.asked_by!.helper) }}>{shownText(t.asked_by.title || 'without a name')}</button></p> : null
export type Asking = { pick: number; arrows: (d: 1 | -1) => boolean; enter: () => void; words: (text: string) => Promise<boolean> }
/// The card with a question stands in question.tsx. main.tsx reads it early, so that it's there before the first question.
export const QuestionCard = piece(() => import('./question').then((m) => m.QuestionCard))

/// Asked before work is thrown away. Not for work in your own folder: that Undo looks first, and can be taken back.
export function UndoTurn({ task, commit, files, close }: { task: Task; commit: string; files: number; close: () => void }) {
  return <Menu className="confirm" label="Undo the files" close={close} head={<p>Put {files === 1 ? 'the file' : 'all files'} back as {files === 1 ? 'it was' : 'they were'} before this message? The chat stays.</p>}
    items={[{ t: 'Put them back', icon: 'undo-2', do: () => void tell({ cmd: 'task.restore', args: { task: task.id, commit } }, 'The files are back as they were') }, { t: 'Keep them', icon: 'x' }]} />
}

/// Stopped or failed: what happened, what is kept, and what you can do.
/// Why it stopped is said once. When the engine wrote it in the chat, the card doesn't repeat it.
export const halt = (who: string, doing: string | null, why?: string | null, p?: Problem | null) =>
  why ? `${who} stopped` : p?.kind === 'engine_restarted' ? p.text : `You stopped ${who}${doing ? ` while it ${doing}` : ''}`
export const HaltCard = piece(() => import('./halt').then((m) => m.HaltCard))

// Ctrl Z takes the answer back on every screen, as long as there is no text of your own to undo.
addEventListener('keydown', (e) => {
  if (!appShortcut(e) || !e.ctrlKey || e.shiftKey || e.altKey || e.key.toLowerCase() !== 'z' || !canUndo()) return
  const t = e.target as HTMLElement
  if (t.closest?.('input,textarea') && (t as HTMLTextAreaElement).value) return
  e.preventDefault(); e.stopPropagation(); if (!e.repeat) void undoAnswer()
}, true)

/// The 10 seconds before a merge. Counts by itself, so that nothing else is drawn again.
export function useLeft(until: string | undefined) {
  const [, tick] = useState(0), end = until ? Date.parse(until) : 0
  useEffect(() => { if (!until) return; const t = setInterval(() => tick((n) => n + 1), 200); return () => clearInterval(t) }, [until])
  return Math.max(0, end - Date.now())
}
export const undoMerge = (t: Task) => void ask({ cmd: 'task.merge.undo', args: { task: t.id } }).then(() => say('Nothing was merged', { as: 'merge' }), (p: Problem) => say(p.text))
/// The line of a task that is ready, merging or merged stands in merge.tsx.
export const NextStep = piece(() => import('./merge').then((m) => m.NextStep), ({ task, beside }) => (task.state === 'merged' || (!beside && (task.state === 'ready' || task.state === 'merging')) ? <div className={task.state === 'merged' ? 'strip quiet' : 'strip'} /> : null))
export const doingOf = (kind: string, file: string | null) => kind === 'edit' && file ? `wrote ${shownName(base(file))}` : kind === 'command' ? 'ran a command' : kind === 'read' ? 'was reading' : null
