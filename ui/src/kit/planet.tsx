import { memo, useEffect, useRef, useState, type MouseEvent } from 'react'
import noise from './noise.png'

/// The planet: a disc with the sun just behind its edge. It is made of still layers, and only `turn` moves, as one picture.
/// So it costs nothing while you work.
type P = { w: number; h: number; top: number; R: number; cx?: number; sx?: number; k?: number; light: boolean; id: string }

/// They follow your colour and the theme. theme.ts sets them.
const c = { hot: 'var(--sun-hot)', a: 'var(--sun-a)', b: 'var(--sun-b)', c: 'var(--sun-c)', d: 'var(--sun-d)', e: 'var(--sun-e)', body: 'var(--sun-body)', limb: 'var(--sun-limb)', i: 'var(--sun-i)', m: 'var(--sun-m)' }

/// Its blurred layers make the first picture after the start slow without a graphics card. So the page is drawn first and the
/// planet a frame later. After that it's drawn at once, also on another screen.
let drawn = false
export const Planet = memo(({ w, h, top, R, cx = w / 2, sx = w / 2, k = 1, light, id }: P) => {
  const [on, setOn] = useState(drawn)
  useEffect(() => { if (!on) requestAnimationFrame(() => setTimeout(() => { drawn = true; setOn(true) })) }, [])
  if (!on) return <div className="planet" aria-hidden />
  const sy = top + R - Math.sqrt(R * R - (sx - cx) ** 2), q = Math.sqrt(k)
  const v = (x: 'a' | 'b' | 'c' | 'd' | 'e' | 'i' | 'm' | 'limb', o: number) => `rgba(${c[x]},${o})`, px = (n: number) => n * k + 'px'
  const arc = `M${cx - R} ${top + R}A${R} ${R} 0 0 1 ${cx + R} ${top + R}`
  const line = (width: number, o: number, blur: number, g: 'a' | 'b') => <path d={arc} fill="none" stroke={`url(#${id}${g})`} strokeWidth={width} strokeOpacity={o} style={blur ? { filter: `blur(${blur}px)` } : undefined} />
  const grad = (g: string, r: number, s: [number, string, number][]) => (
    <radialGradient id={id + g} gradientUnits="userSpaceOnUse" cx={sx} cy={sy} r={r * k}>{s.map(([o, col, a]) => <stop key={o} offset={o} stopColor={col} stopOpacity={a} />)}</radialGradient>)
  const rgb = (x: 'a' | 'b' | 'c' | 'd' | 'e' | 'limb') => `rgb(${c[x]})`
  return (
    <div className="planet" aria-hidden>
      <div className="turn" style={{ transformOrigin: `${cx}px ${top + R}px` }}>
        <div className="glow" style={{ background: [
          `radial-gradient(ellipse ${px(150)} ${px(74)} at ${sx + 34 * k + 240}px ${sy + 240}px, ${v('m', .27)}, ${v('m', .13)} 34%, ${v('m', .05)} 68%, transparent)`,
          `radial-gradient(ellipse ${px(270)} ${px(128)} at ${sx + 240}px ${sy + 240}px, ${v('b', .46)}, ${v('c', .33)} 20%, ${v('c', .17)} 42%, ${v('d', .075)} 64%, ${v('e', .02)} 84%, transparent)`,
          `radial-gradient(ellipse ${px(420)} ${px(150)} at ${sx - 120 * k + 240}px ${sy + 14 * k + 240}px, ${v('i', .3)}, ${v('i', .15)} 34%, ${v('i', .05)} 64%, transparent)`].join(', ') }} />
        <div className="sun" style={{ left: sx - 110 * k, top: sy - 46 * k, width: 220 * k, height: 92 * k, background: `radial-gradient(ellipse 30% 50% at 50% 50%, ${v('a', .34)}, ${v('b', .13)} 42%, transparent)` }} />
        <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`}>
          <defs>
            {grad('a', 300, [[0, c.hot, 1], [.12, rgb('a'), 1], [.32, rgb('b'), .95], [.58, rgb('c'), .6], [.82, rgb('d'), .25], [1, rgb('e'), 0]])}
            {grad('b', 420, [[0, rgb('b'), .95], [.35, rgb('c'), .7], [.7, rgb('d'), .28], [1, rgb('e'), 0]])}
            {grad('c', 150, [[0, rgb('limb'), .5], [.4, rgb('limb'), .26], [.75, rgb('limb'), .07], [1, rgb('limb'), 0]])}
            <clipPath id={id + 'd'}><path d={arc} /></clipPath>
          </defs>
          {line(26 * q, .5, 12 * q, 'b')}{line(9, .75, 4, 'b')}
          <circle cx={cx} cy={top + R} r={R} fill={c.body} />
          <g clipPath={`url(#${id}d)`}><rect x={cx - R} y={top} width={2 * R} height={R} fill={`url(#${id}c)`} /></g>
          {line(3, .55, 1.4, 'a')}{line(1.4, 1, 0, 'a')}
        </svg>
        {!light && <div style={{ left: sx - 110 * k, top: sy - 34 * k, width: 220 * k, height: 68 * k, transform: `rotate(${Math.asin((sx - cx) / R) * 57.3}deg)`, background: `radial-gradient(ellipse 48% 7% at 50% 50%, rgba(255,255,255,.95), ${v('a', .6)} 30%, ${v('b', .22)} 62%, transparent)` }} />}
      </div>
      {/* Without this the long gradients show bands. */}
      <div className="noise" style={{ backgroundImage: `url(${noise})` }} />
    </div>
  )
})

/// The send button. Grey while the box is empty. It fills with the bright colour once there is something to send, and the
/// arrow flies off when you send. A square stops the agent when the box is empty while it works. What runs shows in the
/// sidebar, so nothing here moves by itself.
/// `quiet`: a card above has the bright button, so Stop stays grey.
const face = { 'aria-hidden': true, width: '16rem', height: '16rem', viewBox: '0 0 16 16', fill: 'none' } as const
const arrow = <path d="M8 13V3.5M3.8 7.6 8 3.4l4.2 4.2" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
/// Stop comes where Send was, so quick presses after Send on it aren't meant for Stop, and neither is a press by hand from before Stop could be
/// seen: on a slow computer it can come much later than the press. Escape stops at once, and so does the next press.
let went = -1e3
export const SendButton = ({ run, halts = run, full, quiet, onClick }: { run: boolean; halts?: boolean; full: boolean; quiet?: boolean; onClick: () => void }) => {
  const stop = halts && !full, [sent, setSent] = useState(0), seen = useRef(Infinity), down = useRef(0)
  useEffect(() => {
    if (!stop) return
    // The second frame begins when the first one, with Stop in it, was drawn. 150 ms is about what an eye needs.
    let f = requestAnimationFrame(() => { f = requestAnimationFrame((t) => { seen.current = t + 150 }) })
    return () => { cancelAnimationFrame(f); seen.current = Infinity }
  }, [stop])
  const press = (e: MouseEvent<HTMLButtonElement>) => {
    // A press begins when the button goes down. A click has the time of letting go.
    const from = down.current || e.timeStamp; down.current = 0
    if (stop && (e.timeStamp - went < (e.detail > 1 ? 1000 : 500) || (e.detail && from < seen.current))) return
    if (full) {
      went = e.timeStamp
      setSent(sent + 1)
      if (!document.documentElement.dataset.motion && !matchMedia('(prefers-reduced-motion: reduce)').matches) e.currentTarget.animate({ boxShadow: ['0 0 0 0 color-mix(in srgb, var(--pri) 45%, transparent)', '0 0 0 12px transparent'] }, { duration: 480, easing: 'ease-out' })
    }
    onClick()
  }
  return (
    <button type="button" className={`send${run ? ' run' : ''}${full ? ' full' : ''}${stop ? ' stop' : ''}${quiet && stop ? ' quiet' : ''}`} aria-label={stop ? 'Stop' : 'Send'} title={stop ? 'Stop, Esc' : 'Send, Enter'} aria-disabled={(!halts && !full) || undefined} onPointerDown={(e) => { down.current = e.timeStamp }} onClick={press} onKeyDown={(e) => { if (e.repeat && e.key === 'Enter') e.preventDefault() }}>
      {sent > 0 && <svg key={sent} className="off" {...face}>{arrow}</svg>}
      <svg key={stop ? 'stop' : `go${sent}`} className={stop || sent ? 'in' : undefined} {...face}>{stop ? <rect x="4" y="4" width="8" height="8" rx="1.5" fill="currentColor" /> : arrow}</svg>
    </button>
  )
}
