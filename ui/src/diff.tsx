import { memo, type ReactNode, useLayoutEffect, useReducer, useRef } from 'react'
import { flushSync } from 'react-dom'
import { noTurns } from './shown-more'
import { type Inside, langOf, line, paint } from './hl'
import { scale } from './ui'

/// A diff as plain lists, so that 10,000 lines are read in a few milliseconds.
export class Diff {
  text: string[] = []
  sign: string[] = [] // '+', '-', ' ' or '@' for lines that were left out
  num: number[] = []
  widest = 0
  private cut = -1
  private lang
  private inside: [Inside, Inside] = ['', '']
  private colours: ReturnType<typeof line>[0][] = []

  constructor(raw: string, name: string) {
    this.lang = langOf(name)
    // The counts after @@ say what belongs to the file. So a line of code that looks like Git's own heading is still a line of code.
    let a = 0, b = 0, last = 0, old = 0, now = 0, on = false
    for (const s of raw.split('\n')) {
      if (s.startsWith('@@')) {
        const m = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(s)
        if (!m) continue
        a = +m[1]; b = +m[3]; old = +(m[2] ?? 1); now = +(m[4] ?? 1); on = true
        const left = b - last - 1
        if (last && left > 0) this.push('@', `${left.toLocaleString('en')} unchanged ${left === 1 ? 'line' : 'lines'}`, 0)
        else if (last && left < 0) this.push('@', 'Another place', 0)
      } else if (!on || s.startsWith('\\')) continue
      else if (old <= 0 && now <= 0 && /^(diff --git |index [\da-f]|--- |\+\+\+ )/.test(s)) { if (s.startsWith('diff --git ')) on = false; continue }
      else if (s[0] === '+') { this.push('+', s.slice(1), b++); now-- }
      else if (s[0] === '-') { this.push('-', s.slice(1), a++); old-- }
      else if (s[0] === ' ') { this.push(' ', s.slice(1), b++); a++; old--; now-- }
      last = b - 1
    }
  }
  /// A file as it is now, without changes.
  static of(text: string, name: string) { const d = new Diff('', name); text.replace(/\r?\n$/, '').split(/\r?\n/).forEach((l, i) => d.push(' ', l, i + 1)); return d }
  /// Where line `n` of the new file stands, or -1 when that part isn't here.
  find(n: number) { return this.num.findIndex((x, i) => x === n && this.sign[i] !== '-' && this.sign[i] !== '@') }
  private push(sign: string, text: string, n: number) { this.sign.push(sign); this.text.push((text = noTurns(text))); this.num.push(n); if (text.length > this.widest) this.widest = text.length }
  get length() { return this.text.length }
  /// Comments and long texts go on over lines, for the old and the new file on their own. So colours are read from the top, as far as needed.
  colour(i: number): ReactNode {
    while (this.cut < i) {
      const k = ++this.cut, s = this.sign[k]
      if (s === '@') { this.inside = ['', '']; this.colours.push([]); continue }
      const [c, next] = line(this.text[k], this.lang, this.inside[s === '-' ? 0 : 1])
      if (s !== '+') this.inside[0] = next
      if (s !== '-') this.inside[1] = next
      this.colours.push(c)
    }
    return paint(this.text[i], this.colours[i])
  }
}

const TAB = 2
/// How many signs wide a line is. A sign from Asia and most emoji take two places. A guess is enough: what is drawn gets measured.
const widthOf = (t: string) => { let n = 0; for (let i = 0; i < t.length; i++) { const c = t.charCodeAt(i); n += c === 9 ? TAB - (n % TAB) : c < 0x1100 ? 1 : c >= 0xDC00 && c < 0xE000 ? 0 : c < 0x2E80 && !(c >= 0xD800) ? 1 : 2 } return n }
/// Where every line stands. With `cols` a longer line goes on below itself, and then every line has its own height.
export class Flow {
  pos: Float64Array
  private more = new Map<number, number>()
  constructor(public d: Diff, public h: number, public gap: number, public cols: number) { this.pos = new Float64Array(d.length + 1); this.sum(0) }
  rows(i: number) { return this.more.get(i) ?? (this.cols ? Math.max(1, Math.ceil(widthOf(this.d.text[i]) / this.cols)) : 1) }
  private sum(from: number) { for (let i = from; i < this.d.length; i++) this.pos[i + 1] = this.pos[i] + (this.d.sign[i] === '@' ? this.gap : this.h * this.rows(i)) }
  /// Tells how high lines really are. True when one was another height than thought.
  real(all: [number, number][]) { let low = -1; for (const [i, px] of all) { const n = Math.max(1, Math.round(px / this.h)); if (n !== this.rows(i)) { this.more.set(i, n); if (low < 0 || i < low) low = i } } if (low >= 0) this.sum(low); return low >= 0 }
  /// The line at height `y` below line `from`.
  at(y: number, from: number, to: number) { let a = from, b = to; y += this.pos[from]; while (a < b) { const m = (a + b) >> 1; if (this.pos[m + 1] <= y) a = m + 1; else b = m } return a }
}
const flows = new WeakMap<Diff, Map<string, Flow>>()
/// The same for everyone who asks, so that a place counted somewhere else is the place where it's drawn.
export function flowOf(d: Diff, h: number, gap: number, cols = 0): Flow {
  const all = flows.get(d) ?? new Map<string, Flow>(), k = `${h} ${gap} ${cols}`; flows.set(d, all)
  let f = all.get(k)
  if (!f) { if (all.size > 3) all.clear(); all.set(k, (f = new Flow(d, h, gap, cols))) }
  return f
}

type Props = {
  d: Diff; from?: number; to?: number
  h?: number; gap?: number
  /// So many signs fit on a line, and the rest goes on below it. 0: a long line runs out of view, and you scroll to it.
  cols?: number
  /// The lines from `a` to `b` are marked.
  mark?: { a: number; b: number } | null
  onLine?: (i: number, e: PointerEvent | null) => void
  /// Lines, by their number, that get a mark in the margin.
  bars?: Set<number>
}
/// Draws only the lines that are in view of the part of the screen that scrolls up and down.
export const Lines = memo(({ d, from = 0, to = d.length, h = 20 * scale(), gap = 28 * scale(), cols = 0, mark, onLine, bars }: Props) => {
  const el = useRef<HTMLDivElement>(null), win = useRef<HTMLDivElement>(null), st = useRef({ a: from, b: Math.min(to, from + 50) }).current, flow = flowOf(d, h, gap, cols)
  const [, again] = useReducer((n: number) => n + 1, 0)
  const top = (i: number) => flow.pos[i] - flow.pos[from]
  const range = () => {
    const e = el.current!, b = e.closest('.scroll, .out')!
    const y = b.getBoundingClientRect().top - e.getBoundingClientRect().top
    // A little more than fits, in steps, so that scrolling doesn't draw on every line.
    const a = Math.max(from, (flow.at(y, from, to) & ~7) - 8), z = Math.min(to, (flow.at(y + b.clientHeight, from, to) | 7) + 9)
    const ch = a !== st.a || z !== st.b
    st.a = a; st.b = z
    return ch
  }
  const look = useRef(range); look.current = range
  useLayoutEffect(() => {
    const real = cols ? flow.real([...win.current!.children].flatMap((x) => { const i = (x as HTMLElement).dataset.l; return i ? [[+i, x.getBoundingClientRect().height] as [number, number]] : [] })) : false
    if (range() || real) again()
  })
  useLayoutEffect(() => {
    const b = el.current!.closest('.scroll, .out')!
    const on = () => { if (look.current()) flushSync(again) }
    const ro = new ResizeObserver(on)
    b.addEventListener('scroll', on, { passive: true }); ro.observe(b); if (el.current!.parentElement) ro.observe(el.current!.parentElement)
    return () => { b.removeEventListener('scroll', on); ro.disconnect() }
  }, [d, from, to])
  const rows: ReactNode[] = []
  const a = Math.max(st.a, from), b = Math.min(st.b, to)
  for (let i = a; i < b; i++) {
    const s = d.sign[i]
    rows.push(s === '@' ? <div key={i} className="dl gap" style={{ height: gap }}>{d.text[i]}</div> : (
      <div key={i} className={'dl' + (s === '+' ? ' add' : s === '-' ? ' del' : '') + (mark && i >= mark.a && i <= mark.b ? ' cur' : '') + (bars?.has(d.num[i]) ? ' ch' : '')} data-l={i}>
        {onLine ? <button type="button" tabIndex={-1} className="num" aria-label={`Comment on line ${d.num[i]}`} onPointerDown={(e) => { if (e.button === 0) onLine(i, e.nativeEvent) }} onClick={(e) => { if (!e.detail) onLine(i, null) }}>{d.num[i]}</button> : <i className="num">{d.num[i]}</i>}
        <i className="sg">{s === '-' ? '−' : s}</i><span>{d.colour(i)}</span>
      </div>))
  }
  return <div ref={el} className={cols ? 'lines wrap' : 'lines'} style={{ height: top(to), minWidth: cols ? undefined : `calc(${d.widest}ch + 80rem)`, '--row': h + 'px' } as React.CSSProperties}><div ref={win} style={{ transform: `translateY(${top(a)}px)` }}>{rows}</div></div>
})
