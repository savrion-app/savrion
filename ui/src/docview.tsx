import { type CSSProperties, type KeyboardEvent as Key, type ReactNode, useContext, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from 'react'
import { count, cx, Icon } from './kit/kit'
import { Over } from './kit/more'
import { Ghost } from './panel'
import { Foot, No, Of, saysOf, type Seen, sizeOf, useLinks } from './see'
import { shownText } from './shown'
import { ask } from './store'
import { scale } from './ui'
import './docview.css'

/// Word, Excel, PowerPoint and CSV as readable content: the text with its headings, lists and tables, the cells of a sheet, the slides
/// one under the other. The engine reads the file in a program of its own with limits (`task.document`); here it's only data.

// The shapes of crates/documents/src/types.rs, as far as a document has them when nothing is compared.
type Run = { text: string; bold?: boolean; italic?: boolean; link?: string }
type Block = { is: 'heading'; level: number; mark?: string; runs: Run[] } | { is: 'paragraph' | 'code'; runs: Run[] } | { is: 'item'; level: number; mark?: string; runs: Run[] } | { is: 'note'; mark: string; runs: Run[] } | { is: 'table'; rows: { cells: { runs: Run[]; wide?: number }[] }[] }
type Cell = { row: number; col: number; shown: string; number?: number; formula?: string; bold?: boolean; worth?: 'file' | 'ours' | 'unknown' }
type Sheet = { name: string; hidden?: boolean; rows: number; cols: number; cells: Cell[] }
type Slide = { hidden?: boolean; blocks: Block[]; notes?: Block[] }
type Doc = { is: 'text'; blocks: Block[] } | { is: 'sheets'; sheets: Sheet[] } | { is: 'slides'; slides: Slide[] }
type Shown = { document: Doc; more: boolean }

export default function Office({ path, size, stamp, add }: Seen) {
  const task = useContext(Of), [r, setR] = useState<Shown | { no: string } | null>(null), [visit, asks] = useLinks()
  useEffect(() => {
    let on = true
    ask({ cmd: 'task.document', args: { task, path } }).then((a) => { if (on && a.is === 'text') setR(JSON.parse(a.text) as Shown) }).catch((e) => { if (on) setR({ no: saysOf(e, 'This file can’t be shown here.') }) })
    return () => { on = false }
  }, [task, path, stamp])
  if (!r) return <div className="fp-g"><Ghost n={8} /></div>
  if ('no' in r) return <><No path={path}>{r.no}</No><Foot path={path} add={add} facts={[sizeOf(size)]} /></>
  const d = r.document, empty = d.is === 'text' ? !d.blocks.length : d.is === 'slides' ? !d.slides.length : !d.sheets.some((s) => s.cells.length)
  if (empty) return <><No path={path}>{size === 0 ? 'This file is empty.' : d.is === 'sheets' ? 'There’s nothing in this sheet.' : 'There’s no text in this file.'}</No><Foot path={path} add={add} facts={[sizeOf(size)]} /></>
  const more = r.more && <p className="do-m" role="note">This is a long file. Here is its first part; its own program has all of it.</p>
  // Said once and only where it's true: this is what is in it, not how it looks on paper.
  const plain = <span title="Pictures, charts and the layout are only in its own program">{d.is === 'sheets' ? count(d.sheets.length, 'sheet') : d.is === 'slides' ? count(d.slides.length, 'slide') : 'Text only'}</span>
  return <>{d.is === 'sheets' ? <>{more}<Sheets all={d.sheets} csv={/\.[ct]sv$/i.test(path)} /></> : <div className="fp-s do scroll bare" tabIndex={0}><Over>{d.is === 'text' ? <div className="do-t"><Blocks all={d.blocks} visit={visit} />{more}</div>
      : <div className="do-t">{d.slides.map((s, i) => <section key={i} className={cx('do-s', s.hidden && 'off')} aria-label={`Slide ${i + 1}`}><small>{i + 1}{s.hidden && ', hidden in the show'}</small>{s.blocks.length ? <Blocks all={s.blocks} visit={visit} /> : <p className="dim">No text on this slide</p>}{!!s.notes?.length && <details><summary>Notes</summary><Blocks all={s.notes} visit={visit} /></details>}</section>)}{more}</div>}</Over></div>}
    <Foot path={path} add={add} facts={[sizeOf(size)]} lead={plain} />{asks}</>
}

type Visit = (to: string) => void
const Runs = ({ all, visit }: { all: Run[]; visit: Visit }) => <>{all.map((r, i) => {
  let x: ReactNode = shownText(r.text)
  if (r.bold) x = <b>{x}</b>
  if (r.italic) x = <i>{x}</i>
  return r.link && /^(https?:|mailto:)/i.test(r.link) ? <a key={i} href={r.link} title={shownText(r.link)} onClick={(e) => { e.preventDefault(); visit(r.link!) }}>{x}</a> : <span key={i}>{x}</span>
})}</>
/// Drawn in pieces, and the browser leaves out the pieces that aren't in view.
const PIECE = 40
function Blocks({ all, visit }: { all: Block[]; visit: Visit }) {
  const parts = useMemo(() => Array.from({ length: Math.ceil(all.length / PIECE) }, (_, i) => all.slice(i * PIECE, (i + 1) * PIECE)), [all])
  return <>{parts.map((p, i) => <div key={i} className={parts.length > 1 ? 'do-c' : undefined}>{p.map((b, n) => <One key={n} b={b} visit={visit} />)}</div>)}</>
}
function One({ b, visit }: { b: Block; visit: Visit }) {
  if (b.is === 'table') return <div className="do-w"><table><tbody>{b.rows.map((r, i) => <tr key={i}>{r.cells.map((c, n) => <td key={n} colSpan={c.wide ?? 1} dir="auto"><Runs all={c.runs} visit={visit} /></td>)}</tr>)}</tbody></table></div>
  const text = <Runs all={b.runs} visit={visit} />
  switch (b.is) {
    case 'heading': { const l = Math.min(6, b.level); return <div role="heading" aria-level={l} className={`do-h h${Math.min(4, l)}`} dir="auto">{b.mark && <span className="do-k">{b.mark} </span>}{text}</div> }
    case 'item': return <div className="do-i" style={{ '--in': b.level } as CSSProperties}><span className="do-k" aria-hidden={!b.mark}>{b.mark ?? '•'}</span><div dir="auto">{text}</div></div>
    case 'note': return <div className="do-i note"><span className="do-k">{b.mark}</span><div dir="auto">{text}</div></div>
    case 'code': return <pre>{text}</pre>
    default: return <p dir="auto">{text}</p>
  }
}

// ---------- sheets

const letters = (n: number) => { let s = ''; for (; n > 0; n = Math.floor((n - 1) / 26)) s = String.fromCharCode(65 + ((n - 1) % 26)) + s; return s }
function Sheets({ all, csv }: { all: Sheet[]; csv: boolean }) {
  const [chosen, setAt] = useState(() => Math.max(0, all.findIndex((s) => !s.hidden && s.cells.length))), tabs = useRef<HTMLDivElement>(null)
  // The agent can write it again with fewer sheets while you look at the last one.
  const at = Math.min(chosen, all.length - 1)
  const go = (e: Key, i: number) => { const n = e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : -1; if (!all[n]) return; e.preventDefault(); setAt(n); tabs.current!.querySelectorAll('button')[n].focus() }
  return <><Grid key={at} s={all[at]} csv={csv} />
    {all.length > 1 && <div ref={tabs} className="do-n scroll" role="tablist" aria-label="Sheets">{all.map((s, i) => <button key={i} type="button" role="tab" aria-selected={i === at} tabIndex={i === at ? 0 : -1} title={s.hidden ? `${s.name}, hidden in Excel` : s.name} className={s.hidden ? 'dim' : undefined} onClick={() => setAt(i)} onKeyDown={(e) => go(e, i)}>{s.name}</button>)}</div>}</>
}
/// The cells. Only the rows and columns in view are drawn, so a large sheet scrolls like a small one.
const HIGH = 26
function Grid({ s, csv }: { s: Sheet; csv: boolean }) {
  const box = useRef<HTMLDivElement>(null), [, again] = useReducer((n: number) => n + 1, 0), [on, setOn] = useState<[number, number] | null>(null), k = scale(), h = HIGH * k
  const { rows, wide, left, all } = useMemo(() => {
    const rows = new Map<number, Map<number, Cell>>(), wide = new Array<number>(s.cols + 1).fill(56)
    for (const c of s.cells) {
      (rows.get(c.row) ?? rows.set(c.row, new Map()).get(c.row)!).set(c.col, c)
      // As wide as what is in it, with an end to it. The first rows say enough.
      if (c.row <= 300) { const long = Math.max(...c.shown.slice(0, 400).split('\n').map((l) => l.length)); wide[c.col] = Math.max(wide[c.col], Math.min(220, long * 7.4 + 22)) }
    }
    const left = [0, 0]; for (let i = 1; i <= s.cols; i++) left[i + 1] = left[i] + wide[i]
    return { rows, wide, left, all: left[s.cols + 1] ?? 0 }
  }, [s])
  const nums = (String(s.rows).length * 8 + 18) * k, head = HIGH * k
  // A place further down can't be asked for: browsers stop at about 30 million points.
  const win = useRef({ a: 1, z: 40, b: 1, y: 12 }).current
  const find = (x: number) => { let a = 1, z = s.cols; while (a < z) { const m = (a + z) >> 1; if (left[m + 1] * k > x) z = m; else a = m + 1 } return a }
  const look = () => { const e = box.current!, a = Math.max(1, Math.floor(e.scrollTop / h) - 6), z = Math.min(s.rows, Math.ceil((e.scrollTop + e.clientHeight) / h) + 6), b = Math.max(1, find(e.scrollLeft) - 1), y = Math.min(s.cols, find(e.scrollLeft + e.clientWidth) + 1); if (a !== win.a || z !== win.z || b !== win.b || y !== win.y) { Object.assign(win, { a, z, b, y }); again() } }
  useLayoutEffect(() => { look(); const o = new ResizeObserver(look); o.observe(box.current!); return () => o.disconnect() }, [s, k])
  const cell = on && rows.get(on[0])?.get(on[1]), pick = (r: number, c: number) => {
    r = Math.max(1, Math.min(s.rows, r)); c = Math.max(1, Math.min(s.cols, c)); setOn([r, c])
    const e = box.current!, x = left[c] * k, y = (r - 1) * h
    if (y < e.scrollTop) e.scrollTop = y; else if (y + h + head > e.scrollTop + e.clientHeight) e.scrollTop = y + h + head - e.clientHeight
    if (x < e.scrollLeft) e.scrollLeft = x; else if (x + wide[c] * k + nums > e.scrollLeft + e.clientWidth) e.scrollLeft = x + wide[c] * k + nums - e.clientWidth
  }
  const key = (e: Key) => {
    const [r, c] = on ?? [1, 0], page = Math.max(1, Math.floor(box.current!.clientHeight / h) - 2), mod = e.ctrlKey || e.metaKey
    if (mod && e.key.toLowerCase() === 'c' && cell && !getSelection()?.toString()) { e.preventDefault(); void navigator.clipboard.writeText(cell.shown); return }
    if (e.altKey || (mod && !/^(Home|End)$/.test(e.key))) return
    const to: Record<string, [number, number]> = { ArrowDown: [r + 1, c || 1], ArrowUp: [r - 1, c || 1], ArrowRight: [r, c + 1], ArrowLeft: [r, c - 1], PageDown: [r + page, c || 1], PageUp: [r - page, c || 1], Home: [mod ? 1 : r, 1], End: [mod ? s.rows : r, s.cols] }
    if (to[e.key]) { e.preventDefault(); e.stopPropagation(); pick(...to[e.key]) }
  }
  const list: number[] = [], cols: number[] = []
  for (let r = win.a; r <= win.z; r++) list.push(r)
  for (let c = win.b; c <= win.y; c++) cols.push(c)
  const place = (c: number) => ({ left: nums + left[c] * k, width: wide[c] * k })
  return <><div className="do-b" aria-live="polite">{on ? <><b>{letters(on[1])}{on[0]}</b><span dir="auto">{cell?.formula ? `=${cell.formula}` : cell ? shownText(cell.shown) : ''}</span>{cell?.worth === 'unknown' ? <small>Excel works this out when it opens</small> : cell?.formula && <small dir="auto">{shownText(cell.shown)}</small>}</> : <span className="dim">{csv ? 'Choose a cell to see all of it' : 'Choose a cell to see its formula'}</span>}</div>
    <div ref={box} className="fp-s do-g scroll" role="grid" aria-label={s.name || 'Table'} aria-rowcount={s.rows} aria-colcount={s.cols} aria-activedescendant={on ? `c${on[0]}-${on[1]}` : undefined} tabIndex={0} onScroll={look} onKeyDown={key}>
      <div style={{ width: nums + all * k, height: head + s.rows * h, position: 'relative' }}>
        <div className="do-hd" role="row" style={{ height: head, width: nums + all * k }}><i style={{ width: nums }} />{cols.map((c) => <span key={c} role="columnheader" className={on?.[1] === c ? 'on' : undefined} style={place(c)}>{letters(c)}</span>)}</div>
        {list.map((r) => <div key={r} role="row" aria-rowindex={r} className="do-r" style={{ top: head + (r - 1) * h, height: h, width: nums + all * k }}><span role="rowheader" className={cx('do-nr', on?.[0] === r && 'on')} style={{ width: nums }}>{r}</span>
          {cols.map((c) => { const x = rows.get(r)?.get(c); return <span key={c} id={`c${r}-${c}`} role="gridcell" aria-colindex={c} aria-selected={on?.[0] === r && on[1] === c} className={cx('do-x', x?.number !== undefined && 'nr', x?.bold && 'bold')} style={place(c)} title={x && x.shown.length > 30 ? shownText(x.shown.slice(0, 600)) : undefined} onClick={() => pick(r, c)}>{x?.worth === 'unknown' ? <Icon n="ellipsis" z={12} label="Not worked out yet" /> : x && shownText(x.shown.slice(0, 400))}</span> })}</div>)}
      </div></div></>
}
