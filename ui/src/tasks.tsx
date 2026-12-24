import { Suspense } from 'react'
import { tell } from './ask'
import { count, signOf } from './kit/kit'
import { later } from './part'
import { shownText } from './shown'
import { isEarly, sAny, stoppable, Signal, sTask, sWorld, useSignal, world } from './store'
import { longDay } from './times'
import type { Id, Task } from './types'
import { baseOf, direct } from './works'
import { act, messages, openTask, point, say, view, withUndo } from './ui'

/// What you can do with a task, the same from the title, the sidebar, the overview, the search and a right click.

/// The task whose name becomes a text field as soon as its title is there.
export const renames = { id: null as Id | null }
export function rename(t: Task) {
  const v = view()
  if ('task' in v && v.task === t.id) act.rename?.()
  else { renames.id = t.id; openTask(t) }
}

/// Where a merge goes: the branch, or in a folder without Git the folder itself, by its name.
export const intoOf = (t: Task) => { const p = world.projects.get(t.project); return t.merge?.into ?? baseOf(t) ?? shownText(p?.name ?? 'your folder') }

/// After the 10 seconds the engine first checks the copy again, and only then merges.
/// It doesn't fit on the newest code, so there is nothing to merge yet. The card in the chat says the rest.
export const clashing = (t: Task) => !!t.solve && t.solve.stage !== 'solved'
export const markOf = (t: Task) => (isEarly(t.id) && t.state === 'stopped' ? 'wait' : t.state === 'ready' && clashing(t) ? 'warn' : signOf(t.state))
export const mergeNow = (t: Task, into = intoOf(t)) => (t.merge && !t.merge.started ? 'Checking…' : `Merging into ${into}…`)

/// What a task did in your own folder stays there, so deleting it loses nothing.
export const left = (t: Task) => t.lines.files > 0 && t.state !== 'merged' && !direct(t)
let asking: Task[] = []
const sAsking = new Signal()
/// The question stands with the small messages. When those can't be shown nothing is deleted, and the line that says so gets the keys.
export function ask(ts: Task[]) {
  asking = ts; sAsking.fire()
  if (ts.length && !sAsking.heard) messages().catch(() => { asking = []; point() })
}
/// Only asks first when work would go that isn't merged. Everything else just has Undo.
export function remove(ts: Task[]) {
  // The agent can have changed files while the messages were read, and then it asks after all.
  if (ts.some(left)) ask(ts); else withUndo(() => { const now = ts.map((t) => world.tasks.get(t.id) ?? t); if (now.some(left)) ask(now); else void drop(now) })
}
/// Tasks that are on their way out. A working one is stopped first, and the engine says so before it says that it's deleted.
/// Without this the task would stand there as stopped for a moment, with Continue.
const going = new Set<Id>()
const mark = (id: Id, on: boolean) => {
  const t = world.tasks.get(id)
  if (!t || !!t.deleted === on) return
  world.tasks.set(id, { ...t, deleted: on ? new Date().toISOString() : null }); sTask(id).fire(); sWorld.fire(); sAny.fire()
}
sAny.sub(() => { for (const id of going) { const t = world.tasks.get(id); if (!t) going.delete(id); else if (!t.deleted) mark(id, true) } })
export async function drop(ts: Task[]) {
  for (const t of ts) { going.add(t.id); mark(t.id, true) }
  const r = await Promise.all(ts.map((t) => tell({ cmd: 'task.delete', args: { task: t.id } })))
  // The engine has the last word: what it didn't delete comes back.
  ts.forEach((t, i) => { going.delete(t.id); if (!r[i]) mark(t.id, false) })
  const ok = ts.filter((_, i) => r[i])
  if (ok.length) say(ok.length === 1 ? `“${short(ok[0].title)}” is deleted${ok[0].works === 'alone' && ok[0].lines.files ? ', with its files' : ok[0].works === 'folder' && ok[0].lines.files ? '. Its changes stay in your folder' : ''}` : `${count(ok.length, 'task')} are deleted`, { undo: () => void bringBack(ok) })
}
export const bringBack = (ts: Task[]) => Promise.all(ts.map((t) => tell({ cmd: 'task.bring_back', args: { task: t.id } }))).then((r) => r.every((x) => !!x))
export const short = (s: string, n = 60) => (s.length > n ? s.slice(0, n - 1).trimEnd() + '…' : s)
/// Deleted tasks stay for 30 days.
export const day = (from: number) => longDay(from + 30 * 864e5)
export const goneOn = (t: Task) => day(Date.parse(t.deleted!))

export const deleteWord = (ts: Task[]) => (ts.some(stoppable) ? 'Stop and delete' : 'Delete')
/// Says what goes and what stays, before work goes that isn't merged.
const DeletingLater = later(() => import('./deleting').then((m) => ({ default: m.DeletingDialog })))
export function Deleting() { useSignal(sAsking); return asking.length ? <Suspense fallback={null}><DeletingLater asking={asking} /></Suspense> : null }
