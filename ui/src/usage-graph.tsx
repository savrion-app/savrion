import { useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react'
import { AgentLogo } from './kit/kit'
import { longestClock, shortDay } from './times'
import type { Seen } from './accounts'
import { at, panelsOf, story, type Line, type Panel } from './burn'
import { Seg } from './setkit'
import { agentName } from './store'
import type { UsageLimit } from './types'
import { useUsageNow } from './usage'

/// Settings, Usage: the graph of this window. How full each plan got, and at this pace when it runs out, and which account takes over.
/// Hover or the arrow keys give the numbers of a moment; the table has all of them.

const HOUR = 3_600_000
const colour = (l: Line) => (l.slot < 5 ? `var(--u${l.slot + 1})` : 'var(--s)')
const all = (l: Line) => [...l.seen, ...l.ahead.slice(1)]
const pct = (v: number) => `${Math.round(v)}%`

/// What a line says at a moment. `sure`: a number that was seen; else it is between two, or at this pace.
function valueAt(l: Line, t: number): { v: number; sure: boolean; ahead: boolean } | null {
  const p = all(l)
  if (t < p[0].t || t > p.at(-1)!.t) return null
  const hit = p.filter((x) => x.t === t).at(-1)
  if (hit) return { v: hit.v, sure: hit.is !== 'ahead' && hit.is !== 'takes', ahead: t > p.find((x) => x.is === 'now')!.t }
  const i = p.findIndex((x) => x.t > t), a = p[i - 1], b = p[i]
  return { v: a.v + ((b.v - a.v) * (t - a.t)) / (b.t - a.t), sure: false, ahead: b.t > l.seen.at(-1)!.t }
}
/// What happens at a moment, in words.
function events(p: Panel, t: number, now: number): string[] {
  const one = p.lines.length === 1, who = (l: Line, s: string) => (one ? s[0].toUpperCase() + s.slice(1) : `${l.who} ${s}`), said: string[] = []
  if (t === now) said.push('Now')
  for (const l of p.lines) {
    if (t === l.start) said.push(who(l, 'window starts'))
    if (t === l.reset) said.push(who(l, 'starts again'))
    if (t === l.out) said.push(who(l, 'runs out at this pace'))
    if (l.ahead.some((x) => x.t === t && x.is === 'takes')) said.push(who(l, 'takes over'))
    if (t !== now && l.seen.some((x) => x.t === t && x.is === 'seen')) said.push(who(l, 'seen'))
  }
  return [...new Set(said)]
}
/// The moments worth stopping at: every point, every reset and every run-out.
const moments = (p: Panel, from: number, to: number) => [...new Set(p.lines.flatMap((l) => [...all(l).map((x) => x.t), l.reset]))].filter((t) => t >= from && t <= to).sort((a, b) => a - b)

export function UsageGraph({ plans, history }: { plans: Seen[]; history: UsageLimit[] }) {
  const now = useUsageNow(), [view, setView] = useState<'graph' | 'table'>('graph')
  // What can be drawn comes first; a plan that can't is one quiet line under it.
  const panels = panelsOf(plans, history, now).sort((a, b) => Number(!a.lines.length) - Number(!b.lines.length)), lines = panels.flatMap((p) => p.lines)
  // Before the first use there is nothing to draw, and the rows above say so.
  if (!panels.length || (lines.length > 0 && lines.every((l) => l.used <= 0))) return null
  const from = Math.min(now - HOUR, ...lines.map((l) => l.start)), to = Math.min(now + 12 * HOUR, Math.max(now + HOUR, ...lines.flatMap((l) => [l.reset, ...l.ahead.map((x) => x.t)])))
  const five = lines.every((l) => l.limit.name === '5 hours')
  return <section aria-label="This window" className="burn">
    <div className="use-h"><h2>{five ? 'This 5-hour window' : 'This window'}</h2>{lines.length > 0 && <Seg label="Shown as" value={view} of={[['graph', 'Graph'], ['table', 'Table']]} set={setView} />}</div>
    {panels.map((p, i) => {
      // A plan without a reset time has no window to draw: said in the place of the graph, or under it when others have one.
      const blind = !p.blind.length ? '' : p.lines.length ? `No line for ${p.blind.join(' and ')}: ${agentName(p.kind)} doesn’t say when ${p.blind.length > 1 ? 'their windows' : 'its window'} started` : `No line for ${agentName(p.kind)}: it doesn’t say when its window started`
      const dashed = p.lines.some((l) => l.ahead.length), early = p.end.is === 'unknown' && !p.lines.some((l) => l.used >= 100)
      if (!p.lines.length) return <p className="burn-no lone" key={p.kind}><AgentLogo a={p.kind} z={16} />{blind}</p>
      // What one account says stands in its row above. Here only what the graph adds: that it is too early (only when no way ahead is
      // drawn), or how several accounts go on after each other.
      const rough = p.lines.some((l) => l.rough), said = early && dashed ? '' : p.lines.length > 1 || early || rough ? story(p) : ''
      return <div className="burn-p" key={p.kind}>
        <div className={p.lines.length > 1 ? 'burn-h many' : 'burn-h'}><p><AgentLogo a={p.kind} z={16} /><b>{agentName(p.kind)}</b>{said && <span title={rough ? 'From the average of this window. It gets better after 10 minutes of use' : p.end.is === 'unknown' ? 'Savrion tells the pace after 10 minutes and a few percent of use in this window' : undefined}>{said}</span>}</p>
          {view === 'graph' && (i === 0 || p.lines.length > 1) && <div className="burn-k" aria-hidden>
            {p.lines.length > 1 && p.lines.map((l) => <span key={l.key}><i style={{ background: colour(l) }} />{l.who}</span>)}
            {i === 0 && <>{panels.some((x) => x.lines.some((l) => l.ahead.length)) && <span><i className="dash" />At this pace</span>}<span><i className="tick" />Starts again</span></>}</div>}</div>
        {(view === 'graph' ? <Plot p={p} from={from} to={to} now={now} said={story(p)} small={panels.length > 1} /> : <Table p={p} from={from} to={to} now={now} />)}
        {blind && <p className="burn-no">{blind}</p>}
      </div>
    })}
  </section>
}

/// A long account name would run out of the graph; the whole name stands in the lines above it.
const brief = (s: string) => (s.length > 22 ? `${s.slice(0, 20).trimEnd()}…` : s)
let ruler: CanvasRenderingContext2D | null | undefined
/// The graph draws every digit as wide as a 0 (tabular-nums), and a canvas can't, so it measures zeros. Else times come out too narrow and touch.
const widthOf = (t: string, font: string, px: number) => { const s = t.replace(/\d/g, '0'); ruler ??= document.createElement('canvas').getContext('2d'); if (!ruler) return s.length * px * 0.56; ruler.font = font; return ruler.measureText(s).width }

function Plot({ p, from, to, now, said, small }: { p: Panel; from: number; to: number; now: number; said: string; small: boolean }) {
  const box = useRef<HTMLDivElement>(null), [size, setSize] = useState({ w: 0, px: 12, font: '12px sans-serif' }), [pick, setPick] = useState<number | null>(null)
  useLayoutEffect(() => {
    const e = box.current!
    const read = () => { const s = getComputedStyle(e), px = parseFloat(s.fontSize) || 12; setSize({ w: e.clientWidth, px, font: `${s.fontWeight} ${px}px ${s.fontFamily}` }) }
    read(); const o = new ResizeObserver(read); o.observe(e); return () => o.disconnect()
  }, [])
  const { w, px, font } = size, lane = Math.round(px * 1.4), padL = Math.round(widthOf('100%', font, px)) + 8, padR = 6
  const x = (t: number) => padL + ((t - from) / (to - from)) * (w - padL - padR)
  const path = (pts: { t: number; v: number }[]) => pts.map((q, i) => `${i ? 'L' : 'M'}${x(q.t).toFixed(1)} ${y(q.v).toFixed(1)}`).join(' ')
  const one = p.lines.length === 1, who = (l: Line) => (one ? '' : `${l.who} `)
  const stops = moments(p, from, to), cur = pick === null ? null : stops[pick]

  // Labels over the plot: when each runs out. Up to three rows, as many as they need; one that fits nowhere is left to the hover and the table.
  type Tag = { x: number; text: string; reset: boolean; of: string; lane?: number }
  const tags: Tag[] = [
    ...p.lines.filter((l) => l.out).map((l) => ({ x: x(l.out!), text: `${one ? 'Out' : `${brief(l.who)} out`} ~${at(l.out!)}`, reset: false, of: l.key })),
  ]
  const taken: [number, number][][] = [[], [], []]
  for (const g of tags.sort((a, b) => Number(a.reset) - Number(b.reset) || a.x - b.x)) {
    const half = widthOf(g.text, font, px) / 2 + 6, left = Math.min(Math.max(g.x - half, padL - 4), w - 2 * half), right = left + 2 * half
    const k = [0, 1, 2].find((n) => taken[n].every(([a, b]) => right <= a || left >= b))
    if (k === undefined) continue
    g.lane = k; taken[k].push([left, right]); g.x = left + half
  }
  const rows = Math.max(1, taken.filter((r) => r.length).length), plotH = small ? 108 : 128, top = lane * rows + 8, base = top + plotH, h = base + lane + 6
  const y = (v: number) => top + plotH * (1 - Math.min(100, Math.max(0, v)) / 100)
  // Under the plot: Now, then the time each window starts again (under its dashed line), then whole hours where they fit.
  const hourPx = (w - padL - padR) / ((to - from) / HOUR), every = [1, 2, 3, 4, 6].find((n) => n * hourPx >= widthOf(longestClock()[0], font, px) + 18) ?? 6
  // Labels are measured where they are drawn, pulled in from the edges, so two never touch.
  const spot = (t: number, text: string) => { const half = widthOf(text, font, px) / 2; return Math.max(half, Math.min(x(t), w - half)) }
  const under: { t: number; text: string; is: 'now' | 'reset' | 'hour' }[] = [], free = (t: number, text: string) => { const half = widthOf(text, font, px) / 2 + 18; return under.every((u) => Math.abs(spot(u.t, u.text) - spot(t, text)) >= half + widthOf(u.text, font, px) / 2) }
  under.push({ t: now, text: 'Now', is: 'now' })
  for (const r of [...new Set(p.lines.map((l) => l.reset))].filter((t) => t <= to).sort((a, b) => a - b)) if (free(r, at(r))) under.push({ t: r, text: at(r), is: 'reset' })
  if (to - from > 48 * HOUR) { for (const d = new Date(new Date(from).setHours(24, 0, 0, 0)); +d <= to; d.setDate(d.getDate() + 1)) if (free(+d, shortDay(d))) under.push({ t: +d, text: shortDay(d), is: 'hour' }) }
  else for (let t = Math.ceil(from / HOUR) * HOUR; t <= to; t += HOUR) if (new Date(t).getHours() % every === 0 && free(t, at(t))) under.push({ t, text: at(t), is: 'hour' })
  const near = (e: PointerEvent<SVGRectElement>) => {
    const r = e.currentTarget.getBoundingClientRect(), mx = e.clientX - r.left + padL
    let best = 0
    stops.forEach((t, i) => { if (Math.abs(x(t) - mx) < Math.abs(x(stops[best]) - mx)) best = i })
    setPick(best)
  }
  const keys = (e: KeyboardEvent) => {
    const i = pick ?? stops.indexOf(now), n = e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? stops.length - 1 : null
    if (e.key === 'Escape' && pick !== null) { setPick(null); e.stopPropagation(); return }
    if (n === null) return
    e.preventDefault(); setPick(Math.max(0, Math.min(stops.length - 1, n)))
  }
  const tip = cur === null ? null : { t: cur, said: events(p, cur, now), rows: p.lines.map((l) => ({ l, at: valueAt(l, cur) })).filter((r) => r.at) }
  // The tooltip goes where the lines aren't: under them on the right (later is higher), else over them on the left (earlier is lower).
  // Its width from its longest line: the words of the moment, or a row (key, number, name).
  const wide = !tip ? 0 : 24 + Math.max(widthOf(tip.said.join(' · '), font, px), ...tip.rows.map(({ l, at: v }) => 22 + widthOf(`~100% ${who(l)}${v!.ahead ? 'at this pace' : ''}`, font, px)))
  const right = cur !== null && x(cur) + 12 + wide <= w, place = cur === null ? {} : right ? { left: x(cur) + 12, bottom: h - base } : { right: w - x(cur) + 12, top }

  // The graph is one picture for a screen reader; the numbers of the moment the arrow keys pick are read from the tooltip, next to it.
  return <div ref={box} className="burn-g"><div className="burn-i" tabIndex={0} role="img" aria-label={`${agentName(p.kind)}: ${said || 'how full this window is'}. The arrow keys give the numbers of each moment`}
    onKeyDown={keys} onFocus={() => setPick((x) => x ?? Math.max(0, stops.indexOf(now)))} onBlur={() => setPick(null)}>
    {w > 0 && <svg width={w} height={h} aria-hidden>
      {[0, 50, 100].map((v) => <g key={v}><line className="grid" x1={padL} x2={w - padR} y1={y(v)} y2={y(v)} /><text className="ax" x={padL - 8} y={y(v)} dy="0.35em" textAnchor="end">{v}%</text></g>)}
      <line className="now" x1={x(now)} x2={x(now)} y1={top} y2={base} />
      {p.lines.filter((l) => l.reset <= to).map((l) => { return <line key={l.key} className="reset" x1={x(l.reset)} x2={x(l.reset)} y1={top} y2={base} /> })}
      {p.lines.map((l) => <g key={l.key} style={{ color: colour(l) }}>
        {/* The way ahead has a soft ground, so it stands out. With more accounts the grounds would cover each other. */}
        {one && l.ahead.length > 1 && <path className="ground" d={`${path(l.ahead)} L${x(l.ahead.at(-1)!.t).toFixed(1)} ${base} L${x(now).toFixed(1)} ${base} Z`} />}
        <path className="seen" d={path(l.seen)} />
        {l.ahead.length > 1 && <path className="ahead" d={path(l.ahead)} />}
        <circle className="dot" cx={x(now)} cy={y(l.used)} r={4} />
        {l.out && <circle className="dot" cx={x(l.out)} cy={y(100)} r={4} />}
        {/* A line that reaches its reset first ends in what it stands at then. */}
        {!l.out && l.ahead.length > 1 && l.ahead.at(-1)!.t === l.reset && <text className="tag soft" x={x(l.reset) - 8} y={y(l.ahead.at(-1)!.v) - 8} textAnchor="end">~{pct(l.ahead.at(-1)!.v)}</text>}
      </g>)}
      {tags.filter((g) => g.lane !== undefined).map((g) => <text key={g.of + g.reset} className={g.reset ? 'tag soft' : 'tag'} x={g.x} y={top - 8 - g.lane! * lane} textAnchor="middle">{g.text}</text>)}
      {under.map((u) => <text key={u.is + u.t} className={`ax ${u.is}-t`} x={spot(u.t, u.text)} y={base + lane + 3} textAnchor="middle">{u.text}</text>)}
      {cur !== null && <g className="cross"><line x1={x(cur)} x2={x(cur)} y1={top} y2={base} />{tip!.rows.map(({ l, at: v }) => <circle key={l.key} className="dot" style={{ color: colour(l) }} cx={x(cur)} cy={y(v!.v)} r={4} />)}</g>}
      <rect className="hit" x={padL} y={0} width={Math.max(0, w - padL - padR)} height={h} onPointerMove={near} onPointerLeave={() => setPick(null)} />
    </svg>}</div>
    {tip && <div className="burn-tip" style={place} aria-live="polite">
      <b>{at(tip.t)}</b>{tip.said.length > 0 && <small>{tip.said.join(' · ')}</small>}
      {tip.rows.map(({ l, at: v }) => <span key={l.key}><i className={v!.ahead ? 'dash' : undefined} style={{ color: colour(l) }} /><strong>{v!.sure ? '' : '~'}{pct(v!.v)}</strong>{(!one || v!.ahead) && <em>{`${who(l)}${v!.ahead ? 'at this pace' : ''}`.trim()}</em>}</span>)}
    </div>}
  </div>
}

/// The same as the graph, as a table: each moment, what each account stood at, and what happened.
function Table({ p, from, to, now }: { p: Panel; from: number; to: number; now: number }) {
  const stops = moments(p, from, to), one = p.lines.length === 1
  return <div className="tab burn-t" role="table" aria-label={`${agentName(p.kind)}, this window`} style={{ '--cols': `64rem ${p.lines.map(() => 'minmax(64rem, 96rem)').join(' ')} minmax(0, 1fr)` } as object}>
    <div role="row" className="tab-h"><span role="columnheader">Time</span>{p.lines.map((l) => <span role="columnheader" key={l.key}>{one ? 'Used' : l.who}</span>)}<span role="columnheader">What happens</span></div>
    {stops.map((t) => <div role="row" className={`tab-r${t === now ? ' now' : ''}`} key={t}>
      <span role="cell">{at(t)}</span>
      {p.lines.map((l) => { const v = valueAt(l, t); return <span role="cell" key={l.key} title={v && !v.sure ? (v.ahead ? 'At this pace' : 'Between two numbers that were seen') : undefined}>{v ? `${v.sure ? '' : '~'}${pct(v.v)}` : ''}</span> })}
      <span role="cell">{events(p, t, now).join(', ')}</span>
    </div>)}
  </div>
}
