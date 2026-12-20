import { memo, useId, type CSSProperties } from 'react'
import './orbit.css'

export type PlanetState = 'working' | 'needs' | 'done' | 'failed'

const palettes = [
  ['#fff4ff', '#d1aaff', '#8954fa', '#35178e'], ['#e8ffff', '#7efefa', '#12bbc9', '#064184'],
  ['#fff3ff', '#ffabd9', '#ef4c9a', '#780657'], ['#fffee0', '#ffe595', '#ffa438', '#a73408'],
  ['#ebfff7', '#9bffbf', '#2cce8c', '#025a57'], ['#e0f9ff', '#77daff', '#3580fb', '#202790'],
  ['#ffffff', '#dce7ed', '#8f9fac', '#283b4c'], ['#e0f6dd', '#96d5b3', '#419072', '#16493d'],
  ['#fff3db', '#ffbf91', '#e36155', '#8e203f'], ['#f3f5ff', '#b6bbff', '#7177fa', '#43219c'],
]

function hash(id: string) {
  let h = 2166136261
  for (let i = 0; i < id.length; i++) h = Math.imul(h ^ id.charCodeAt(i), 16777619)
  return (h ^ h >>> 16) >>> 0
}

// Pass every helper in creation order, including folded and filtered rows. Each
// group of ten gets every colour once. Later groups pair them with new shapes.
export function planetVariants(ids: Iterable<string>) {
  const values = new Map<string, number>(), used = new Set<number>(), n = palettes.length
  function add(id: string) {
    if (values.has(id)) return
    const base = values.size - values.size % n
    let i = hash(id) % n
    while (used.has(i)) i = (i + 1) % n
    values.set(id, base + i)
    used.add(i)
    if (used.size === n) used.clear()
  }
  for (const id of ids) add(id)
  return { add, get: (id: string) => values.get(id) }
}

// One observer across lists, including when a chat is beside another chat.
let observer: IntersectionObserver | undefined
const watched = new Set<Element>()
const visible = new Set<Element>()
function visibility() {
  for (const el of visible) el.toggleAttribute('data-moving', !document.hidden)
}
function watch(el: HTMLSpanElement) {
  if (!observer) {
    document.addEventListener('visibilitychange', visibility)
    observer = new IntersectionObserver((entries, source) => {
      if (source !== observer) return
      for (const entry of entries) {
        if (!watched.has(entry.target)) continue
        const on = entry.isIntersecting && entry.intersectionRatio > 0
        if (on) visible.add(entry.target)
        else visible.delete(entry.target)
        entry.target.toggleAttribute('data-moving', on && !document.hidden)
      }
    }, { threshold: [0, 0.001] })
  }
  watched.add(el)
  observer.observe(el)
  return () => {
    observer?.unobserve(el)
    watched.delete(el)
    visible.delete(el)
    el.removeAttribute('data-moving')
    if (!watched.size) {
      observer?.disconnect()
      observer = undefined
      document.removeEventListener('visibilitychange', visibility)
    }
  }
}

const bands = [
  null,
  ['M0 16 Q32 60 100 47 V64 Q32 74 0 29Z', 'M0 40 Q38 83 100 70 V85 Q30 95 0 47Z'],
  null,
  ['M-3 80 C24 12 63 77 94 0 L99 41 C60 88 39 22 3 98Z'],
  ['M10 59Q60 78 90 12Q86 85 10 76Z'],
  null,
  ['M0 7 Q35 83 100 48 Q55 98 0 36Z', 'M0 10 Q37 88 104 48 Q74 103 0 80Z'],
  null,
  ['M-3 32C24 -2 65 64 103 20V40C61 74 28 10 0 54Z'],
  ['M0 30Q77 106 88 0H120V120H0', 'M0 49Q77 109 95 0H120V120H0'],
]

const marks = {
  needs: 'M4.3 4.5a1.7 1.7 0 1 1 2.6 1.5c-.6.35-.9.65-.9 1.2M6 9.3v.1',
  done: 'M1.5 6L4.5 9L10.5 3',
  failed: 'M3 3L9 9M9 3L3 9',
}

// Decorative. The adjacent row supplies the helper name, state and activity.
export const Planet = memo(function Planet({ id, state, size, variant }: {
  id: string; state: PlanetState; size: 16 | 24 | 40; variant?: number
}) {
  const key = useId(), seed = hash(id), n = palettes.length, v = variant ?? seed % n
  const [a, b, c, d] = palettes[v % n]
  const shape = (v + Math.floor(v / n) * 3) % n, band = bands[shape]
  const tilt = shape === 0 ? -31 : shape === 2 ? 19 : shape === 5 ? -61 : 0
  const speed = 5.2 + (seed % 1900) / 1000
  const style = {
    width: size, height: size, fontSize: size,
    '--moon': a, '--tint': c, '--period': speed + 's', '--phase': -speed * (seed >>> 16) / 65536 + 's',
  } as CSSProperties
  const url = (suffix: string) => 'url(#' + key + suffix + ')'
  const work = state === 'working'
  return <span className="orbit-planet" style={style} aria-hidden="true" data-planet={id} data-state={state} data-variant={v}
    ref={work || state === 'needs' ? watch : undefined}>
    <span className="orbit-glow" />
    <svg viewBox="0 0 100 100" className="orbit-world">
      <defs>
        <radialGradient id={key + 'sphere'} cx="73%" cy="15%" r="96%">
          <stop stopColor={a} /><stop offset=".22" stopColor={b} /><stop offset=".56" stopColor={c} /><stop offset="1" stopColor={d} />
        </radialGradient>
        {tilt !== 0 && <linearGradient id={key + 'ring'} x2="95%" y1="100%" y2="10%">
          <stop stopColor={c} /><stop offset=".38" stopColor={b} /><stop offset=".8" stopColor={a} /><stop offset="1" stopColor={b} />
        </linearGradient>}
        {shape === 7 && <mask id={key + 'cut'}><rect width="100" height="100" fill="white" />
          <path d="M2.5 77.5C40 74 71 46 78 2.5" stroke="black" strokeWidth="10.5" fill="none" /></mask>}
        <clipPath id={key + 'disc'}><circle cx="50" cy="50" r={tilt ? 34 : shape === 7 ? 43.5 : 42} /></clipPath>
        <linearGradient id={key + 'shine'}><stop stopColor="white" stopOpacity="0" /><stop offset=".5" stopColor="white" stopOpacity=".33" /><stop offset="1" stopColor="white" stopOpacity="0" /></linearGradient>
      </defs>
      {tilt !== 0 && <ellipse transform={`rotate(${tilt} 50 50)`} cx="50" cy="50" rx="47" ry="14" fill="none" stroke={c} strokeWidth="5" />}
      <g clipPath={url('disc')} mask={shape === 7 ? url('cut') : undefined}>
        <rect width="100" height="100" fill={url('sphere')} />
        {band?.[1] && <path d={band[1]} fill={d} opacity=".55" />}
        {band && <path d={band[0]} fill={shape === 9 ? b : a} opacity=".72" />}
        <rect className="orbit-light" width="70" height="100" fill={url('shine')} />
      </g>
      {tilt !== 0 && <path transform={`rotate(${tilt} 50 50)`} d="M0 49C4 70 95 70 100 49C97 79 4 79 0 49" fill={url('ring')} />}
    </svg>
    <span className="orbit-moon" />
    <svg className="orbit-mark" viewBox="0 0 12 12" stroke="currentColor" fill="none" strokeWidth={state === 'needs' ? 1.55 : 2.1} strokeLinecap="round" strokeLinejoin="round">
      {!work && <path d={marks[state]} />}
    </svg>
  </span>
})
