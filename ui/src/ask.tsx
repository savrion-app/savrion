import { appShortcut } from './command'
import { giveBack } from './composer'
import { ask, Signal, sTrouble, trouble, world } from './store'
import { piece } from './part'
import type { Given, Problem, Reply, Task } from './types'
import { say, speak, unsayAs } from './ui'

/// Sends something and shows in plain words what went wrong, if it did. `own`: shows a plain problem itself, in place,
/// instead of a note at the bottom. A problem with a way out is still asked.
export function tell(call: Parameters<typeof ask>[0], done?: string, own?: (p: Problem) => void): Promise<Reply | null> {
  unsayAs(againOf(call))
  return ask(call).then((r) => { if (done) say(done); if (call.cmd === 'task.answer') answered(call.args); return r },
    async (p: Problem) => own && !outs.includes(p.kind) ? (own(p), null) : await wayOut(p, call, () => void tell(call, done, own)) ? tell(call, done, own) : null)
}
const outs: Problem['kind'][] = ['git_missing', 'git_untrusted', 'folder_gone']
/// No answer came, because Savrion's engine restarted in between. What was sent may have arrived all the same.
export const unanswered = (p: Problem | null) => p?.kind === 'engine_restarted'
/// These set something to a value, or only read or stop, so doing them twice changes nothing more. When one fails, the
/// small words offer to try again. A message or a new task isn't here: the message box keeps that text.
const again = new Set(['task.set', 'task.pin', 'task.archive', 'task.later', 'task.goes_on', 'task.stop', 'task.program.stop', 'task.checks.stop', 'task.move.cancel', 'subagent.stop',
  'auto.on', 'auto.stop', 'agents.check', 'plugins.check', 'queue.hold', 'project.setup.set', 'project.checks.set', 'away.set', 'awake.set', 'again.set', 'agents.new.set', 'cap.set'])
/// One offer to try again per thing it is about. Anything new you do with that thing takes the old offer away, so a late
/// press can't undo what you chose after it.
const againOf = (call: Parameters<typeof ask>[0]) => { const a = call.args as { task?: string; id?: string; project?: string } | undefined; return 'again ' + (a?.task ?? a?.id ?? a?.project ?? call.cmd) }
/// Some problems have a way out. Then that is asked instead of only said.
function wayOut(problem: Problem, call: Parameters<typeof ask>[0], retry: () => void) {
  if (problem.kind !== 'git_missing' && problem.kind !== 'git_untrusted' && problem.kind !== 'folder_gone') {
    say(problem.text, { bad: true, ...(again.has(call.cmd) && { act: { t: 'Try again', do: retry }, as: againOf(call) }) }); return false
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

/// A card that just came up doesn't take an answer for a moment, so a key that was meant for something else never decides.
export const GUARD = 600

/// The plan in the chat. As long as it waits for you, each step has Comment and Leave out.
export const PlanRow = piece(() => import('./plan').then((m) => m.PlanRow))

export type Asking = { pick: number; arrows: (d: 1 | -1) => boolean; enter: () => void; words: (text: string) => Promise<boolean> }
/// The card with a question stands in question.tsx. main.tsx reads it early, so that it's there before the first question.
export const QuestionCard = piece(() => import('./question').then((m) => m.QuestionCard))

/// Stopped or failed: what happened, what is kept, and what you can do.
export const HaltCard = piece(() => import('./halt').then((m) => m.HaltCard))

// Ctrl Z takes the answer back on every screen, as long as there is no text of your own to undo.
addEventListener('keydown', (e) => {
  if (!appShortcut(e) || !e.ctrlKey || e.shiftKey || e.altKey || e.key.toLowerCase() !== 'z' || !canUndo()) return
  const t = e.target as HTMLElement
  if (t.closest?.('input,textarea') && (t as HTMLTextAreaElement).value) return
  e.preventDefault(); e.stopPropagation(); if (!e.repeat) void undoAnswer()
}, true)

export const undoMerge = (t: Task) => void ask({ cmd: 'task.merge.undo', args: { task: t.id } }).then(() => say('Nothing was merged', { as: 'merge' }), (p: Problem) => say(p.text, { bad: true }))
/// The line of a task that is ready, merging or merged stands in merge.tsx.
export const NextStep = piece(() => import('./merge').then((m) => m.NextStep), ({ task, beside }) => (task.state === 'merged' || (!beside && (task.state === 'ready' || task.state === 'merging')) ? <div className={task.state === 'merged' ? 'strip quiet' : 'strip'} /> : null))
export { allOf, alone, doingOf, halt, partOf, toTool, useGiven, useLeft, useOnce } from './ask-cards'
