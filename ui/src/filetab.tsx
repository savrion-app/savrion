import { openHere } from './browse'
import { type CSSProperties, type KeyboardEvent as Key, type PointerEvent as Press, type ReactNode, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from 'react'
import { isNow, Preview, writingOf } from './preview'
import { B, cx, Icon, Mark, Menu, type MenuItem } from './kit/kit'
import { base, dir, fileIcon, Over, Pm } from './kit/more'
import { copy } from './md'
import { fold } from './nav-more'
import { Ghost } from './panel'
import { inCopy } from './pics'
import { shown, shownName } from './shown'
import { busy, drop, shell, useSignal, world } from './store'
import { findIn, type Row, rowsOf, rowsOfChanged, secret, type Tree, treeOf, up } from './tree'
import type { FileChange, Id, Problem, Task } from './types'
import { act, go, medium, panelWidth, say, scale, showFile, tabs, useUi } from './ui'
import { direct, undoWork } from './works'
import { keyOf } from './theme'
import { editAt } from './goto'
import { InFiles } from './searchtext'
import { kindOf, openOwn } from './see'
import { draftsIn, loadDrafts, sDrafts } from './drafts'
import { beginRename, canWork, dragInto, FileQuestions, folderAt, loose, NameBox, newItems, removeFiles, withNew, workItems } from './fileacts'
import './filetab.css'

/// The Files part of the panel: the folders of the task's copy and, next to it, the file you opened. Only the rows in view are
/// drawn, so 100,000 files scroll like ten.

const ROW = 28
export default function Files({ task, files }: { task: Task; files: FileChange[] | null }) {
  const t = treeOf(task.id)
  useSignal(t.sig); useUi()
  // Too narrow for both: then the open file takes the place of the folders. Not measured, because the panel glides to its width.
  const small = medium() || (!tabs.big && panelWidth(588) < 500 * scale())
  const changes = useMemo(() => new Map((files ?? []).map((f) => [f.path, f])), [files]), open = tabs.file.get(task.id)
  // The folders with the first changes are open, so that you see at once where the work is.
  if (!t.began && files) { t.began = true; for (const f of files.slice(0, 12)) for (let d = up(f.path); d; d = up(d)) t.open.add(d); if (t.on) t.again() }
  // A chat without a project gets its folder with its first file, and a task can go on in another folder.
  const began = useRef(task.folder)
  useEffect(() => { if (began.current !== task.folder) { began.current = task.folder; t.bad.clear(); t.again() } }, [task.folder])
  useEffect(() => t.begin(), [t])
  // A file that the chat named shows in the folders too.
  useEffect(() => { if (open && !t.q && t.at !== open.path) { t.at = open.path; t.picked = new Set([open.path]); t.reveal(open.path); t.sig.fire() } }, [open?.n])
  // The box to find something isn't there next to an open file when there's room for one. What isn't saved is kept.
  useEffect(() => { if (small && open && (tabs.focus === 'files' || tabs.focus === 'text')) showFile(task.id, null) })
  return <div className={cx('ft', small && 'one')}>
    {!(small && open) && <Side t={t} task={task} files={files ?? []} changes={changes} alone={!open} />}
    {open && <Preview key={open.path} t={t} task={task} open={open} change={changes.get(open.path)} back={small} add={() => addToMessage(task.id, [open.path])} />}
  </div>
}

/// A file as a whole path, the way a message names it: in your own folder, or in the task's copy.
const wholeOf = (task: Id, path: string) => inCopy(task, path, world.tasks.get(task)?.folder)
export function addToMessage(task: Id, paths: string[]) {
  const ok = paths.filter((p) => !secret(p)), whole = ok.map((p) => wholeOf(task, p)).filter((p) => p !== null)
  if (ok.length < paths.length) say('A file with secrets can’t go with a message', { bad: true })
  if (whole.length) drop.f?.(whole, false)
}

function Side({ t, task, files, changes, alone }: { t: Tree; task: Task; files: FileChange[]; changes: Map<string, FileChange>; alone: boolean }) {
  const box = useRef<HTMLDivElement>(null), input = useRef<HTMLInputElement>(null), [, again] = useReducer((n: number) => n + 1, 0), [menu, setMenu] = useState<{ x: number; y: number; row: Row | null } | null>(null), typed = useRef({ s: '', at: 0 }).current, inFiles = useRef<((e: Key) => void) | null>(null)
  const inside = t.inside, q = inside ? '' : t.q.trim(), v = t.sig.v, changed = t.changed && files.length > 0
  const rows = useMemo((): Row[] => q ? findIn(changed ? files.map((f) => ({ path: f.path, low: fold(f.path) })) : t.all ?? [], q).map((p) => ({ path: p, name: base(p), depth: 0, folder: false, open: false, link: false, quiet: false, gone: changes.get(p)?.state === 'removed' })) : changed ? rowsOfChanged(files, t.shut) : withNew(rowsOf(t), t.naming), [q, v, changed, files])
  const work = canWork(task), unsaved = new Set(draftsIn(task.id).map((d) => d.path)); const elsewhere = [...unsaved].filter((x) => x !== tabs.file.get(task.id)?.path).sort(); useSignal(sDrafts); useEffect(() => { void loadDrafts() }, [])
  const around = useMemo(() => { const s = new Set<string>(); for (const f of files) for (let d = up(f.path); d; d = up(d)) s.add(d); return s }, [files])
  const place = useMemo(() => new Map(rows.map((r, i) => [r.path, i])), [rows])
  const k = ROW * scale(), at = t.at === null ? -1 : place.get(t.at) ?? -1, now = writingOf(task)

  // ---------- what is drawn
  const win = useRef({ a: 0, b: 40 }).current
  const range = () => { const b = box.current; if (!b) return false; const a = Math.max(0, (Math.floor(b.scrollTop / k) & ~3) - 8), z = (Math.ceil((b.scrollTop + b.clientHeight) / k) | 3) + 9, c = a !== win.a || z !== win.b; win.a = a; win.b = z; return c }
  const hold = useRef<{ path: string; y: number } | null>(null)
  const note = () => { const b = box.current; if (!b) return; const i = Math.floor(b.scrollTop / k), r = rows[i]; hold.current = r ? { path: r.path, y: i * k - b.scrollTop } : null; if (!q) t.top = b.scrollTop }
  useLayoutEffect(() => { if (inside) return; box.current!.scrollTop = t.top; const ro = new ResizeObserver(() => { if (range()) again() }); ro.observe(box.current!); return () => ro.disconnect() }, [inside])
  // Something came or went above what you look at: the same rows stay under your eyes.
  useLayoutEffect(() => {
    const h = hold.current, b = box.current
    if (!b) return
    const i = h && !q && b.scrollTop > 0 ? place.get(h.path) : undefined
    if (i !== undefined) { const y = i * k - b.scrollTop - h!.y; if (y) b.scrollTop += y }
    note()
  }, [rows])
  useLayoutEffect(() => { if (range()) again() })
  const see = (i: number) => { const b = box.current; if (!b) return; if (i * k < b.scrollTop) b.scrollTop = i * k; else if ((i + 1) * k > b.scrollTop + b.clientHeight) b.scrollTop = (i + 1) * k - b.clientHeight }
  useLayoutEffect(() => { if (at >= 0 && !q) see(at) }, [t.at, at >= 0, changed])
  useLayoutEffect(() => { if (box.current) box.current.scrollTop = q ? 0 : t.top }, [q])
  useEffect(() => { if (tabs.focus === 'files' || tabs.focus === 'text') { look(tabs.focus === 'text'); tabs.focus = null; input.current!.focus(); input.current!.select() } })

  // ---------- what you do
  const show = (r: Row) => { if (r.gone) act.change?.(r.path); else showFile(task.id, r.path) }
  const flip = (r: Row) => { if (changed) { if (!t.shut.delete(r.path)) t.shut.add(r.path); t.sig.fire() } else t.fold(r.path, !r.open) }
  const take = (r: Row) => { if (r.link) say('This is a link to another place, so it doesn’t open here'); else if (r.folder) flip(r); else show(r) }
  const pick = (i: number, e: { ctrlKey?: boolean; shiftKey?: boolean } = {}) => {
    const r = rows[i]
    if (!r || r.note !== undefined) return
    if (e.shiftKey) { const a = place.get(t.from ?? t.at ?? r.path) ?? i; t.picked = new Set(rows.slice(Math.min(a, i), Math.max(a, i) + 1).filter((x) => x.note === undefined).map((x) => x.path)) }
    else if (e.ctrlKey) { t.picked = new Set(t.picked); if (!t.picked.delete(r.path)) t.picked.add(r.path); t.from = r.path } else { t.picked = new Set([r.path]); t.from = r.path }
    t.at = r.path; see(i); t.sig.fire()
  }
  const mine = (r: Row) => (t.picked.has(r.path) && t.picked.size > 1 ? rows.filter((x) => t.picked.has(x.path)) : [r])
  const paths = (r: Row) => mine(r).map((x) => x.path).join('\n')
  const foldAll = () => { if (changed) { t.shut = new Set(rows.filter((r) => r.folder).map((r) => r.path)); t.sig.fire() } else t.foldAll() }
  const find = (s: string) => { t.q = s; if (s.trim() && !t.inside) void t.index(); t.sig.fire() }
  const look = (inside: boolean) => { if (t.inside === inside) return; t.inside = inside; find(t.q) }

  /// The next row that isn't a note such as "Empty".
  const next = (i: number, d: number) => { let n = Math.max(0, Math.min(rows.length - 1, i)); while (rows[n]?.note !== undefined && rows[n + d]) n += d; return n }
  const key = (e: Key) => {
    const r = rows[at], c = e.key, l = c.toLowerCase(), page = Math.max(1, Math.floor(box.current!.clientHeight / k) - 1), mod = e.ctrlKey || e.altKey
    const did = (f: () => void) => { e.preventDefault(); e.stopPropagation(); f() }
    if (e.ctrlKey && !e.altKey && !e.shiftKey && l === 'f') return did(() => { input.current!.focus(); input.current!.select() })
    if (r && l === 'c' && ((e.ctrlKey && !e.altKey && !e.shiftKey) || (e.shiftKey && e.altKey && !e.ctrlKey))) return did(() => copy(paths(r)))
    if (e.ctrlKey && !e.altKey && c === 'ArrowLeft') return did(foldAll)
    if (r && work && !mod && !e.shiftKey && c === 'F2' && !r.gone && !r.link && !changed && !secret(r.path)) return did(() => beginRename(t, r.path))
    if (r && work && !mod && !e.shiftKey && c === 'Delete') return did(() => { const l = loose(mine(r), changed); if (l.length) void removeFiles(t, l) })
    if (r && (c === 'ContextMenu' || (c === 'F10' && e.shiftKey))) return did(() => { const b = box.current!.querySelector(`[data-n="${at}"]`)?.getBoundingClientRect(); if (b) setMenu({ x: b.left + 30, y: b.bottom, row: r }) })
    if (mod) return
    const to = c === 'ArrowDown' ? next(at + 1, 1) : c === 'ArrowUp' ? next(at < 0 ? rows.length - 1 : at - 1, -1) : c === 'Home' ? next(0, 1) : c === 'End' ? next(rows.length - 1, -1) : c === 'PageDown' ? next(at + page, 1) : c === 'PageUp' ? next(at - page, -1) : -1
    if (to >= 0) return did(() => pick(to, { shiftKey: e.shiftKey }))
    if (c === 'ArrowRight' && r) return did(() => { if (r.folder && !r.open) flip(r); else if (r.folder && rows[at + 1]?.depth > r.depth) pick(next(at + 1, 1)) })
    if (c === 'ArrowLeft' && r) return did(() => { if (r.folder && r.open) flip(r); else { const p = rows.slice(0, at).findLastIndex((x) => x.depth < r.depth); if (p >= 0) pick(p) } })
    if (c === 'Enter' && r) return did(() => { if (!r.folder && !r.gone && !r.link) tabs.focus = 'file'; take(r) })
    // Space shows the file and leaves you here, to look through several.
    if (c === ' ' && r) return did(() => take(r))
    if (c === '*' && r) return did(() => { const d = up(r.path); if (!changed) for (const x of t.dirs.get(d) ?? []) if (x.folder && !x.link && !x.ignored) t.fold(d ? `${d}/${x.name}` : x.name, true) })
    // Letters go to the next name that begins with them.
    if (c.length === 1 && rows.length) did(() => {
      const fresh = performance.now() - typed.at > 800; typed.s = fresh ? c : typed.s + c; typed.at = performance.now()
      const w = fold(typed.s), same = [...w].every((x) => x === w[0]), want = same ? w[0] : w, from = fresh || same ? at + 1 : Math.max(0, at)
      for (let n = 0; n < rows.length; n++) { const i = (from + n) % rows.length; if (rows[i].note === undefined && fold(rows[i].name).startsWith(want)) return pick(i) }
    })
  }
  const search = (e: Key) => {
    if (e.nativeEvent.isComposing) return
    if (e.key === 'Escape' && (t.q || inside)) { e.preventDefault(); e.stopPropagation(); if (t.q) find(''); else look(false) }
    else if (inside) inFiles.current?.(e)
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); e.stopPropagation(); if (q) pick(Math.max(0, Math.min(rows.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1)))); else { box.current!.focus(); if (at < 0) pick(next(0, 1)) } }
    else if (e.key === 'Enter' && q && rows.length) { e.preventDefault(); e.stopPropagation(); pick(Math.max(0, at)); show(rows[Math.max(0, at)]) }
  }
  const items = (r: Row): MenuItem[] => {
    const l = mine(r), many = l.length > 1, dirty = l.filter((x) => changes.has(x.path)).map((x) => x.path), f = changes.get(r.path), alive = l.filter((x) => !x.gone).map((x) => x.path), fail = (p: Problem) => say(p?.text ?? 'That didn’t work', { bad: true })
    const one: MenuItem[] = many ? [] : [
      ...(r.folder ? [{ t: r.open ? 'Fold' : 'Open', icon: 'folder', do: () => flip(r) } as const] : r.gone || r.link ? [] : [{ t: 'Open', icon: 'eye', r: 'Enter', do: () => show(r) } as const]),
      ...(f ? [{ t: 'Show changes', icon: 'file-diff', do: () => act.change?.(r.path) }, { t: 'Read all changes', icon: 'list-checks', do: () => go({ at: 'review', task: task.id, file: r.path }) }] as const : []),
      ...(r.folder || r.gone || r.link ? [] : [...(/\.html?$/i.test(r.path) ? [...(shell()?.browser ? [{ t: 'Open next to the chat', icon: 'globe', do: () => openHere({ path: r.path }) } as const] : []), { t: 'Open in your browser', icon: 'external-link', do: () => void shell()?.openEditor({ task: task.id, path: r.path, own: true }).catch(fail) } as const] : []), ...(kindOf(r.path) || /\.(png|jpe?g|gif|webp|bmp|ico|avif)$/i.test(r.path) ? (kindOf(r.path) === 'page' ? [] : [{ t: 'Open in its own program', icon: 'external-link', do: () => openOwn(task.id, r.path) } as const]) : [{ t: 'Open in editor', icon: 'external-link', do: () => void editAt(task.id, r.path, { changed: !!f && f.state !== 'added' }) } as const])]),
      ...(r.gone || r.link ? [] : [{ t: 'Show in folder', icon: 'folder', do: () => void shell()?.showFolder({ task: task.id, path: r.path }).catch(fail) } as const]), null]
    return [...one, { t: many ? `Copy ${l.length} paths` : 'Copy path', icon: 'copy', r: 'Shift Alt C', do: () => copy(paths(r)) },
      ...(alive.length && act.focus ? [{ t: alive.length > 1 ? `Add ${alive.length} to message` : 'Add to message', icon: 'message-square', do: () => addToMessage(task.id, alive) } as const] : []),
      // Only where the work is in your own folder at once. A copy has its own Undo, for a whole message.
      ...(direct(task) && task.deleted === null && dirty.length ? [null, { t: dirty.length > 1 ? `Undo ${dirty.length} files` : 'Undo this file', icon: 'undo-2', off: busy(task), do: () => undoWork(task, null, dirty) } as const] : []),
      ...workItems(t, task, r, l, changed)]
  }

  const draw = (r: Row, i: number): ReactNode => {
    const y = { transform: `translateY(${i * k}px)`, '--at': r.depth } as CSSProperties
    if (r.note !== undefined) return <div key={r.path} className="tr note" style={y}>{r.note === 'Loading' ? <Late /> : r.note}</div>
    if (r.fresh || (t.naming && 'path' in t.naming && t.naming.path === r.path)) return <NameBox key={r.path} t={t} r={r} style={y} />
    const f = changes.get(r.path), has = r.folder && around.has(r.path), on = t.picked.has(r.path)
    return <div key={r.path} id={`tr${i}`} data-n={i} data-path={r.path} role={q ? 'option' : 'treeitem'} aria-level={q ? undefined : r.depth + 1} aria-expanded={r.folder ? r.open : undefined} aria-selected={on} style={y}
      className={cx('tr', r.folder && 'dir', on && 'on', i === at && 'at', (f || has) && 'ch', r.quiet && 'quiet', r.gone && 'gone')} title={shownName(r.path) + (r.link ? ', a link to another place' : r.gone ? ', deleted' : '')}
      onPointerDown={(e) => drag(e, task.id, () => mine(r).filter((x) => !x.gone).map((x) => x.path), (l, at, end) => dragInto(t, task, l, at, end))} onClick={(e) => { pick(i, e); if (!e.ctrlKey && !e.shiftKey) take(r) }}
      onContextMenu={(e) => { e.preventDefault(); e.stopPropagation(); if (!t.picked.has(r.path)) pick(i); setMenu({ x: e.clientX, y: e.clientY, row: r }) }}>
      <Icon n={r.folder ? 'chevron-right' : r.link ? 'arrow-right' : fileIcon(r.name)} z={16} className={r.folder ? 'tw' : undefined} />
      <span className="tr-n">{shownName(r.name)}{q && <small>{shownName(dir(r.path))}</small>}</span>
      {unsaved.has(r.path) && <small>not saved</small>}
      {isNow(now, r.path) ? <Mark s="work" z={12} /> : f ? (f.added || f.removed ? <Pm a={f.added} d={f.removed} /> : <small>{f.state === 'added' ? 'new' : f.state === 'removed' ? 'deleted' : f.state}</small>) : has && !r.open ? <i className="tr-c" role="img" aria-label="has changes" /> : null}
    </div>
  }
  const none = task.works === 'alone' && !task.folder
  const all = t.all && !t.reading ? ` ${t.all.length.toLocaleString('en')}` : ''
  return <section className={cx('ft-t', alone && 'alone')} aria-label="Files">
    <div className="ft-f"><Icon n="search" z={16} /><input ref={input} value={t.q} placeholder={inside ? 'Find text in all files' : 'Find a file'} aria-label={inside ? 'Find text in all files' : 'Find a file'} spellCheck={false} autoComplete="off" role="combobox" aria-expanded={!!q || inside} aria-controls="ft-rows" aria-activedescendant={q && at >= 0 ? `tr${at}` : undefined} onFocus={() => { if (q) void t.index() }} onChange={(e) => find(e.target.value)} onKeyDown={search} />
      {t.q ? <button type="button" className="chip-x" aria-label="Clear" onClick={() => { find(''); input.current!.focus() }}><Icon n="x" z={13} /></button> : inside ? null : (changed ? rows.some((r) => r.folder && r.open) : t.open.size > 0) ? <button type="button" className="chip-x" aria-label="Fold all folders" title="Fold all folders" onClick={foldAll}><Icon n="fold-vertical" z={14} /></button> : null}
      {work && !t.q && !inside && <button type="button" className="chip-x" aria-label="New file or folder" title="New file or folder" aria-haspopup="menu" onClick={(e) => { const b = e.currentTarget.getBoundingClientRect(); setMenu({ x: b.left, y: b.bottom + 4, row: null }) }}><Icon n="plus" z={14} /></button>}</div>
    {(t.q || inside) && <div className="seg" role="radiogroup" aria-label="Where to look">{([[false, 'Names', keyOf('files')], [true, 'Text in files', keyOf('text')]] as const).map(([c, s, k]) => <button key={s} type="button" role="radio" aria-checked={inside === c} title={k ? `${s}, ${k}` : s} onClick={() => { look(c); input.current!.focus() }}>{s}</button>)}</div>}
    {inside ? <InFiles t={t} keys={inFiles} /> : <>
    {!t.q && files.length > 0 && <div className="seg" role="radiogroup" aria-label="Which files">{([[true, `${files.length.toLocaleString('en')} changed`], [false, `All${all}`]] as const).map(([c, s]) => <button key={String(c)} type="button" role="radio" aria-checked={changed === c} onClick={() => { t.changed = c; t.sig.fire() }}>{s}</button>)}</div>}
    {!q && elsewhere.length > 0 && <button type="button" className="ft-u" onClick={() => showFile(task.id, elsewhere[0])}><i className="tr-c" />{elsewhere.length === 1 ? `${shownName(base(elsewhere[0]))} isn’t saved yet` : `${elsewhere.length} files aren’t saved yet`}</button>}
    <div ref={box} id="ft-rows" className="ft-r scroll bare" tabIndex={0} role={q ? 'listbox' : 'tree'} aria-label={q ? 'Found files' : 'Files of this task'} aria-multiselectable={!q || undefined} aria-activedescendant={at >= 0 ? `tr${at}` : undefined} onContextMenu={(e) => { if (!work || q || e.target instanceof HTMLInputElement) return; e.preventDefault(); setMenu({ x: e.clientX, y: e.clientY, row: null }) }} onKeyDown={key} onScroll={() => { note(); if (range()) again() }} onFocus={(e) => { if (at < 0 && rows.length && e.target.matches(':focus-visible')) pick(next(0, 1)) }}>
      <Over><div style={{ height: rows.length * k, position: 'relative' }}>{rows.slice(win.a, win.b).map((r, n) => draw(r, win.a + n))}</div></Over>
      {q && !rows.length && <p className="ft-none" role="status">{t.reading ? <><Mark s="work" z={12} />Looking</> : `No file is called “${shown(q)}”`}</p>}
      {!q && !changed && !t.dirs.has('') && (none ? <p className="ft-none">Files this chat makes appear here.</p> : t.bad.has('') ? <div className="ft-none"><span>{t.bad.get('')}</span><B h={26} onClick={() => { t.bad.delete(''); t.again() }}>Try again</B></div> : <Ghost n={6} />)}
      {!q && !changed && t.dirs.get('')?.length === 0 && <p className="ft-none">{task.works === 'alone' ? 'Files this chat makes appear here.' : 'This project has no files yet.'}</p>}
    </div>
    {q && rows.length > 0 && t.reading && <p className="ft-busy" role="status"><Mark s="work" z={12} />Still looking</p>}</>}
    {menu && <Menu className="at" label={menu.row ? shownName(menu.row.name) : 'New'} style={{ left: menu.x, top: menu.y }} items={menu.row ? items(menu.row) : newItems(t, menu.row === null && at >= 0 && t.picked.size ? folderAt(rows[at]) : '')} close={() => setMenu(null)} />}
    <FileQuestions t={t} />
  </section>
}
/// Only says that something loads when it takes a moment.
function Late() { const [on, set] = useState(false); useEffect(() => { const i = setTimeout(() => set(true), 300); return () => clearTimeout(i) }, []); return on ? <>Loading</> : null }

/// Drags files to the message box. The window takes every drag that the browser starts, so this is done by hand.
/// `into`: over the folders it can go in one of them. No place: it's over.
function drag(e: Press, task: Id, of: () => string[], into: (list: string[], at: { x: number; y: number } | null, end: boolean) => boolean) {
  if (e.button || e.ctrlKey || e.shiftKey || e.pointerType === 'touch') return
  const x = e.clientX, y = e.clientY; let ghost: HTMLElement | null = null, list: string[] = [], over = false
  const target = (m: PointerEvent) => !!document.elementFromPoint(m.clientX, m.clientY)?.closest('.chat')
  const mv = (m: PointerEvent) => {
    if (!ghost) {
      if (Math.hypot(m.clientX - x, m.clientY - y) < 6) return
      list = of(); if (!list.length) return end()
      ghost = document.createElement('div'); ghost.className = 'ft-ghost'; ghost.textContent = list.length > 1 ? `${list.length} files` : shownName(base(list[0])); document.body.append(ghost); document.documentElement.classList.add('ft-drag')
    }
    ghost.style.transform = `translate(${m.clientX + 12}px, ${m.clientY + 10}px)`
    const o = target(m); if (o !== over) { over = o; drop.f?.(null, o) }
    into(list, m, false)
  }
  const end = () => { if (ghost) into(list, null, true); removeEventListener('pointermove', mv); removeEventListener('pointerup', done); removeEventListener('pointercancel', end); removeEventListener('keydown', esc, true); if (over) drop.f?.(null, false); over = false; document.documentElement.classList.remove('ft-drag'); ghost?.remove() }
  const done = (m: PointerEvent) => {
    const was = !!ghost, hit = was && target(m); end()
    // Letting go isn't a click on the row it began on.
    if (was) { const no = (c: Event) => { c.stopPropagation(); c.preventDefault() }; addEventListener('click', no, { capture: true, once: true }); setTimeout(() => removeEventListener('click', no, true)) }
    if (hit) addToMessage(task, list); else if (was) into(list, m, true)
  }
  const esc = (c: KeyboardEvent) => { if (c.key === 'Escape' && ghost) { c.preventDefault(); c.stopPropagation(); end() } }
  addEventListener('pointermove', mv); addEventListener('pointerup', done); addEventListener('pointercancel', end); addEventListener('keydown', esc, true)
}
