import { keep, world } from './store'
import type { Id, Project, Task } from './types'
import { asked } from './works'

/// Of where a task works: what only a chat, a menu or another screen asks. works.ts still gives them on.

/// Tasks that are on their way to a copy of their own. They stop for that, and go on by themselves.
export const moving = new Set<Id>()
/// The moments that an Undo was taken back to. The engine's line in the chat doesn't say which of the two it was.
const again: string[] = keep.get('brought', [])
export const brought = {
  has: (commit?: string) => !!commit && again.includes(commit),
  add: (commit: string) => { again.push(commit); again.splice(0, again.length - 500); keep.set('brought', again) },
  drop: (commit: string) => { const i = again.lastIndexOf(commit); if (i >= 0) again.splice(i, 1); keep.set('brought', again) },
}
/// What the place of a task is called.
export const placeName = (t: Task) => world.projects.get(t.project)?.name ?? (t.project ? '' : 'Chats')

/// The branch a task began at and merges into. Null: its folder has none.
export const baseOf = (t: Task) => { const base = world.projects.get(t.project)?.base ?? null; return (base && t.from) || base }

// Undo, Commit and giving a chat a folder are only read when you use them.
const more = () => import('./folder')
/// Puts back what a task changed: everything, from one message on, or only these files. Asks nothing, unless it can't do all of it.
export const undoWork = (t: Task, from: string | null = null, files: string[] | null = null) => void more().then((m) => m.undo(t, from, files))
/// Windows asks which folder, and then the chat works there, with the files it made.
export const giveAny = (t: Task) => void more().then((m) => m.choose(t))
export const giveDropped = (t: Task, folder: string) => void more().then((m) => m.giveFolder(t, folder))
/// What others pushed comes into the branch that is open in your folder. All of it or nothing.
export const getNew = (p: Project) => void more().then((m) => m.getNew(p))
export const openCommit = (t: Task) => asked.set({ is: 'commit', task: t.id })
/// Where a change lands, said the same wherever you are asked about it.
export const landsIn = (t: Task) => (t.works === 'folder' ? 'your own folder. You can undo almost all of it afterwards.' : t.works === 'alone' ? 'the folder of this chat, where only its own files are.' : 'the task’s own copy. Your own folder stays as it is.')
