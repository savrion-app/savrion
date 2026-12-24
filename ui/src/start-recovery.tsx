import { Suspense } from 'react'
import { later } from './part'
import { keep, Signal, useSignal } from './store'
import type { AgentKind, Effort, Setting, WorksIn } from './types'
import { say } from './ui'

// A rejected first send and a second New task draft may belong to different
// accounts. Never put them into the same editor, even after restarting.
// `kind`: first, a first message without a confirmed reply (also older copies);
// follow, words for `task`; edit, a draft another window replaced. `unreadable`: a
// scheduled draft that this version couldn't read all of. `where` and
// `at` say where and when the message went, so the view can find its task.
export type Where = { agent?: AgentKind; model?: string | null; project?: string; account?: string; effort?: Effort | null; setting?: Setting; works?: WorksIn; fake?: boolean }
export type Copy = { id?: string; revision?: string; text: string; files: string[]; source?: string; kind?: 'first' | 'follow' | 'edit'; unreadable?: boolean; at?: string; where?: Where | null; task?: string }
const key = 'draft:starting', changed = new Signal(), now = () => new Date().toISOString()
let copies: Copy[] | undefined, waiting: Copy | undefined, dirty = false
// Keep object identity for the pending send and the live follow-up callback.
// The last confirmed contents also distinguish a local edit from a stale copy.
const synced = new Map<Copy, string>()
function remember(all: Copy[]) {
  synced.clear()
  for (const copy of all) synced.set(copy, JSON.stringify(copy))
  return all
}
// Each new copy owns one key. A simultaneous save in another window can
// replace the shared list but cannot overwrite an unrelated copy.
const prefix = key + ':copy:', staged = new Set<string>()
function savedCopies(strict = false) {
  // Show readable copies even if one entry is damaged. Refuse to overwrite it.
  function parse(k: string) {
    if (!strict) return keep.get(k, undefined)
    const raw = localStorage.getItem(k)
    if (raw !== null) return JSON.parse(raw)
  }
  const list = parse(key)
  if (strict && list !== undefined && !Array.isArray(list)) throw Error()
  const seen = new Set<string>(), all: Copy[] = []
  function add(k: string) {
    if (seen.has(k)) return
    seen.add(k)
    const copy = parse(k)
    if (copy === undefined) return
    if (typeof copy?.revision === 'string' && prefix + copy.revision === k) all.push(copy)
    else if (strict) throw Error()
  }
  for (const copy of Array.isArray(list) ? list : []) {
    if (typeof copy?.revision === 'string') add(prefix + copy.revision)
    else all.push(copy)
  }
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i)
      if (k?.startsWith(prefix)) add(k)
    }
  } catch (e) { if (strict) throw e }
  return all
}
function read() {
  return copies ??= remember(savedCopies())
}
export { read as recoveryList }
function write() {
  const local = new Set(read())
  let disk: Copy[]
  try { disk = savedCopies(true) } catch { return false }
  // Apply only our changes to the latest list, also when retrying after a
  // failed write. Older copies without IDs may have identical contents.
  const retired = new Set(staged), before = new Map<string, Copy[]>()
  for (const [copy, raw] of synced) {
    const revision = JSON.parse(raw)?.revision
    if (revision) retired.add(revision)
    const group = before.get(raw)
    if (group) group.push(copy)
    else before.set(raw, [copy])
  }
  const all: Copy[] = []
  for (const item of disk) {
    if (item?.revision && staged.has(item.revision)) continue
    const known = before.get(JSON.stringify(item))?.pop()
    if (!known) all.push(item)
    else if (local.delete(known)) all.push(known)
  }
  for (const copy of local) if (synced.get(copy) !== JSON.stringify(copy)) all.push(copy)
  // A stale removal must only delete the exact revision the user saw.
  // Keep the older revision until the list write succeeds, even on a retry.
  for (const copy of all) {
    if (!copy?.revision) continue
    retired.delete(copy.revision)
    if (disk.includes(copy) || synced.get(copy) === JSON.stringify(copy)) continue
    if (!keep.set(prefix + copy.revision, copy)) return false
    staged.add(copy.revision)
  }
  if (!keep.set(key, all.length ? all : null)) return false
  for (const revision of retired) if (!keep.set(prefix + revision, null)) return false
  staged.clear()
  copies = remember(all)
  return true
}
function save() {
  const ok = write()
  dirty = !ok
  if (!ok) say('Couldn’t save an earlier draft. Copy it from New task before closing', { bad: true })
  return ok
}
function identity(id: string = crypto.randomUUID()) { return { id, revision: id } }
export const copiesSaved = () => !dirty || save(), notOnDisk = () => dirty
// Another window already owns the task's composer. Its draft can replace shared
// storage on close, so keep our unsent words outside it even after success.
export function keepFollowUp(text: string, file?: string | null, source?: string, task?: string) {
  const copy: Copy = { ...identity(), text, files: file ? [file] : [], source, kind: source ? undefined : 'follow', task, at: now() }
  read().push(copy)
  if (save()) say(source ? 'Your attachment is separate in New task. Check the destination before sending' : 'This chat opened in another window. Your follow-up is in New task', { bad: true })
  changed.fire()
  return (value: string) => {
    if (!read().includes(copy)) read().push(copy)
    copy.revision = crypto.randomUUID()
    copy.text = value
    save()
    changed.fire()
  }
}
// This draft was never sent. It must not replace a pending first-send copy.
export function keepConflict({ text, files }: Copy) {
  if (!text && !files.length) return
  read().push({ ...identity(), text, files, kind: 'edit', at: now() })
  if (save()) say('Your unsaved edits are separate in New task')
  changed.fire()
}
// A scheduled draft this version couldn't read. Keep its words here before
// the record is cleared, and say so once.
export function keepDamaged({ text, files }: { text: string; files: string[] }) {
  const copy = { ...identity(), text, files, unreadable: true }
  read().push(copy)
  if (!save()) { copies = read().filter(d => d !== copy); return false }
  say('Savrion couldn’t read an earlier scheduled draft. Its words are kept under New task', { bad: true })
  changed.fire()
  return true
}
/// `at`: null when the time isn't known (a marker from an older version). Then nobody can tell whether it went.
export function separate(first: Copy, id?: string, where?: Where | null, at: string | null = now()) {
  waiting = { ...identity(id), text: first.text, files: first.files, kind: 'first', ...(at !== null && { at }), where }
  read().push(waiting)
  return save()
}
// Sends that the engine answered in this window. Their copy surely didn't start a task.
const answered = new Set<string>()
export const answeredHere = (c: Copy) => !!c.id && answered.has(c.id)
/// `reply`: false when no answer came, as after a crash. The engine may then still be starting the task.
export function settled(ok: boolean, reply = true) {
  if (!waiting) return
  if (ok) copies = read().filter(d => d !== waiting)
  else if (reply && waiting.id) answered.add(waiting.id)
  waiting = undefined
  save()
  changed.fire()
}
export function removeCopy(copy: Copy) { copies = read().filter(d => d !== copy); save(); changed.fire() }
/// Undo of a removal. A new revision, so the retired key can't hide it.
export function addBack(copy: Copy) { read().push({ ...copy, revision: crypto.randomUUID() }); save(); changed.fire() }
export const shown = (c: Copy) => c !== waiting && typeof c?.text === 'string' && Array.isArray(c.files)
export const unsure = (c: Copy) => shown(c) && !c.source && !c.unreadable && (c.kind ?? 'first') === 'first'
// The view loads by itself, only when there is a copy. The data stays here.
// It starts loading with the app when a copy is saved, so the cards are there with the first
// picture of the screen and nothing below them moves.
let card: typeof import('./recovery-card') | undefined
const view = () => import('./recovery-card').then(m => { if (!card) { card = m; changed.fire() } return m })
const Cards = later(view), Check = later(() => view().then(m => ({ default: m.Check })))
try { if (typeof document === 'object' && localStorage.getItem(key) !== null) void view().catch(() => undefined) } catch { /* no storage */ }
export function RecoveredStarts() {
  useSignal(changed)
  const all = read().filter(shown)
  if (!all.length) return false
  return card ? <card.default all={all} /> : <Suspense fallback={null}><Cards all={all} /></Suspense>
}
/// In a chat that a first message may have started.
export function Checking({ task }: { task: string }) {
  useSignal(changed)
  if (!read().some(unsure)) return false
  return card ? <card.Check task={task} /> : <Suspense fallback={null}><Check task={task} /></Suspense>
}
export { changed as recoveryChanged }
/// New task reads its draft and destination again, as when it opens. Set while New task is on screen.
export const readNewAgain: { f?: () => void } = {}
