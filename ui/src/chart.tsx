import { type CSSProperties, type KeyboardEvent, type PointerEvent, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { type Chart, COLOURS, fits, inWords, onAxis, parts, percent, rows, said, steps } from './chartdata'

/// Draws the data of a chart in an answer (chartdata.ts), without a library. Text keeps the text colours; a mark next to it says
/// which series it is. The mouse, a finger or the arrow keys give the values of one place, and the table has all of them.

const colour = (i: number) => `var(--c${i + 1})`
let ruler: CanvasRenderingContext2D | null | undefined
/// Digits are drawn as wide as a 0 (tabular-nums), and a canvas can't, so it measures zeros.
const widthOf = (t: string, font: string, px: number) => { ruler ??= document.createElement('canvas').getContext('2d'); if (!ruler) return t.length * px * 0.56; ruler.font = font; return ruler.measureText(t.replace(/\d/g, '0')).width }
function cut(t: string, most: number, wide: (t: string) => number) { if (wide(t) <= most) return t; let a = 0, b = t.length; while (a < b) { const m = (a + b + 1) >> 1; if (wide(t.slice(0, m).trimEnd() + '…') <= most) a = m; else b = m - 1 } return a ? t.slice(0, a).trimEnd() + '…' : '' }
/// A name under its bar can take two lines.
function twoLines(t: string, most: number, wide: (t: string) => number): string[] {
  if (wide(t) <= most) return [t]
  const w = t.split(' '); let n = 0
  while (n < w.length - 1 && wide(w.slice(0, n + 1).join(' ')) <= most) n++
  return n ? [w.slice(0, n).join(' '), cut(w.slice(n).join(' '), most, wide)] : [cut(t, most, wide)]
}

export function Draw({ c }: { c: Chart }) { return c.type === 'share' ? <Share c={c} /> : <Plot c={c} /> }

export const Legend = ({ c }: { c: Chart }) => c.series.length < 2 ? null : <ul className="vz-k">{c.series.map((s, i) => <li key={i} title={s.name}><i className={c.type === 'bar' ? undefined : 'vz-ln'} style={{ background: colour(i) }} /><span>{s.name}</span></li>)}</ul>

function Plot({ c }: { c: Chart }) {
  const box = useRef<HTMLDivElement>(null), [z, setZ] = useState({ w: 0, h: 0, px: 12, font: '12px sans-serif' }), [pick, setPick] = useState<number | null>(null), [slid, setSlid] = useState(0)
  useLayoutEffect(() => {
    const e = box.current!
    const measure = () => { const s = getComputedStyle(e), px = parseFloat(s.fontSize) || 12; setZ((was) => { const now = { w: e.clientWidth, h: e.clientHeight, px, font: `${s.fontWeight} ${px}px ${s.fontFamily}` }; return was.w === now.w && was.h === now.h && was.font === now.font ? was : now }) }
    measure(); const o = new ResizeObserver(measure); o.observe(e); return () => o.disconnect()
  }, [])
  const { px, font } = z, n = c.labels.length, k = c.series.length, bars = c.type === 'bar', wide = (t: string) => widthOf(t, font, px)
  const ticks = useMemo(() => { let low = Infinity, high = -Infinity; for (const s of c.series) for (const v of s.values) if (v !== null) { low = Math.min(low, v); high = Math.max(high, v) } return steps(low, high, c.type !== 'line') }, [c])
  const low = ticks[0], high = ticks.at(-1)!, most = Math.max(Math.abs(low), Math.abs(high)), axis = ticks.map((t) => onAxis(t, most, c.unit))
  const left = Math.ceil(Math.max(...axis.map(wide))) + 10, seen = Math.max(0, z.w - left)
  // Many bars keep a width that can be seen, and then the chart scrolls sideways.
  const w = bars ? Math.max(seen, n * (k * 5 + 8)) : seen, slides = w > seen + 1, slot = w / n, padL = bars ? 0 : 6, padR = bars ? 0 : 8
  const mid = (i: number) => bars ? (i + 0.5) * slot : n === 1 ? w / 2 : padL + (i / (n - 1)) * (w - padL - padR)
  const top = Math.ceil(px * 0.6) + 8
  // Names under the chart: each under its bar when it fits in two lines, else every second, third…, as many as don't touch.
  const names = useMemo(() => {
    if (!w) return []
    const room = bars ? slot - 8 : 0, all = c.labels
    if (bars && room >= px * 4) return all.map((t, i) => ({ i, lines: twoLines(t, room, wide) }))
    const cap = Math.min(140, w / 2), text = all.map((t) => cut(t, cap, wide)), widest = Math.max(...text.map(wide)) + 14, gap = bars ? slot : n > 1 ? (w - padL - padR) / (n - 1) : w, every = Math.max(1, Math.ceil(widest / gap))
    return text.flatMap((t, i) => (i % every === 0 ? [{ i, lines: [t] }] : []))
  }, [c, w, slot, font])
  const line = Math.round(px * 1.35), under = 8 + line * Math.max(1, ...names.map((x) => x.lines.length)), h = Math.max(top + 40, z.h - (slides ? 10 : 0)), base = h - under
  const y = (v: number) => top + (base - top) * (1 - (v - low) / (high - low)), zero = y(Math.min(high, Math.max(low, 0)))
  const spot = (i: number, t: string) => { const half = wide(t) / 2; return Math.max(half, Math.min(mid(i), w - half)) }

  const shapes = useMemo(() => {
    if (!w || h < 60) return null
    if (bars) {
      const one = Math.max(2, Math.min(24, (slot * 0.72 - 2 * (k - 1)) / k)), all = one * k + 2 * (k - 1)
      return c.series.map((s, j) => <g key={j} style={{ color: colour(j) }}>{s.values.map((v, i) => {
        if (v === null) return null
        const x = mid(i) - all / 2 + j * (one + 2), to = y(v), tall = Math.abs(to - zero), r = Math.min(4, one / 2, tall), up = v >= 0 ? 1 : -1
        // Round where the value ends, square where it begins.
        return <path key={i} data-i={i} className="vz-bar" d={tall < 0.5 ? `M${x} ${zero - (v ? 1 : 0)}h${one}v1h${-one}z` : `M${x} ${zero}V${to + up * r}q0 ${-up * r} ${r} ${-up * r}h${one - 2 * r}q${r} 0 ${r} ${up * r}V${zero}z`} />
      })}</g>)
    }
    return c.series.map((s, j) => {
      const runs: number[][] = []; s.values.forEach((v, i) => { if (v === null) return; if (i && s.values[i - 1] !== null) runs.at(-1)!.push(i); else runs.push([i]) })
      const d = (r: number[]) => r.map((i, q) => `${q ? 'L' : 'M'}${mid(i).toFixed(1)} ${y(s.values[i]!).toFixed(1)}`).join('')
      return <g key={j} style={{ color: colour(j) }}>
        {c.type === 'area' && runs.map((r) => <path key={'a' + r[0]} className="vz-area" d={`${d(r)}L${mid(r.at(-1)!).toFixed(1)} ${zero.toFixed(1)}L${mid(r[0]).toFixed(1)} ${zero.toFixed(1)}z`} />)}
        {runs.map((r) => r.length > 1 ? <path key={r[0]} className="vz-line" d={d(r)} /> : <circle key={r[0]} className="vz-dot" cx={mid(r[0])} cy={y(s.values[r[0]]!)} r={4} />)}
      </g>
    })
  }, [c, w, h, font, base])
  // With a few bars of one series each says its value, so nobody has to look at the axis.
  const caps = bars && k === 1 && n <= 12 && c.series[0].values.every((v) => v === null || wide(said(v)) <= slot - 6)

  const at = (e: PointerEvent<SVGRectElement>) => { const r = e.currentTarget.getBoundingClientRect(), x = e.clientX - r.left; setPick(Math.max(0, Math.min(n - 1, bars ? Math.floor(x / slot) : Math.round(((x - padL) / Math.max(1, w - padL - padR)) * (n - 1))))) }
  const scroller = useRef<HTMLDivElement>(null)
  const keys = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && pick !== null) { setPick(null); e.stopPropagation(); return }
    const to = e.key === 'ArrowRight' ? (pick ?? -1) + 1 : e.key === 'ArrowLeft' ? (pick ?? n) - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : null
    if (to === null || e.ctrlKey || e.altKey || e.metaKey) return
    e.preventDefault(); const i = Math.max(0, Math.min(n - 1, to)), s = scroller.current; setPick(i)
    if (s && slides && (mid(i) - slot < s.scrollLeft || mid(i) + slot > s.scrollLeft + s.clientWidth)) s.scrollLeft = mid(i) - s.clientWidth / 2
  }
  // The values stand next to the place, on the side with the most room.
  const x = pick === null ? 0 : mid(pick) - slid + left, right = x < left + seen / 2, tip: CSSProperties = right ? { left: Math.max(0, x + 14) } : { right: Math.max(0, z.w - x + 14) }
  return <div ref={box} className="vz-p">
    <div className="vz-i" tabIndex={0} role="img" aria-label={`${inWords(c)} The arrow keys give each value.`} onKeyDown={keys} onBlur={() => setPick(null)}>
      {z.w > 0 && <>
        <svg className="vz-a" width={z.w} height={h} aria-hidden>
          {ticks.map((t, i) => <g key={t}><line className={t === 0 || (i === 0 && low > 0) ? 'vz-zero' : 'vz-grid'} x1={left} x2={z.w} y1={Math.round(y(t)) + 0.5} y2={Math.round(y(t)) + 0.5} /><text x={left - 10} y={y(t)} dy=".35em" textAnchor="end">{axis[i]}</text></g>)}
        </svg>
        <div ref={scroller} className="vz-s" style={{ left }} onScroll={(e) => setSlid(e.currentTarget.scrollLeft)}>
          <svg width={w} height={h} aria-hidden>
            {pick !== null && (bars ? <rect className="vz-band" x={pick * slot} y={top - 4} width={slot} height={base - top + 4} rx={4} /> : <line className="vz-cross" x1={mid(pick)} x2={mid(pick)} y1={top} y2={base} />)}
            {shapes}
            {caps && c.series[0].values.map((v, i) => v !== null && <text key={i} className="vz-cap" x={mid(i)} y={v < 0 ? y(v) + px + 2 : y(v) - 6} textAnchor="middle">{said(v)}</text>)}
            {!bars && pick !== null && c.series.map((s, j) => s.values[pick] !== null && <circle key={j} className="vz-dot" style={{ color: colour(j) }} cx={mid(pick)} cy={y(s.values[pick]!)} r={4} />)}
            {names.map(({ i, lines }) => <text key={i} y={base + 8 + px * 0.9} textAnchor="middle">{lines.map((t, q) => <tspan key={q} x={spot(i, t)} dy={q ? line : 0}>{t}</tspan>)}</text>)}
            <rect className="vz-hit" width={w} height={h} onPointerMove={at} onPointerDown={at} onPointerLeave={() => setPick(null)} />
          </svg>
        </div></>}
    </div>
    {pick !== null && <div className="vz-tip" style={tip} aria-live="polite"><b>{c.labels[pick]}</b>
      {c.series.map((s, j) => <span key={j}>{k > 1 && <i style={{ background: colour(j) }} />}<strong>{said(s.values[pick], c.unit)}</strong>{s.name && <em>{s.name}</em>}</span>)}</div>}
  </div>
}

/// The parts of a whole: one bar, and under it each part with its value. Everything can be read, so the mouse only points out which is which.
function Share({ c }: { c: Chart }) {
  const all = useMemo(() => parts(c), [c]), [on, setOn] = useState<number | null>(null), ink = (i: number) => (all[i].other ? 'var(--d)' : colour(i))
  return <div className="vz-w" onPointerLeave={() => setOn(null)}>
    <div className="vz-whole" role="img" aria-label={inWords(c)}>{all.map((p, i) => p.v > 0 && <i key={i} title={`${p.name}: ${said(p.v, c.unit)}, ${percent(p.share)}`} className={on !== null && on !== i ? 'vz-off' : undefined} style={{ flexGrow: p.share, background: ink(i) }} onPointerEnter={() => setOn(i)} />)}</div>
    <ul>{all.map((p, i) => <li key={i} className={on === i ? 'vz-on' : undefined} onPointerEnter={() => setOn(i)}><i style={{ background: ink(i) }} /><span title={p.name}>{p.name}</span><em>{said(p.v, c.unit)}</em><b>{percent(p.share)}</b></li>)}</ul>
  </div>
}

export function Table({ c }: { c: Chart }) {
  const { left, head, all } = useMemo(() => { const f = fits(c), [head, ...all] = rows(f.c, false, c); return { left: f.left, head, all } }, [c])
  return <>{left && <p className="vz-m">{left}</p>}<div className="vz-t" tabIndex={0} role="group" aria-label={`${c.title || 'The chart'}, as a table`}><table><thead><tr>{head.map((h, i) => <th key={i} scope="col">{h || <span className="hidden">Name</span>}</th>)}</tr></thead>
    <tbody>{all.map((r, n) => <tr key={n}>{r.map((x, i) => i ? <td key={i}>{x}</td> : <th key={i} scope="row">{x}</th>)}</tr>)}</tbody></table></div></>
}
export const tooMany = (c: Chart) => c.series.length > COLOURS
