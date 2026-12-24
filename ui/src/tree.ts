import { useLayoutEffect, useState } from 'react'
import { base, dir } from './kit/more'
import type { Naming } from './fileacts'
import { fold } from './nav-more'
import { ask, hears, Signal, world } from './store'
import type { Change, FileAt, FileChange, Id, Problem, TreeEntry } from './types'

/// What the Files part knows of a task's copy. A folder is read when you open it, and from then on the engine says when it
/// changes. Nothing here draws.

/// The engine hears what isn't on the screen anymore. When that fails there is nothing to do about it.
const closed = (task: Id, folder: string) => void ask({ cmd: 'task.tree.close', args: { task, folder } }).catch(() => {})

export type Row = { path: string; name: string; depth: number; folder: boolean; open: boolean; link: boolean; quiet: boolean; note?: string; gone?: boolean; /** Not there yet: its name is being typed. */ fresh?: boolean }
export type Found = { path: string; low: string }
export const up = (p: string) => (p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : '')
const within = (p: string, folder: string) => p === folder || p.startsWith(folder + '/')
/// The engine never shows these. Sending one would give its secrets to the agent.
export const secret = (p: string) => { const n = base(p).toLowerCase(); return n === '.env' || (n.startsWith('.env.') && !/(example|sample|template|dist|defaults)$/.test(n)) }

/// What you opened in one task. It stays when you go to another part or another task, with your place.
export class Tree {
  dirs = new Map<string, TreeEntry[]>()
  bad = new Map<string, string>()
  open = new Set<string>()
  /// How far it is scrolled, the row you are at, the rows that are selected, and where that began.
  top = 0; at: string | null = null; picked = new Set<string>(); from: string | null = null
  /// Only what changed, and which of those folders are folded.
  changed = false; shut = new Set<string>()
  /// `inside`: the box above looks for text in the files, and not for their names.
  q = ''; inside = false; began = false
  /// How many windows show it now.
  on = 0
  sig = new Signal()
  /// Where you were in each file, and which ones show their source instead of a page.
  seen = new Map<string, { top: number; left: number }>(); source = new Set<string>()
  /// The files that are open to change, and the place where a name is typed.
  edits = new Set<string>(); naming: Naming | null = null
  /// Every path of the project, for finding. Null: never read.
  all: Found[] | null = null; reading = false; private readAt = 0
  constructor(public task: Id) {}

  async read(folder: string) {
    try {
      const r = await ask({ cmd: 'task.tree', args: { task: this.task, folder } })
      if (r.is !== 'tree') return
      this.put(folder, r.entries)
      if (!this.shows(folder)) this.leave(folder)
    } catch (e) { this.bad.set(folder, (e as Problem).text ?? 'This folder can’t be read.'); this.sig.fire() }
  }
  put(folder: string, e: TreeEntry[]) { this.bad.delete(folder); this.dirs.set(folder, e); this.sig.fire() }
  /// Open, and all folders around it too.
  private shows(folder: string) { if (!this.on) return false; for (let d = folder; d; d = up(d)) if (!this.open.has(d)) return false; return true }
  /// The engine stops telling about this folder and everything in it. So not while something in it is on the screen.
  private leave(folder: string) { if (![...this.open].some((x) => within(x, folder) && this.shows(x))) closed(this.task, folder) }
  fold(folder: string, open: boolean) {
    if (this.open.has(folder) === open) return
    if (open) { this.open.add(folder); for (const x of this.open) if (within(x, folder) && this.shows(x)) void this.read(x) }
    // The folders inside stay open for when you open this one again, and are read anew then.
    else { this.open.delete(folder); closed(this.task, folder) }
    this.sig.fire()
  }
  foldAll() { const had = this.open; this.open = new Set(); for (const d of had) if (!up(d)) closed(this.task, d); this.at = this.at && this.at.split('/')[0]; this.sig.fire() }
  /// Opens the folders around a file, so that you see where it is.
  reveal(path: string) { const l: string[] = []; for (let d = up(path); d; d = up(d)) l.unshift(d); for (const d of l) this.fold(d, true) }
  /// Asks for everything that is on the screen. Also when the engine started again and knows nothing of it.
  again() { this.readAt = 0; if (!this.on) return; void this.read(''); for (const d of this.open) if (this.shows(d)) void this.read(d) }
  begin() { if (!this.on++) this.again(); return () => { if (!--this.on) closed(this.task, '') } }
  heard(folder: string, e: TreeEntry[]) { if (!e.length && folder) this.open.delete(folder); this.readAt = 0; this.put(folder, e) }

  /// Reads the names in all folders, a few at a time. What Git ignores stays out, like `node_modules`. What is found shows at once.
  async index() {
    if (this.reading || (this.all && Date.now() - this.readAt < 15_000)) return
    this.reading = true; this.sig.fire()
    const first = !this.all, found: Found[] = [], todo = ['']; let busy = 0, told = 0, next = 0
    await new Promise<void>((done) => {
      const more = () => {
        if (next >= todo.length && !busy) return done()
        while (busy < 6 && next < todo.length) {
          const d = todo[next++]; busy++
          ask({ cmd: 'task.tree', args: { task: this.task, folder: d } }).then((r) => {
            if (r.is !== 'tree') return
            for (const e of r.entries) { if (e.ignored || e.link) continue; const p = d ? `${d}/${e.name}` : e.name; if (e.folder) todo.push(p); else found.push({ path: p, low: fold(p) }) }
            if (this.shows(d)) this.put(d, r.entries); else this.leave(d)
          }, () => {}).finally(() => { busy--; if (first && performance.now() - told > 120) { told = performance.now(); this.all = found.slice(); this.sig.fire() } more() })
        }
      }
      more()
    })
    this.all = found; this.readAt = Date.now(); this.reading = false; this.sig.fire()
  }
}
const trees = new Map<Id, Tree>()
export const treeOf = (id: Id) => { for (const k of trees.keys()) if (world.ready && !world.tasks.has(k)) trees.delete(k); return trees.get(id) ?? trees.set(id, new Tree(id)).get(id)! }
hears.add((c) => { if (!c) for (const t of trees.values()) t.again(); else if (c.is === 'tree') trees.get(c.task)?.heard(c.folder, c.entries) })

/// The file that is shown: its bytes, and `n`, which grows each time something wrote it again, also at the same size and while its
/// folder is closed. Null: the engine can't look at this one.
export function useFileAt(task: Id, path: string): { n: number; size: number | null } | null {
  const [s, set] = useState<{ n: number; size: number | null } | null>({ n: 0, size: null })
  // Before the viewer asks for the file itself, so that nothing written after that goes unnoticed.
  useLayoutEffect(() => {
    let on = true, had: string | undefined
    const is = (at: FileAt | null) => { const k = at ? `${at.time} ${at.size}` : '', more = had !== undefined && k !== had ? 1 : 0; had = k; if (on) set((s) => ({ n: (s?.n ?? 0) + more, size: at?.size ?? null })) }
    const begin = () => void ask({ cmd: 'task.file.watch', args: { task, path } }).then((r) => { if (r.is === 'file_at') is(r.at) }, () => { if (on) set(null) })
    const f = (c: Change | null) => { if (!c) begin(); else if (c.is === 'file_at' && c.task === task && c.path === path) is(c.at) }
    hears.add(f); begin()
    return () => { on = false; hears.delete(f); void ask({ cmd: 'task.file.close', args: { task, path } }).catch(() => {}) }
  }, [task, path])
  return s
}

export function rowsOf(t: Pick<Tree, 'dirs' | 'bad' | 'open'>): Row[] {
  const out: Row[] = []
  const walk = (folder: string, depth: number, quiet: boolean) => {
    const e = t.dirs.get(folder), at = folder ? folder + '/' : '', note = (n: string) => { if (folder) out.push({ path: at + '\0', name: '', depth, folder: false, open: false, link: false, quiet: true, note: n }) }
    if (t.bad.has(folder)) return note(t.bad.get(folder)!)
    if (!e) return note('Loading')
    if (!e.length) return note('Empty')
    for (const x of e) {
      const path = at + x.name, folder = x.folder && !x.link, open = folder && t.open.has(path), q = quiet || x.ignored
      out.push({ path, name: x.name, depth, folder, open, link: x.link, quiet: q })
      if (open) walk(path, depth + 1, q)
    }
  }
  walk('', 0, false)
  return out
}
/// Only what changed, in its folders. A folder with nothing but one folder in it stands on the same line.
export function rowsOfChanged(files: Pick<FileChange, 'path' | 'state'>[], shut: Set<string>): Row[] {
  type Node = { dirs: Map<string, Node>; files: typeof files }
  const make = (): Node => ({ dirs: new Map(), files: [] }), top = make(), out: Row[] = []
  for (const f of files) { let n = top; for (const d of dir(f.path).split('/').filter(Boolean)) n = n.dirs.get(d) ?? n.dirs.set(d, make()).get(d)!; n.files.push(f) }
  const walk = (n: Node, at: string, depth: number) => {
    for (let [name, x] of [...n.dirs].sort(([a], [b]) => a.localeCompare(b, 'en', { sensitivity: 'base' }))) {
      while (x.dirs.size === 1 && !x.files.length) { const [k, y] = [...x.dirs][0]; name += '/' + k; x = y }
      const path = at + name, open = !shut.has(path)
      out.push({ path, name, depth, folder: true, open, link: false, quiet: false })
      if (open) walk(x, path + '/', depth + 1)
    }
    for (const f of n.files) out.push({ path: f.path, name: base(f.path), depth, folder: false, open: false, link: false, quiet: false, gone: f.state === 'removed' })
  }
  walk(top, '', 0)
  return out
}
/// The best first: the name itself, then how it begins, then what has the words in it, then what has the letters in that order.
export function findIn(all: Found[], q: string): string[] {
  const words = fold(q).replace(/\\/g, '/').split(/\s+/).filter(Boolean), got: [number, string][] = []
  if (!words.length) return []
  for (const { path, low } of all) {
    const b = low.slice(low.lastIndexOf('/') + 1); let s = 0
    for (const w of words) {
      const i = b.indexOf(w)
      if (b === w || b.startsWith(w + '.')) continue
      if (i >= 0) { s += i === 0 ? 1 : /[^a-z0-9]/.test(b[i - 1]) ? 2 : 3; continue }
      if (low.includes(w)) { s += 5; continue }
      let k = 0
      for (let j = 0; j < low.length && k < w.length; j++) if (low[j] === w[k]) k++
      if (k < w.length) { s = -1; break }
      s += 20
    }
    if (s >= 0) got.push([s * 1000 + Math.min(999, path.length), path])
  }
  return got.sort((a, b) => a[0] - b[0] || (a[1] < b[1] ? -1 : 1)).map(([, p]) => p)
}
/// Where a link in a Markdown file leads, from the top of the project. It never goes above it.
export function linkIn(file: string, href: string): string {
  let p = href.replace(/[?#].*$/, '')
  try { p = decodeURIComponent(p) } catch { /* As it stands. */ }
  const out = p.startsWith('/') ? [] : up(file).split('/').filter(Boolean)
  for (const x of p.split('/')) if (x === '..') out.pop(); else if (x && x !== '.') out.push(x)
  return out.join('/')
}
