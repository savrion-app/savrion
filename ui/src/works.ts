import { keep, needsYou, sAny, Signal, world } from './store'
import type { BranchRef, Call, Id, Problem, Project, Task, Undo, WorksIn } from './types'
import { unread } from './ui'

/// Where a task works. In a folder of yours, or without one, there is nothing to merge: what it did is simply there.
export const direct = (t: Pick<Task, 'works'>) => t.works === 'folder' || t.works === 'alone'
/// Tasks that are on their way to a copy of their own. They stop for that, and go on by themselves.
export const moving = new Set<Id>()
/// The moments that an Undo was taken back to. The engine's line in the chat doesn't say which of the two it was.
const again: string[] = keep.get('brought', [])
export const brought = {
  has: (commit?: string) => !!commit && again.includes(commit),
  add: (commit: string) => { again.push(commit); again.splice(0, again.length - 500); keep.set('brought', again) },
  drop: (commit: string) => { const i = again.lastIndexOf(commit); if (i >= 0) again.splice(i, 1); keep.set('brought', again) },
}
/// The group of chats without a project, where a list or a filter needs an id for it.
export const CHATS = ':chats'
export const groupOf = (t: Task) => t.project || CHATS
/// What the place of a task is called.
export const placeName = (t: Task) => world.projects.get(t.project)?.name ?? (t.project ? '' : 'Chats')

/// The list stays calm by itself. What is finished (merged, done or answered) keeps its place, so that you can simply go on with it,
/// and goes to Earlier overnight: on another day, at least 8 hours later, once you looked at it, and never while it's open. What
/// still needs you, works, or was stopped halfway never goes. What you open from Earlier stays there until you go on with it, and
/// then it's on top of its project. One rule for copies, folders and chats. What is pinned, put away or archived has a place of its own.
const stays = new Set<Id>(), went = new Set<Id>(), back: Record<Id, string> = keep.get('back', {})
export const earlierCutoff = (now: number) => Math.min(new Date(now).setHours(0, 0, 0, 0), now - 8 * 3.6e6)
// Reuse a task's timestamp across renders without keeping past tasks alive.
const times = new WeakMap<Task, { since: string; ms: number }>()
function since(t: Task) {
  const saved = times.get(t)
  if (saved && saved.since === t.since) return saved.ms
  const ms = Date.parse(t.since)
  times.set(t, { since: t.since, ms })
  return ms
}
/// From Earlier back on top of its project, counted from now.
function cameBack(id: Id, now: number) {
  if (!went.delete(id)) return
  for (const x of Object.keys(back)) if (!world.tasks.has(x)) delete back[x]
  back[id] = new Date(now).toISOString(); keep.set('back', back)
}
export function away(t: Task, open: Id | null, now = Date.now(), cutoff = earlierCutoff(now)): boolean {
  const over = t.state === 'merged' || ((t.state === 'done' || t.state === 'answered') && !needsYou(t))
  if (!over) { stays.delete(t.id); cameBack(t.id, now); return false }
  // Merged by you is looked at. Of the rest something can be new. Newer than the cutoff after it went: you wrote in it, also when
  // the list wasn't drawn while it worked.
  if (since(t) >= cutoff || (t.state !== 'merged' && unread(t))) { if (since(t) >= cutoff) cameBack(t.id, now); stays.add(t.id); return false }
  if (t.id === open && stays.has(t.id)) return false
  stays.delete(t.id); went.add(t.id); return true
}
/// The newest first, and what came back from Earlier counts from then.
const from = (t: Task) => back[t.id] ?? t.created
export const byTop = (a: Task, b: Task) => (from(a) < from(b) ? 1 : from(a) > from(b) ? -1 : 0)

/// Who works in this folder at the moment, so that a second task can take its own copy instead.
export const worksIn = (project: Id) => [...world.tasks.values()].find((t) => t.project === project && t.works === 'folder' && !t.deleted && (t.state === 'working' || t.state === 'starting' || t.state === 'question'))
/// "Use its own copy" is for this one task. What the project had before is kept here, and goes along with the next one.
const usual: Record<Id, Task['works']> = keep.get('usual', {})
export const usually = (project: Id) => usual[project]
export function setUsual(project: Id, works: Task['works'] | null) { if (works) usual[project] = works; else delete usual[project]; keep.set('usual', usual) }

/// The branch that the next task of a project begins at, when you picked another one than usual. Only for a task in its own copy,
/// and only once: it isn't kept, and goes when that task is there.
const begins = new Map<Id, BranchRef>()
export const beginsAt = (project: Id | undefined, works: WorksIn): BranchRef | undefined => (project && works === 'copy' ? begins.get(project) : undefined)
export function setBegins(project: Id, b: BranchRef | null) { if (b) begins.set(project, b); else begins.delete(project); sAny.fire() }
/// A new task as you picked it. Without `works` it works where the project's last one did.
export function atBranch<T extends Extract<Call, { cmd: 'task.start' }>['args']>(a: T): T {
  const from = a.from ?? beginsAt(a.project, a.works ?? world.projects.get(a.project)?.works ?? 'folder')
  return from ? { ...a, from } : a
}
/// The branch a task began at and merges into. Null: its folder has none.
export const baseOf = (t: Task) => { const base = world.projects.get(t.project)?.base ?? null; return (base && t.from) || base }

// Undo, Commit and giving a chat a folder are only read when you use them.
const more = () => import('./folder')
/// Puts back what a task changed: everything, from one message on, or only these files. Asks nothing, unless it can't do all of it.
export const undoWork = (t: Task, from: string | null = null, files: string[] | null = null) => void more().then((m) => m.undo(t, from, files))
/// What stands in the window in the middle: the files that Undo leaves or that can be yours, or a commit to look at.
type Asked = { is: 'commit'; task: Id } | { is: 'left'; task: Id; from: string | null; files: string[] | null; undo: Undo } | { is: 'new'; task: ''; project: Project; problem: Problem }
export const asked = { it: null as Asked | null, s: new Signal(), set(x: Asked | null) { this.it = x; this.s.fire() } }
/// Windows asks which folder, and then the chat works there, with the files it made.
export const giveAny = (t: Task) => void more().then((m) => m.choose(t))
export const giveDropped = (t: Task, folder: string) => void more().then((m) => m.giveFolder(t, folder))
/// What others pushed comes into the branch that is open in your folder. All of it or nothing.
export const getNew = (p: Project) => void more().then((m) => m.getNew(p))
export const openCommit = (t: Task) => asked.set({ is: 'commit', task: t.id })
/// Where a change lands, said the same wherever you are asked about it.
export const landsIn = (t: Task) => (t.works === 'folder' ? 'your own folder. You can undo almost all of it afterwards.' : t.works === 'alone' ? 'the folder of this chat, where only its own files are.' : 'the task’s own copy. Your own folder stays as it is.')
