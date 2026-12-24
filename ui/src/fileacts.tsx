import { type KeyboardEvent as Key, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { draftsIn, dropDraft, moveDrafts } from './drafts'
import { B, count, cx, Dialog, Icon, type MenuItem } from './kit/kit'
import { base, fileIcon } from './kit/more'
import { fold } from './nav-more'
import { shownName } from './shown'
import { ask, Signal, useSignal } from './store'
import { type Row, secret, type Tree, up } from './tree'
import type { Id, Problem, Task } from './types'
import { say, showFile, tabs } from './ui'

/// Making, renaming, moving and deleting files in the folders of a task. The engine checks and does it; here is what you see
/// of it. Everything can be taken back: a new name with Undo, and what was deleted is in the Recycle Bin.

const BIN = /^(Mac|Linux)/i.test(globalThis.navigator?.platform ?? '') ? 'Trash' : 'Recycle Bin'
/// Something that needs an answer first.
type Asks = { is: 'forever'; paths: string[] } | { is: 'unsaved'; paths: string[]; n: number } | { is: 'move'; paths: string[] }
const asks = new Map<Id, Asks>(), sAsks = new Signal()
const asking = (task: Id, a: Asks | null) => { if (a) asks.set(task, a); else asks.delete(task); sAsks.fire() }
const fail = (p: Problem) => say(p?.text ?? 'That didn’t work', { bad: true })
const join = (folder: string, name: string) => (folder ? `${folder}/${name}` : name)
const called = (paths: string[]) => (paths.length === 1 ? `“${shownName(base(paths[0]))}”` : count(paths.length, 'file or folder', 'files and folders'))
const within = (p: string, f: string) => p === f || p.startsWith(f + '/')
/// A folder that goes takes what is in it along.
const tops = (paths: string[]) => paths.filter((p) => !paths.some((f) => f !== p && within(p, f)))

/// Files can be changed here now: the task has a folder and isn't deleted.
export const canWork = (task: Task) => task.deleted === null && task.state !== 'merging' && !(task.works === 'alone' && !task.folder)

/// A new name for a file or folder, everywhere where the window knows it.
function renamed(t: Tree, from: string, to: string) {
  const on = (p: string) => (within(p, from) ? to + p.slice(from.length) : p), all = (s: Set<string>) => new Set([...s].map(on))
  moveDrafts(t.task, from, to); t.edits = all(t.edits); t.open = all(t.open); t.source = all(t.source); t.picked = all(t.picked); if (t.at) t.at = on(t.at)
  const f = tabs.file.get(t.task)
  if (f && within(f.path, from)) showFile(t.task, on(f.path), f.line)
}
async function move(t: Tree, pairs: [string, string][], undone = false) {
  const did: [string, string][] = []
  try { for (const [from, to] of pairs) { await ask({ cmd: 'task.rename', args: { task: t.task, from, to } }); renamed(t, from, to); did.push([from, to]) } }
  catch (e) { fail(e as Problem) }
  if (!did.length) return false
  t.again(); for (const [, to] of did) t.reveal(to); t.sig.fire()
  if (undone) { say('Back where it was'); return true }
  const [from, to] = did[0], same = up(from) === up(to)
  say(same ? `Renamed to “${shownName(base(to))}”` : `${called(did.map((x) => x[1]))} moved to ${up(to) ? shownName(base(up(to))) : 'the top folder'}`, { undo: () => void move(t, did.map(([a, b]): [string, string] => [b, a]).reverse(), true) })
  return did.length === pairs.length
}
/// Moves them into a folder. What is there already stays where it is.
export const moveInto = (t: Tree, paths: string[], folder: string) => { const l = tops(paths).filter((p) => up(p) !== folder && !within(folder, p)); return l.length ? move(t, l.map((p) => [p, join(folder, base(p))])) : Promise.resolve(false) }

export async function removeFiles(t: Tree, paths: string[], sure: { unsaved?: boolean; forever?: boolean } = {}) {
  const l = tops(paths), unsaved = l.flatMap((p) => draftsIn(t.task, p))
  if (unsaved.length && !sure.unsaved && !sure.forever) return asking(t.task, { is: 'unsaved', paths: l, n: unsaved.length })
  try {
    const r = await ask({ cmd: 'task.remove', args: { task: t.task, paths: l, forever: !!sure.forever } })
    if (r.is !== 'removed') return
    const gone = r.gone.map((g) => g.path), f = tabs.file.get(t.task), back = r.gone.flatMap((g) => (g.back ? [g.back] : []))
    for (const p of gone) { for (const d of draftsIn(t.task, p)) dropDraft(d.task, d.path); for (const e of t.edits) if (within(e, p)) t.edits.delete(e) }
    if (f && gone.some((p) => within(f.path, p))) showFile(t.task, null)
    t.picked = new Set([...t.picked].filter((p) => !gone.some((g) => within(p, g)))); if (t.at && gone.some((g) => within(t.at!, g))) t.at = null
    t.again(); t.sig.fire()
    if (gone.length) say(sure.forever ? `${called(gone)} deleted for good` : `${called(gone)} ${gone.length === 1 ? 'is' : 'are'} in the ${BIN}`, back.length ? { undo: () => void bringBack(t, back) } : {})
    for (const x of r.left.slice(0, 2)) say(`“${shownName(base(x.path))}” is still here. ${x.why}`, { bad: true })
    if (r.no_bin.length) asking(t.task, { is: 'forever', paths: r.no_bin })
  } catch (e) { fail(e as Problem) }
}
async function bringBack(t: Tree, back: Id[]) {
  try {
    const r = await ask({ cmd: 'task.remove.undo', args: { task: t.task, back } })
    if (r.is !== 'removed') return
    t.again(); for (const g of r.gone) t.reveal(g.path)
    if (r.gone.length) say(`${called(r.gone.map((g) => g.path))} ${r.gone.length === 1 ? 'is' : 'are'} back`)
    for (const x of r.left.slice(0, 2)) say(`“${shownName(base(x.path))}” didn’t come back. ${x.why}`, { bad: true })
  } catch (e) { fail(e as Problem) }
}

// ---------- names, in the place where they stand

/// The box for a name: of something new in a folder, or of what is there already.
export type Naming = { folder: string; is: 'file' | 'folder' } | { path: string }
export function beginNew(t: Tree, folder: string, is: 'file' | 'folder') { t.changed = false; t.q = ''; t.inside = false; if (folder) { t.reveal(folder + '/x') } t.naming = { folder, is }; t.sig.fire() }
export function beginRename(t: Tree, path: string) { t.naming = { path }; t.sig.fire() }
/// The folder that something new goes in: the one you are at, or around the file you are at.
export const folderAt = (r: Row | undefined) => (!r ? '' : r.folder && !r.link ? r.path : up(r.path))
/// The rows with a place for a new name, first in its folder.
export function withNew(rows: Row[], n: Naming | null): Row[] {
  if (!n || !('folder' in n)) return rows
  const i = n.folder ? rows.findIndex((r) => r.path === n.folder) : -1
  if (n.folder && i < 0) return rows
  const note = rows[i + 1]?.note === 'Empty' && rows[i + 1].depth > (rows[i]?.depth ?? -1) ? 1 : 0
  return [...rows.slice(0, i + 1), { path: join(n.folder, '\u0001'), name: '', depth: i < 0 ? 0 : rows[i].depth + 1, folder: n.is === 'folder', open: false, link: false, quiet: false, fresh: true }, ...rows.slice(i + 1 + note)]
}
export function NameBox({ t, r, style }: { t: Tree; r: Row; style: React.CSSProperties }) {
  const n = t.naming!, input = useRef<HTMLInputElement>(null), busy = useRef(false), [name, setName] = useState(r.name), [bad, setBad] = useState('')
  useLayoutEffect(() => { const i = input.current!, dot = r.folder ? -1 : r.name.lastIndexOf('.'); i.focus({ preventScroll: true }); i.setSelectionRange(0, dot > 0 ? dot : r.name.length) }, [])
  const end = (back: boolean) => { t.naming = null; t.sig.fire(); if (back) requestAnimationFrame(() => document.querySelector<HTMLElement>('.ft-r')?.focus({ preventScroll: true })) }
  const done = async (key: boolean) => {
    const to = name.trim()
    if (busy.current || t.naming !== n) return
    if (!to || to === r.name) return end(key)
    busy.current = true
    if ('path' in n) {
      if (/[\\/]/.test(to)) { busy.current = false; return key ? setBad('A name can’t have / or \\ in it.') : end(false) }
      const from = n.path, path = join(up(from), to); end(key); await move(t, [[from, path]])
      return
    }
    // `a/b.ts` makes the folder too.
    const path = join(n.folder, to.replace(/\\/g, '/'))
    try {
      await ask({ cmd: 'task.make', args: { task: t.task, path, folder: n.is === 'folder' } })
      end(key); t.again(); t.reveal(n.is === 'folder' ? path + '/x' : path); t.at = path; t.picked = new Set([path]); t.sig.fire()
      // An empty file is there to write in.
      if (n.is === 'file') { t.edits.add(path); showFile(t.task, path) }
    } catch (e) { busy.current = false; if (key) { setBad((e as Problem).text); input.current?.focus() } else { end(false); fail(e as Problem) } }
  }
  const key = (e: Key) => { e.stopPropagation(); if (e.nativeEvent.isComposing) return; if (e.key === 'Enter') { e.preventDefault(); void done(true) } else if (e.key === 'Escape') { e.preventDefault(); end(true) } }
  const what = 'path' in n ? 'New name' : n.is === 'folder' ? 'Name of the new folder' : 'Name of the new file'
  return <div className={cx('tr naming', bad && 'bad')} style={style}><Icon n={r.folder ? 'folder' : fileIcon(name || 'x')} z={16} /><input ref={input} value={name} aria-label={what} aria-invalid={!!bad} placeholder={'path' in n ? undefined : what} spellCheck={false} autoComplete="off" onChange={(e) => { setName(e.target.value); setBad('') }} onKeyDown={key} onBlur={() => void done(false)} onPointerDown={(e) => e.stopPropagation()} onClick={(e) => e.stopPropagation()} />{bad && <p role="alert">{bad}</p>}</div>
}

// ---------- the menu, dragging and questions

/// What of these can be moved or deleted. `changed`: only what changed is in view. A folder has more in it than you see
/// there, so it stays.
export const loose = (l: Row[], changed: boolean) => l.filter((x) => !x.gone && !x.link && !(changed && x.folder)).map((x) => x.path)
/// `l`: the rows it's about.
export function workItems(t: Tree, task: Task, r: Row, l: Row[], changed: boolean): MenuItem[] {
  const paths = loose(l, changed), one = l.length === 1
  if (!canWork(task) || r.gone || r.link || !paths.length) return []
  return [null, ...(one && r.folder ? [{ t: 'New file', icon: 'plus', do: () => beginNew(t, r.path, 'file') }, { t: 'New folder', icon: 'folder', do: () => beginNew(t, r.path, 'folder') }] as const : []),
    ...(one && !secret(r.path) && !changed ? [{ t: 'Rename', icon: 'pencil', r: 'F2', do: () => beginRename(t, r.path) } as const] : []),
    { t: one ? 'Move to a folder' : `Move ${paths.length} to a folder`, icon: 'arrow-right', do: () => { void t.index(); asking(t.task, { is: 'move', paths }) } },
    { t: one ? 'Delete' : `Delete ${paths.length}`, icon: 'trash', r: 'Del', red: true, do: () => void removeFiles(t, paths) }]
}
export const newItems = (t: Tree, folder: string): MenuItem[] => [{ t: 'New file', icon: 'plus', do: () => beginNew(t, folder, 'file') }, { t: 'New folder', icon: 'folder', do: () => beginNew(t, folder, 'folder') }]

/// Files that you drag over the folders go in the one below them. `end`: you let go.
let under: Element | null = null
export function dragInto(t: Tree, task: Task, paths: string[], at: { x: number; y: number } | null, end: boolean): boolean {
  const el = at && canWork(task) && !t.changed && !t.q ? document.elementFromPoint(at.x, at.y) : null, row = el?.closest<HTMLElement>('.ft-r .tr'), path = row?.dataset.path, folder = row ? (row.classList.contains('dir') ? path! : up(path ?? '')) : el?.closest('.ft-r') ? '' : null
  const fits = folder !== null && tops(paths).some((p) => up(p) !== folder && !within(folder, p)), on = fits ? (folder ? document.querySelector(`.ft-r .tr.dir[data-path="${CSS.escape(folder)}"]`) : el!.closest('.ft-r')) : null
  if (under !== on || end) { under?.classList.remove('into'); under = end ? null : on; under?.classList.add('into') }
  if (end && fits) void moveInto(t, paths, folder!)
  return fits
}

export function FileQuestions({ t }: { t: Tree }) {
  useSignal(sAsks)
  const a = asks.get(t.task), close = () => asking(t.task, null)
  if (!a) return null
  if (a.is === 'move') return <MoveBox t={t} paths={a.paths} close={close} />
  const it = a.paths.length === 1 ? 'it' : 'them'
  return a.is === 'forever'
    ? <Dialog label="Delete for good?" className="ask" close={close}><h2>Delete {called(a.paths)} for good?</h2><p>{BIN === 'Trash' ? 'Savrion can’t put this in the Trash' : 'This place has no Recycle Bin, or it doesn’t fit in there'}. When you delete {it} now, you can’t get {it} back.</p>
        <div className="acts"><B h={32} onClick={() => { close(); void removeFiles(t, a.paths, { forever: true }) }}>Delete for good</B><B data-first k="pri" h={32} keys="Esc" onClick={close}>Keep {it}</B></div></Dialog>
    : <Dialog label="Delete a file with unsaved text?" className="ask" close={close}><h2>Delete {called(a.paths)}?</h2><p>{a.n === 1 ? 'There is text you didn’t save yet' : `${a.n} files have text you didn’t save yet`}. That goes for good. The rest goes to the {BIN}.</p>
        <div className="acts"><B h={32} onClick={() => { close(); void removeFiles(t, a.paths, { unsaved: true }) }}>Delete</B><B data-first k="pri" h={32} keys="Esc" onClick={close}>Keep {it}</B></div></Dialog>
}
function MoveBox({ t, paths, close }: { t: Tree; paths: string[]; close: () => void }) {
  const [q, setQ] = useState(''), [at, setAt] = useState(0), list = useRef<HTMLDivElement>(null)
  useSignal(t.sig)
  const folders = useMemo(() => {
    const s = new Set<string>([''])
    for (const f of t.all ?? []) for (let d = up(f.path); d; d = up(d)) { if (s.has(d)) break; s.add(d) }
    for (const [d, l] of t.dirs) for (const e of l) if (e.folder && !e.link && !e.ignored) s.add(join(d, e.name))
    return [...s].filter((d) => !paths.some((p) => within(d, p)) && paths.some((p) => up(p) !== d)).sort()
  }, [t.sig.v, paths])
  const words = fold(q).split(/\s+/).filter(Boolean), found = folders.filter((f) => { const s = fold(f || 'top folder'); return words.every((w) => s.includes(w)) }), shown = found.slice(0, 300), n = Math.min(at, shown.length - 1)
  useLayoutEffect(() => { list.current?.querySelector('.on')?.scrollIntoView({ block: 'nearest' }) }, [n])
  const go = (f: string | undefined) => { if (f === undefined) return; close(); void moveInto(t, paths, f) }
  const key = (e: Key) => { if (e.nativeEvent.isComposing) return; const by = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0; if (by) { e.preventDefault(); e.stopPropagation(); setAt(Math.max(0, Math.min(shown.length - 1, n + by))) } else if (e.key === 'Enter') { e.preventDefault(); go(shown[n]) } }
  return <Dialog label="Move to a folder" className="ask mv" close={close}><h2>Move {called(paths)} to</h2>
    <div className="ft-f"><Icon n="search" z={16} /><input data-first value={q} placeholder="Find a folder" aria-label="Find a folder" spellCheck={false} role="combobox" aria-expanded aria-controls="mv-l" aria-activedescendant={n >= 0 ? `mv${n}` : undefined} onChange={(e) => { setQ(e.target.value); setAt(0) }} onKeyDown={key} /></div>
    <div ref={list} id="mv-l" className="mv-l scroll" role="listbox" aria-label="Folders">{shown.map((f, i) => <button key={f} id={`mv${i}`} type="button" tabIndex={-1} role="option" aria-selected={i === n} className={cx(i === n && 'on')} title={shownName(f)} onClick={() => go(f)}><Icon n="folder" z={16} /><span>{f ? shownName(base(f)) : 'Top folder'}</span><small>{shownName(up(f))}</small></button>)}
      {!shown.length && <p className="ft-none" role="status">{t.reading ? 'Looking' : q ? 'No folder is called that' : 'There is no other folder yet'}</p>}</div>
  </Dialog>
}
