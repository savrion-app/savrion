import { type ReactNode, useLayoutEffect, useRef } from 'react'

/// The parts of the kit that the first screen doesn't draw. Not in kit.tsx, which is in the first script.

export const Ring = ({ p, z = 14, w = 2.2, children }: { p: number; z?: number; w?: number; children?: ReactNode }) => {
  const r = (z - w) / 2, c = 2 * Math.PI * r
  return <span className="ring"><svg aria-hidden width={z + 'rem'} height={z + 'rem'} viewBox={`0 0 ${z} ${z}`}><circle cx={z / 2} cy={z / 2} r={r} fill="none" stroke="var(--l2)" strokeWidth={w} />
    <circle className="fill" cx={z / 2} cy={z / 2} r={r} fill="none" stroke="currentColor" strokeWidth={w} strokeDasharray={`${(c * p) / 100} ${c}`} transform={`rotate(-90 ${z / 2} ${z / 2})`} /></svg>{children && <b>{children}</b>}</span>
}
/// Goes around what scrolls, for a bar that lies over the content instead of next to it. So a coloured line runs to the edge.
export function Over({ children }: { children: ReactNode }) {
  const el = useRef<HTMLDivElement>(null), inner = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const bar = el.current!.firstElementChild as HTMLElement, box = el.current!.parentElement!
    const size = () => { const h = box.clientHeight, all = box.scrollHeight, t = Math.max(32, (h * h) / all); return { t, way: h - t - 4, far: all - h } }
    const place = () => { const { t, way, far } = size(); bar.style.display = far > 1 ? '' : 'none'; bar.style.height = t + 'px'; bar.style.transform = `translateY(${2 + (way * box.scrollTop) / Math.max(1, far)}px)` }
    const hold = (e: PointerEvent) => {
      const y = e.clientY, from = box.scrollTop, { way, far } = size()
      e.preventDefault(); bar.setPointerCapture(e.pointerId)
      const drag = (m: PointerEvent) => { box.scrollTop = from + ((m.clientY - y) * far) / way }
      bar.addEventListener('pointermove', drag); bar.addEventListener('lostpointercapture', () => bar.removeEventListener('pointermove', drag), { once: true })
    }
    const ro = new ResizeObserver(place)
    place(); ro.observe(box); ro.observe(inner.current!); box.addEventListener('scroll', place, { passive: true }); bar.addEventListener('pointerdown', hold)
    return () => { ro.disconnect(); box.removeEventListener('scroll', place); bar.removeEventListener('pointerdown', hold) }
  }, [])
  return <><div ref={el} className="over-bar" aria-hidden><i /></div><div ref={inner}>{children}</div></>
}
/// A card for anything that stops an agent: the mark, the question, what it is about, the answers.
export const Card = ({ mark, title, n, children, acts, label }: { mark: ReactNode; title: ReactNode; n?: ReactNode; children?: ReactNode; acts?: ReactNode; label?: string }) => (
  <section className="card" aria-label={label ?? (typeof title === 'string' ? title : undefined)}>
    <div className="card-t">{mark}<h2>{title}</h2>{n && <small>{n}</small>}</div>
    <div className="card-b" tabIndex={-1}>{children}</div>
    {acts && <div className="acts">{acts}</div>}
  </section>
)
