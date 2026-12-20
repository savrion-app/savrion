import { B } from './kit/kit'
import { keep, Signal, useSignal } from './store'
import { say } from './ui'

// A rejected first send and a second New task draft may belong to different
// accounts. Never put them into the same editor, even after restarting.
type Copy = { id?: string; revision?: string; text: string; files: string[]; source?: string; unreadable?: boolean }
const key = 'draft:starting', changed = new Signal()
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
  if (!ok) say('Couldn’t save an earlier draft. Copy it from New task before closing')
  return ok
}
function identity(id: string = crypto.randomUUID()) { return { id, revision: id } }
export const copiesSaved = () => !dirty || save()
// Another window already owns the task's composer. Its draft can replace shared
// storage on close, so keep our unsent words outside it even after success.
export function keepFollowUp(text: string, file?: string | null, source?: string) {
  const copy = { ...identity(), text, files: file ? [file] : [], source }
  read().push(copy)
  if (save()) say(source ? 'Your attachment is separate in New task. Check the destination before sending' : 'This chat opened in another window. Your follow-up is in New task')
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
  read().push({ ...identity(), text, files })
  if (save()) say('Your unsaved edits are separate in New task')
  changed.fire()
}
// A scheduled draft this version couldn't read. Keep its words here before
// the record is cleared, and say so once.
export function keepDamaged({ text, files }: { text: string; files: string[] }) {
  const copy = { ...identity(), text, files, unreadable: true }
  read().push(copy)
  if (!save()) { copies = read().filter(d => d !== copy); return false }
  say('Savrion couldn’t read an earlier scheduled draft. Its words are kept under New task')
  changed.fire()
  return true
}
export function separate(first: Copy, id?: string) {
  waiting = { ...identity(id), text: first.text, files: first.files }
  read().push(waiting)
  return save()
}
export function settled(ok: boolean) {
  if (!waiting) return
  if (ok) copies = read().filter(d => d !== waiting)
  waiting = undefined
  save()
  changed.fire()
}
export function removeCopy(copy: Copy) { copies = read().filter(d => d !== copy); save(); changed.fire() }
export function RecoveredStarts() {
  useSignal(changed)
  const all = read()
  return <>{all.map((copy, i) => copy !== waiting && typeof copy?.text === 'string' && Array.isArray(copy.files) &&
    <details key={typeof copy.revision === 'string' ? copy.revision : i} data-recovered-start className="first-r">
      <summary>{typeof copy.source === 'string' ? 'Unsent attachment · ' + copy.source : copy.unreadable === true ? 'Earlier scheduled draft · Savrion couldn’t read all of it' : 'Earlier draft · Check whether the task started before sending again'}</summary>
      {copy.text && <textarea readOnly aria-label="Earlier draft" value={copy.text} rows={3} style={{ width: '100%', userSelect: 'text' }} />}
      {copy.files.map((file, n) => <p key={n}>{typeof file === 'string' ? file : 'Unreadable attachment path'}</p>)}
      <B k="gho" onClick={() => removeCopy(copy)}>Remove this copy</B>
    </details>)}</>
}
