import { keep, Signal } from './store'

/// A message of yours that you change ("Edit and send again"). `was` and `had`: its own words and how many files it has. `back`: its
/// files go back too. `seen`: it had the focus once.
export type Editing = { message: string; was: string; had: number; text: string; files: string[]; back: boolean; seen: boolean }
/// Those of one chat, by their message. `on`: the one whose field is open. Another one that you changed is there again with its pencil.
/// `away`: its message left the chat, because you went back to an earlier one. The field comes back with that part.
type Kept = { on: string | null; all: Record<string, Editing>; away?: boolean }

/// A file can only be taken off, so their number says enough.
export const changed = (x: Editing) => x.text !== x.was || x.files.length !== x.had

/// What you changed stands beside the draft of its chat, so a restart, a crash and a window of its own leave it alone (boxOf in
/// windows.tsx, unsentText in updates.ts). The draft in the box never sees it.
const keyOf = (task: string) => `draft:${task}:edit`
const stored = (task: string) => { try { return localStorage.getItem(keyOf(task)) } catch { return null } }
const text = (x: unknown) => typeof x === 'string'
function read(v: string | null): Kept {
  const all: Kept['all'] = {}
  let on: unknown = null, away = false
  try {
    const k = JSON.parse(v ?? 'null') as Partial<Kept> | null; on = k?.on; away = k?.away === true
    for (const [m, x] of Object.entries(k?.all ?? {})) if (x?.message === m && text(x.was) && text(x.text) && typeof x.had === 'number' && Array.isArray(x.files) && x.files.every(text)) all[m] = { ...x, back: x.back !== false, seen: true }
  } catch { /* Not readable, so there is nothing to show. */ }
  return { on: typeof on === 'string' && all[on] ? on : null, all, away }
}
/// The text of files that isn't written yet: writes it now and says whether that worked, or null when nothing waits. Only there once a file was opened to change (drafts.ts).
/// What can't be written it says once a minute, and with `every` each time. `only`: this window has a text that isn't written, so nothing may restart it by itself.
/// `again`: reads the ones of this chat again, because another window could change them.
export const lastWords: { write?: (every?: boolean) => Promise<boolean> | null; only?: () => boolean; again?: (task: string) => void } = {}
/// Whether a field with changes stands open. A quiet update waits for that one, and not for what nobody sees: that is still there after it.
export const inView = (v: string | null) => { const k = read(v); return k.on !== null && !k.away }
/// `v`: what the storage had then. Another window may have changed it since, and then that counts.
const chats = new Map<string, { v: string | null; it: Kept }>()
/// Chats whose changes didn't fit. Only this window has them.
const full = new Set<string>()
const of = (task: string): Kept => {
  const v = stored(task); let k = chats.get(task)
  if (k?.v !== v || !k) chats.set(task, k = { v, it: read(v) })
  return k.it
}
const put = (task: string, on: string | null, all: Kept['all'], away = false) => {
  // Without a change there is nothing to keep once another field opens.
  const mine = Object.fromEntries(Object.entries(all).filter(([, x]) => changed(x))), some = Object.keys(mine).length > 0
  if (keep.set(keyOf(task), some ? { on: on !== null && mine[on] ? on : null, all: mine, ...(away && { away }) } : null)) full.delete(task); else full.add(task)
  chats.set(task, { v: stored(task), it: { on, all: on !== null && all[on] ? { ...mine, [on]: all[on] } : mine, away } }); editing.s.fire()
}
export const editing = {
  s: new Signal(),
  /// The one that is open in this chat.
  open(task: string): Editing | undefined { const k = of(task); return k.on === null ? undefined : k.all[k.on] },
  /// What you changed in this message, open or not.
  kept: (task: string, message: string): Editing | undefined => of(task).all[message],
  /// Opens it, or changes the one that is open.
  set(task: string, x: Editing) { put(task, x.message, { ...of(task).all, [x.message]: x }) },
  /// Its message leaves the chat, or its field stands there again.
  away(task: string, away: boolean) { const k = of(task); if (k.on !== null && !!k.away !== away) put(task, k.on, k.all, away) },
  /// Sent, cancelled or in the box.
  done(task: string, message: string) { const { on, all } = of(task), { [message]: _, ...rest } = all; put(task, on === message ? null : on, rest) },
  /// Whether all of it is written down, in this chat or in every one. Tries once more if it isn't.
  saved(task?: string) { for (const t of [...full]) if (!task || t === task) { const { on, all, away } = of(t); put(t, on, all, away) } return task ? !full.has(task) : !full.size },
  /// The window of this chat closed and gave what stood in it. That counts, also when it can't be written down here.
  back(task: string, draft?: Record<string, string> | null) {
    lastWords.again?.(task)
    chats.delete(task); full.delete(task)
    const v = draft?.[keyOf(task)]
    if (draft && v === undefined) keep.set(keyOf(task), null)
    else if (v !== undefined && v !== stored(task)) { chats.set(task, { v: stored(task), it: read(v) }); full.add(task) }
    this.s.fire()
  },
}
