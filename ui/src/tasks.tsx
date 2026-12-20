import { lazy, Suspense } from 'react'
import { tell } from './ask'
import { count, type MenuItem, signOf } from './kit/kit'
import { shownText } from './shown'
import { copy } from './md'
import { busy, elsewhere, mine, sAny, shelved, stoppable, shell, Signal, sTask, sWorld, useSignal, world } from './store'
import { keyOf } from './theme'
import type { Id, Problem, Task } from './types'
import { allPinned, archive, comeBack, laterBox, pin } from './putaway'
import { goItems } from './goopen'
import { direct, giveAny } from './works'
import { act, cols, fits, go, markUnread, openTask, readTo, say, unread, view } from './ui'

/// What you can do with a task, the same from the title, the sidebar, the overview, the search and a right click.

/// The task whose name becomes a text field as soon as its title is there.
export const renames = { id: null as Id | null }
export function rename(t: Task) {
  const v = view()
  if ('task' in v && v.task === t.id) act.rename?.()
  else { renames.id = t.id; openTask(t) }
}

/// Where a merge goes: the branch, or in a folder without Git the folder itself, by its name.
export const intoOf = (t: Task) => { const p = world.projects.get(t.project); return t.merge?.into ?? p?.base ?? shownText(p?.name ?? 'your folder') }

/// After the 10 seconds the engine first checks the copy again, and only then merges.
/// It doesn't fit on the newest code, so there is nothing to merge yet. The card in the chat says the rest.
export const clashing = (t: Task) => !!t.solve && t.solve.stage !== 'solved'
export const markOf = (t: Task) => (t.state === 'ready' && clashing(t) ? 'warn' : signOf(t.state))
export const mergeNow = (t: Task, into = intoOf(t)) => (t.merge && !t.merge.started ? 'Checking…' : `Merging into ${into}…`)

/// What a task did in your own folder stays there, so deleting it loses nothing.
export const left = (t: Task) => t.lines.files > 0 && t.state !== 'merged' && !direct(t)
let asking: Task[] = []
const sAsking = new Signal()
export const ask = (ts: Task[]) => { asking = ts; sAsking.fire() }
/// Only asks first when work would go that isn't merged. Everything else just has Undo.
export function remove(ts: Task[]) { if (ts.some(left)) ask(ts); else void drop(ts) }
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
export const day = (from: number) => new Intl.DateTimeFormat('en', { day: 'numeric', month: 'long' }).formatToParts(from + 30 * 864e5).filter((p) => p.type !== 'literal').sort((a) => (a.type === 'day' ? -1 : 1)).map((p) => p.value).join(' ')
export const goneOn = (t: Task) => day(Date.parse(t.deleted!))

/// A chat without a folder can get one at any moment.
const placeRow = (t: Task): MenuItem[] => (t.works !== 'alone' ? [] : [{ t: 'Give it a folder', icon: 'folder-git-2', off: stoppable(t), r: stoppable(t) ? 'when it’s done' : undefined, do: stoppable(t) ? undefined : () => giveAny(t) }])

export const deleteWord = (ts: Task[]) => (ts.some(stoppable) ? 'Stop and delete' : 'Delete')
/// Groups by what they're about, each with the same order every time: open it, its changes, keep it tidy, its work, another
/// agent or chat, its files, and last what takes it away. A group without anything in it leaves no line behind.
export function taskItems(ts: Task[]): MenuItem[] {
  const t = ts[0], one = ts.length === 1, works = ts.filter(stoppable), waits = ts.filter((x) => x.state === 'stopped' || x.state === 'failed'), dots = ts.filter(unread), v = view()
  // Only what a task has: without changes there is nothing to read or to send, without a pull request nothing to open.
  const changed = one && t.lines.files > 0, pull = one && t.github?.pull && !t.github.merged ? t.github.pull : null
  const groups: MenuItem[][] = [
    [...(one && !('task' in v && v.task === t.id) ? [{ t: 'Open', icon: 'message-square', r: 'Enter', do: () => openTask(t) } as const] : []),
      ...(one && !mine && !t.deleted && !elsewhere(t.id) ? [
        ...(v.at === 'chat' && v.task !== t.id && !cols().includes(t.id) ? [{ t: 'Open beside', icon: 'panel-right', off: fits() < 2, r: fits() < 2 ? 'needs a wider window' : undefined, do: fits() < 2 ? undefined : () => void import('./beside').then((m) => m.place(t.id)) } as const] : []),
        ...(shell()?.windows ? [{ t: 'Open in its own window', icon: 'external-link', r: keyOf('own'), do: () => void import('./windows').then((m) => m.popOut(t.id)) } as const] : [])] : [])],
    [...(changed && !(v.at === 'review' && v.task === t.id) ? [{ t: 'Read the changes', icon: 'eye', do: () => go({ at: 'review', task: t.id }) } as const] : []),
      ...(changed && t.works === 'copy' && !busy(t) && t.state !== 'question' && t.state !== 'merging' ? [{ t: pull ? `Push to #${pull}` : 'Make a pull request', icon: 'git-merge', do: () => go({ at: 'send', task: t.id }) } as const] : []),
      ...(pull ? [{ t: `Open pull request #${pull}`, icon: 'eye', do: () => go({ at: 'pull', project: t.project, number: pull }) } as const] : [])],
    [{ t: allPinned(ts) ? 'Take off the top' : 'Pin', icon: 'pin', r: keyOf('pin'), do: () => void pin(ts) },
      ...(one ? [{ t: 'Rename', icon: 'pencil', r: keyOf('rename'), do: () => rename(t) } as const] : []),
      ...(dots.length ? [{ t: 'Mark as read', icon: 'check', do: () => dots.forEach(readTo) } as const] : ts.some((x) => !busy(x)) ? [{ t: 'Mark as unread', icon: 'circle-dot', do: () => ts.filter((x) => !busy(x)).forEach(markUnread) } as const] : []),
      ...(ts.some(shelved) ? [{ t: 'Bring back', icon: 'undo-2', do: () => void comeBack(ts) } as const] : []),
      ...(ts.some((x) => !x.put.archived) ? [{ t: 'Put away until…', icon: 'clock', r: keyOf('later'), do: () => laterBox.open(ts.filter((x) => !x.put.archived)) } as const] : [])],
    [...(works.length ? [{ t: 'Stop', icon: 'pause', r: one ? undefined : `${works.length} working`, do: () => works.forEach((x) => void tell({ cmd: 'task.stop', args: { task: x.id } })) } as const] : []),
      ...(waits.length ? [{ t: waits.every((x) => x.state === 'failed') ? 'Try again' : 'Continue', icon: 'play', r: one ? undefined : `${waits.length} stopped`, do: () => waits.forEach((x) => void tell({ cmd: 'task.continue', args: { task: x.id } })) } as const] : [])],
    one ? goItems(t) : [],
    // The task's own copy, where the agent works. Your folder is in the project menu.
    one ? [...placeRow(t), { t: t.works === 'folder' ? 'Show the folder in Explorer' : t.works === 'alone' ? 'Show its files in Explorer' : 'Show its copy in Explorer', icon: 'folder', off: t.works === 'alone' && !t.folder, r: t.works === 'alone' && !t.folder ? 'none yet' : undefined, do: t.works === 'alone' && !t.folder ? undefined : () => void shell()?.showFolder({ task: t.id }).catch((e: Problem) => say(e?.text ?? 'Couldn’t open the folder')) } as const, { t: 'Copy the title', icon: 'copy', do: () => copy(t.title) } as const] : [],
    [...(ts.some((x) => !x.put.archived) ? [{ t: works.length ? 'Stop and archive' : 'Archive', icon: 'archive', r: keyOf('archive'), do: () => void archive(ts) } as const] : []),
      { t: deleteWord(ts), icon: 'trash', red: true, r: 'Del', do: () => remove(ts) }],
  ]
  return groups.filter((g) => g.length).flatMap((g, i) => (i ? [null, ...g] : g))
}

/// Says what goes and what stays, before work goes that isn't merged.
const DeletingLater = lazy(() => import('./deleting').then((m) => ({ default: m.DeletingDialog })))
export function Deleting() { useSignal(sAsking); return asking.length ? <Suspense fallback={null}><DeletingLater asking={asking} /></Suspense> : null }
