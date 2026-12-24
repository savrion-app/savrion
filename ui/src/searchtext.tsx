import { type KeyboardEvent as Key, type RefObject, useEffect, useLayoutEffect, useReducer, useRef } from 'react'
import { B, count, cx, Icon, Mark } from './kit/kit'
import { base, dir, fileIcon, Over } from './kit/more'
import { shown, shownName } from './shown'
import { ask, hears, Signal, useSignal } from './store'
import type { Tree } from './tree'
import type { Id, Problem, SearchEnd, SearchFile, SearchLine } from './types'
import { scale, showFile } from './ui'
import './searchtext.css'

/// Text in all files of a task. The engine sends what it finds while it still looks, and here it's kept and drawn. It stays
/// when you open a file or go to another task, until you type something else.

const ROW = 26
type Row = { f: SearchFile; l: SearchLine | null }
export class Words {
  exact = false; word = false
  /// What it looked for last, so that coming back doesn't look again.
  asked = ''; id = ''
  rows: Row[] = []; files = 0; lines = 0
  busy = false; stopped = false; end: SearchEnd | null = null
  at = -1; top = 0
  sig = new Signal()
  constructor(public task: Id) {}
  look(text: string, again = false) {
    const key = JSON.stringify([text, this.exact, this.word])
    if (key === this.asked && !again) return
    if (this.busy) this.halt()
    this.asked = key; this.rows = []; this.files = this.lines = 0; this.end = null; this.stopped = false; this.at = -1; this.top = 0; this.busy = !!text.trim()
    this.sig.fire()
    if (!this.busy) return
    const id = (this.id = crypto.randomUUID())
    ask({ cmd: 'task.search', args: { task: this.task, id, text, exact: this.exact, word: this.word } }).catch((p: Problem) => { if (this.id === id) this.heard([], { looked: 0, large: 0, more: false, problem: p }) })
  }
  heard(files: SearchFile[], end: SearchEnd | null) {
    for (const f of files) { this.files++; this.lines += f.lines.length; this.rows.push({ f, l: null }, ...f.lines.map((l) => ({ f, l }))) }
    if (end) { this.end = end; this.busy = false }
    this.sig.fire()
  }
  halt() { if (!this.busy) return; this.busy = false; this.stopped = true; this.id = ''; void ask({ cmd: 'task.search.stop', args: {} }).catch(() => {}); this.sig.fire() }
}
const all = new Map<Id, Words>()
export const wordsOf = (task: Id) => all.get(task) ?? all.set(task, new Words(task)).get(task)!
// The engine started again: what it looked for then is gone.
hears.add((c) => { if (!c) { for (const w of all.values()) if (w.busy) { w.busy = false; w.stopped = true; w.sig.fire() } } else if (c.is === 'search') for (const w of all.values()) if (w.id === c.id) w.heard(c.files, c.end) })

/// A line in pieces: what was found stands out. With `room` for fewer signs than it takes to get there, the line begins later.
export function pieces(l: SearchLine, room = Infinity): [string, boolean][] {
  const out: [string, boolean][] = []; let done = 0
  const [a, b] = l.at[0] ?? [0, 0]
  if (b > room) { done = Math.max(0, a - 6); if (/[\udc00-\udfff]/.test(l.text[done])) done--; if (done) out.push(['…', false]) }
  for (const [a, b] of l.at) { if (a > done) out.push([l.text.slice(done, a), false]); out.push([l.text.slice(a, b), true]); done = b }
  if (done < l.text.length) out.push([l.text.slice(done), false])
  return out
}

/// `keys`: the box above this list sends its arrows and Enter here.
export function InFiles({ t, keys }: { t: Tree; keys: RefObject<((e: Key) => void) | null> }) {
  const w = wordsOf(t.task), box = useRef<HTMLDivElement>(null), [, again] = useReducer((n: number) => n + 1, 0), win = useRef({ a: 0, b: 50, w: 0 }).current
  useSignal(w.sig)
  const q = t.q, k = ROW * scale(), rows = w.rows
  // The number, the room around it and the signs are as wide as in the style.
  const room = box.current ? Math.floor((box.current.clientWidth / scale() - 90) / 7.3) : Infinity
  // A moment after the last key, so that half a word isn't looked for.
  useEffect(() => { const i = setTimeout(() => w.look(q), q.trim() ? 180 : 0); return () => clearTimeout(i) }, [q, w.exact, w.word])
  useEffect(() => () => w.halt(), [w])
  const range = () => { const b = box.current!, a = Math.max(0, (Math.floor(b.scrollTop / k) & ~7) - 8), z = (Math.ceil((b.scrollTop + b.clientHeight) / k) | 7) + 9, c = a !== win.a || z !== win.b || b.clientWidth !== win.w; win.a = a; win.b = z; win.w = b.clientWidth; return c }
  useLayoutEffect(() => { box.current!.scrollTop = w.top; const ro = new ResizeObserver(() => { if (range()) again() }); ro.observe(box.current!); return () => ro.disconnect() }, [])
  useLayoutEffect(() => { if (!w.top) box.current!.scrollTop = 0; if (range()) again() })
  const open = (i: number) => { const r = rows[i]; if (r) { w.at = i; showFile(t.task, r.f.path, (r.l ?? r.f.lines[0]).line); w.sig.fire() } }
  const pick = (i: number, by: number) => {
    // The name of a file is passed over: its lines are what you came for.
    i = Math.max(0, Math.min(rows.length - 1, i)); if (rows[i]?.l === null) i = Math.max(1, i + by)
    if (!rows[i]) return
    const b = box.current!; w.at = i
    const y = (i - (rows[i - 1]?.l === null ? 1 : 0)) * k
    if (y < b.scrollTop) b.scrollTop = y; else if ((i + 1) * k > b.scrollTop + b.clientHeight) b.scrollTop = (i + 1) * k - b.clientHeight
    w.sig.fire()
  }
  const key = (e: Key) => {
    if (e.ctrlKey || e.altKey || e.shiftKey || e.nativeEvent.isComposing) return
    const page = Math.max(1, Math.floor(box.current!.clientHeight / k) - 1), by = { ArrowDown: 1, ArrowUp: -1, PageDown: page, PageUp: -page }[e.key]
    if (by) { e.preventDefault(); e.stopPropagation(); pick(w.at + by, Math.sign(by)) }
    else if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); if (JSON.stringify([q, w.exact, w.word]) !== w.asked) w.look(q); else if (rows.length) open(Math.max(1, w.at)); else if (!w.busy) w.look(q, true) }
  }
  keys.current = key
  const flip = (which: 'exact' | 'word') => { w[which] = !w[which]; w.sig.fire() }
  const where = `${count(w.lines, 'line')} in ${count(w.files, 'file')}`, e = w.end
  const said = !q.trim() ? '' : w.busy ? (w.lines ? where : '') : w.stopped ? `Stopped. ${w.lines ? where : 'Nothing found yet'}` : !e || e.problem || !w.lines ? '' : e.more ? `The first ${count(w.lines, 'line')}. Type more to find less` : where
  return <>
    <div className="sx-o" role="group" aria-label="How to look">
      <button type="button" aria-pressed={w.exact} title="Look for exactly these capitals" onClick={() => flip('exact')}>Match capitals</button>
      <button type="button" aria-pressed={w.word} title="Not as a part of a longer word" onClick={() => flip('word')}>Whole words</button>
    </div>
    <div ref={box} id="ft-rows" className="ft-r sx scroll bare" role="listbox" aria-label="Lines with this text" tabIndex={rows.length ? 0 : -1} aria-activedescendant={w.at >= 0 ? `sx${w.at}` : undefined} onKeyDown={key} onScroll={(x) => { w.top = x.currentTarget.scrollTop; if (range()) again() }}>
      <Over><div style={{ height: rows.length * k, position: 'relative' }}>{rows.slice(win.a, win.b).map((r, n) => {
        const i = win.a + n, style = { transform: `translateY(${i * k}px)` }
        return r.l ? <div key={i} id={`sx${i}`} role="option" aria-selected={i === w.at} aria-label={`${shown(r.l.text)}, line ${r.l.line} of ${shownName(r.f.path)}`} className={cx('sx-l', i === w.at && 'on')} style={style} onClick={() => open(i)}><i>{r.l.line}</i><span>{pieces(r.l, room).map(([s, hit], x) => (hit ? <mark key={x}>{shown(s)}</mark> : shown(s)))}</span></div>
          : <div key={i} role="presentation" className="sx-f" style={style} title={shownName(r.f.path)} onClick={() => open(i)}><Icon n={fileIcon(r.f.path)} z={16} /><b>{shownName(base(r.f.path))}</b><small>{shownName(dir(r.f.path))}</small><em>{r.f.lines.length}</em></div>
      })}</div></Over>
      {!q.trim() ? <p className="ft-none">Type a word or a piece of code, and see every file that has it.</p>
        : e?.problem ? <p className="ft-none">{e.problem.text}</p>
        : e && !w.lines ? <p className="ft-none" role="status">No file has “{shown(q)}” in it.</p> : null}
    </div>
    {(said || w.busy || (e && e.large > 0)) && <p className="sx-s"><span role="status">{w.busy && <Mark s="work" z={12} />}{said || (w.busy ? 'Looking' : '')}{e && e.large > 0 && !w.busy ? `${said ? '. ' : ''}${count(e.large, 'file')} ${e.large === 1 ? 'is' : 'are'} too large to look in` : ''}</span>{w.busy && <B k="gho" h={24} onClick={() => w.halt()}>Stop</B>}</p>}
  </>
}
