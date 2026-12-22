import { tell } from './ask'
import { count } from './kit/kit'
import { keep, shelved, Signal, world } from './store'
import type { Id, LaterUntil, Put, Task } from './types'
import { say, view } from './ui'

/// Pin, Archive and Put away until: what the menus, the keys and the search need at once. The window itself is in later.tsx.

/// Open with the tasks to put away, or with none for only the list.
export const laterBox = { of: null as Id[] | null, s: new Signal(), open(ts: Task[]) { this.of = ts.map((t) => t.id); this.s.fire() }, close() { this.of = null; this.s.fire() } }
/// Everything that is out of the way. What comes back first stands on top, and the archive at the end.
export function shelf(): Task[] {
  const at = (t: Task) => (t.put.archived ? 'c' : t.put.later?.until ?? (t.put.later?.ci ? 'a' : 'b')), up = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0)
  return [...world.tasks.values()].filter((t) => !t.deleted && shelved(t)).sort((a, b) => up(at(a), at(b)) || up(b.put.archived ?? b.put.later?.at ?? '', a.put.archived ?? a.put.later?.at ?? ''))
}

/// The chats you closed or put away, the newest last, for the key that opens the last one again (`reopenKey` in windows.tsx). Kept for
/// every window together, also after a restart. `at`: where it stood beside the others.
export type Shut = { id: Id; how: 'away' | 'beside' | 'window'; at?: number }
export const shutList = () => keep.get<Shut[]>('shut', [])
export const noteShut = (more: Shut[]) => { if (more.length) keep.set('shut', [...shutList().filter((x) => !more.some((y) => y.id === x.id)), ...more].slice(-20)) }

const quote = (ts: Task[]) => { const [t] = ts; return ts.length > 1 ? `${count(ts.length, 'task')} are` : `“${t.title.length > 60 ? t.title.slice(0, 59).trimEnd() + '…' : t.title}” is` }
/// What is asked for, for each task. Undo puts each back where it was.
async function each(ts: Task[], call: (t: Task) => Promise<unknown>, said: string, back: (t: Task, was: Put) => Promise<unknown>, away = false) {
  const was = new Map(ts.map((t) => [t.id, t.put])), r = await Promise.all(ts.map(call)), ok = ts.filter((_, i) => r[i])
  if (away) noteShut(ok.map((t) => ({ id: t.id, how: 'away' })))
  if (ok.length) say(`${quote(ok)} ${said}`, { undo: () => ok.forEach((t) => void back(t, was.get(t.id)!)) })
  return ok.length === ts.length
}
const set = {
  pin: (t: Task, pinned: boolean) => tell({ cmd: 'task.pin', args: { task: t.id, pinned } }),
  archive: (t: Task, archived: boolean) => tell({ cmd: 'task.archive', args: { task: t.id, archived } }),
  later: (t: Task, later: LaterUntil | null) => tell({ cmd: 'task.later', args: { task: t.id, later } }),
}
const before = (t: Task, was: Put) => {
  const l = was.later, over = l?.until && Date.parse(l.until) <= Date.now()
  return was.archived ? set.archive(t, true) : l && !over ? set.later(t, { until: l.limit ? null : l.until, limit: l.limit, ci: l.ci }) : t.put.archived || world.tasks.get(t.id)?.put.archived ? set.archive(t, false) : set.later(t, null)
}
/// All of them pinned: then they come off. Else all of them go on top.
export const allPinned = (ts: Task[]) => ts.every((t) => t.put.pinned)
export const pin = (ts: Task[]) => { const on = !allPinned(ts), list = ts.filter((t) => t.put.pinned !== on); return each(list, (t) => set.pin(t, on), on ? 'pinned' : 'not pinned anymore', (t) => set.pin(t, !on)) }
export const archive = (ts: Task[]) => each(ts.filter((t) => !t.put.archived), (t) => set.archive(t, true), 'in the archive', before, true)
export const putAway = (ts: Task[], later: LaterUntil, said: string) => each(ts, (t) => set.later(t, later), `put away ${said}`, before, true)
export const comeBack = (ts: Task[]) => each(ts.filter(shelved), (t) => (t.put.archived ? set.archive(t, false) : set.later(t, null)), 'back', before)

/// What a key is about: the tasks you selected, the one that has the focus in a list, or else the one that is open.
/// `order`: the chats in the sidebar from the top, for Ctrl 1 to 9.
export const chosen = { all: (): Task[] => [], order: (): Id[] => [] }
export function aimed(): Task[] {
  const all = chosen.all(), el = document.activeElement?.closest<HTMLElement>('[data-key],[data-row]'), id = el?.dataset.key ?? el?.dataset.row, v = view()
  const t = (id && world.tasks.get(id)) || ('task' in v && v.task ? world.tasks.get(v.task) : undefined)
  return all.length && (!t || all.includes(t) || !id) ? all : t && !t.deleted ? [t] : []
}
