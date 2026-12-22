import { type CSSProperties, useId } from 'react'
import { cx } from './kit'
import './gauge.css'

/// How much of a plan is used: an arc with a round end on a soft track. Calm in the colour of Savrion while there is room, amber
/// when it gets tight and red when it is gone, shifting smoothly in between. A new number fills in. Null: not known, a grey dash.
/// On its own, apart from the marks of tasks, so it can stay or go by itself.
export const Gauge = ({ p, z = 16 }: { p: number | null; z?: number }) => {
  const id = 'gt' + useId().replace(/[^\w-]/g, ''), w = z * 0.16, r = (z - w) / 2, c = 2 * Math.PI * r, at = p === null ? 0 : Math.min(100, Math.max(0, p)), h = z / 2
  const warm = Math.min(1, Math.max(0, (at - 60) / 25)) * 100, hot = Math.min(1, Math.max(0, (at - 88) / 12)) * 100
  const tone = `color-mix(in oklch, color-mix(in oklab, var(--ion) ${100 - warm}%, var(--g-amb)) ${100 - hot}%, var(--g-red))`
  return <i className={cx('gauge', p === null && 'g-none')} style={{ '--g': tone } as CSSProperties}><svg aria-hidden width={z + 'rem'} height={z + 'rem'} viewBox={`0 0 ${z} ${z}`}>
    <defs><linearGradient id={id} x1="0" y1="0" x2="1" y2="1"><stop offset="0" className="g-t0" /><stop offset="1" className="g-t1" /></linearGradient></defs>
    <circle className="g-track" cx={h} cy={h} r={r} strokeWidth={w} stroke={p === null ? undefined : `url(#${id})`} />
    {p === null ? <path className="g-dash" d={`M${h - z * 0.14} ${h}h${z * 0.28}`} strokeWidth={w * 0.9} /> : <circle className="g-arc" cx={h} cy={h} r={r} strokeWidth={w} strokeDasharray={`${(c * at) / 100} ${c}`} opacity={at > 0 ? 1 : 0} transform={`rotate(-90 ${h} ${h})`} />}</svg></i>
}
