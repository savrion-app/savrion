import { Signal } from './store'

/// A message of yours that you change ("Edit and send again"). `was` and `had`: its own words and how many files it has. `back`: its
/// files go back too. `seen`: it had the focus once.
export type Editing = { message: string; was: string; had: number; text: string; files: string[]; back: boolean; seen: boolean }
/// Those of one chat, by their message. `on`: the one whose field is open. Another one that you changed is there again with its pencil.
type Kept = { on: string | null; all: Record<string, Editing> }

/// A file can only be taken off, so their number says enough.
export const changed = (x: Editing) => x.text !== x.was || x.files.length !== x.had

const chats = new Map<string, Kept>()
const of = (task: string): Kept => chats.get(task) ?? { on: null, all: {} }
/// Without a change there is nothing to keep once another field opens.
const put = (task: string, on: string | null, all: Kept['all']) => {
  chats.set(task, { on, all: Object.fromEntries(Object.entries(all).filter(([m, x]) => m === on || changed(x))) }); editing.s.fire()
}
export const editing = {
  s: new Signal(),
  /// The one that is open in this chat.
  open(task: string): Editing | undefined { const k = of(task); return k.on === null ? undefined : k.all[k.on] },
  /// What you changed in this message, open or not.
  kept: (task: string, message: string): Editing | undefined => of(task).all[message],
  /// Opens it, or changes the one that is open.
  set(task: string, x: Editing) { put(task, x.message, { ...of(task).all, [x.message]: x }) },
  /// Sent, cancelled or in the box.
  done(task: string, message: string) { const { on, all } = of(task), { [message]: _, ...rest } = all; put(task, on === message ? null : on, rest) },
}
