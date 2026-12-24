import { lastWords } from './editkept'
import { Signal, world } from './store'
import type { Id, TextForm } from './types'

/// Text of files that isn't saved yet. It's kept in the browser's own database, which has room for large files, so it's still
/// there after you close the file, the chat or the app.
export type Draft = {
  task: Id; path: string; text: string
  /// What was in the file when you began. Null: there was no file anymore.
  state: string | null
  form: TextForm; at: number
}
const all = new Map<string, Draft>(), late = new Map<string, number>()
export const sDrafts = new Signal()
/// Something can't be kept: then only saving keeps it.
export const drafts = { bad: false }
const key = (task: Id, path: string) => `${task} ${path}`
const LONG = 60 * 24 * 3600_000

let opened: Promise<IDBDatabase> | null = null
const open = () => (opened ??= new Promise((yes, no) => {
  const r = indexedDB.open('unsaved', 1)
  r.onupgradeneeded = () => r.result.createObjectStore('drafts')
  r.onsuccess = () => { r.result.onclose = () => { opened = null }; yes(r.result) }
  r.onerror = r.onblocked = () => { opened = null; no(r.error) }
}))
async function change(f: (s: IDBObjectStore) => void) {
  const db = await open()
  await new Promise<void>((yes, no) => { const t = db.transaction('drafts', 'readwrite'); f(t.objectStore('drafts')); t.oncomplete = () => yes(); t.onerror = t.onabort = () => no(t.error) })
}
/// Texts that could not be written, so only this window has them.
const lost = new Set<string>()
/// False: these words aren't kept.
async function put(k: string) {
  clearTimeout(late.get(k)); late.delete(k)
  const d = all.get(k)
  try { await change((s) => (d ? s.put({ ...d }, k) : s.delete(k))); lost.delete(k); if (drafts.bad) { drafts.bad = false; sDrafts.fire() } return true }
  catch { if (d) lost.add(k); else lost.delete(k); if (d && !drafts.bad) { drafts.bad = true; sDrafts.fire() } return !d }
}

let read: Promise<void> | null = null, first = true, turn = 0
/// Chats that had a window of their own and are here again. What was typed or saved there counts, not what this window still remembers.
const back = new Set<Id>()
/// Reads them once, and those of a chat that comes back once more. Those of a task that has been gone for two months go.
/// Nothing is forgotten before the reading worked, and only the newest reading counts.
const load = async (): Promise<void> => {
  const mine = ++turn
  try {
    const db = await open(), got = await new Promise<Draft[]>((yes, no) => { const r = db.transaction('drafts').objectStore('drafts').getAll(); r.onsuccess = () => yes(r.result as Draft[]); r.onerror = () => no(r.error) })
    if (mine !== turn) return read!
    for (const [k, d] of all) if (back.has(d.task) && !late.has(k) && !lost.has(k)) all.delete(k)
    for (const d of got) {
      if (!first && !back.has(d.task)) continue
      const k = key(d.task, d.path); if (world.ready && !world.tasks.has(d.task) && Date.now() - d.at > LONG) void put(k); else if (!all.has(k)) all.set(k, d)
    }
    const again = back.size > 0; first = false; back.clear(); if (got.length || again) sDrafts.fire()
  } catch { if (mine !== turn) return read!; drafts.bad = true; sDrafts.fire() }
}
export const loadDrafts = () => (read ??= load())
/// An editor waits for loadDrafts before it opens, so it never sees the time in between.
lastWords.again = (task) => { if (read) { back.add(task); read = load() } }

export const draftOf = (task: Id, path: string) => all.get(key(task, path))
/// The ones of a file, or of everything in a folder. '' is all of them.
export const draftsIn = (task: Id, path = '') => [...all.values()].filter((d) => d.task === task && (!path || d.path === path || d.path.startsWith(path + '/')))
export function keepDraft(d: Draft) {
  const k = key(d.task, d.path), fresh = !all.has(k)
  all.set(k, d)
  if (!late.has(k)) late.set(k, window.setTimeout(() => void put(k), 300))
  if (fresh) sDrafts.fire()
}
export function dropDraft(task: Id, path: string) { const k = key(task, path); if (all.delete(k)) { void put(k); sDrafts.fire() } }
/// A file or a folder has another name now.
export function moveDrafts(task: Id, from: string, to: string) {
  for (const d of draftsIn(task, from)) { const path = to + d.path.slice(from.length); dropDraft(task, d.path); keepDraft({ ...d, path }) }
}
/// Everything that still waits a moment, at once.
export const flushDrafts = () => Promise.all([...late.keys()].map(put))
lastWords.write = () => (late.size ? flushDrafts().then((a) => a.every(Boolean)) : null)
addEventListener('pagehide', () => void flushDrafts())
document.addEventListener('visibilitychange', () => { if (document.hidden) void flushDrafts() })
