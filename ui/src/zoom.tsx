import { type PointerEvent as Press, type RefObject, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { B, cx } from './kit/kit'
import { speak } from './ui'
import './zoom.css'

/// Larger and smaller, for everything that is looked at: the same keys, wheel, drag and buttons for each.
/// `k`: how large it is now, 1 is its own size. `whole`: it's as large as fits.
export type Zoom = { k: number; whole: boolean; to: (k: number, at?: [number, number]) => void; fit: () => void; key: (e: { key: string; ctrlKey: boolean; altKey: boolean; metaKey: boolean }) => boolean }
export const STEP = 1.2
const LEAST = 0.01, MOST = 64

/// `fit`: how large it is when it fits, asked again whenever it's drawn.
export function useZoom(box: RefObject<HTMLElement | null>, fit: number): Zoom {
  const [z, setZ] = useState<number | null>(null), k = z ?? fit, go = useRef<{ x: number; y: number; px: number; py: number; k: number } | null>(null)
  // What was under the pointer stays under it, and without a pointer what was in the middle.
  const to = (want: number, at?: [number, number]) => {
    const b = box.current, n = Math.max(LEAST, Math.min(MOST, want))
    if (b) {
      const r = b.getBoundingClientRect(), i = b.querySelector('img')?.getBoundingClientRect(), px = at ? at[0] : r.left + b.clientWidth / 2, py = at ? at[1] : r.top + b.clientHeight / 2
      if (i?.width) go.current = { x: (px - i.left) / i.width, y: (py - i.top) / i.height, px, py, k: n }
    }
    setZ(n); speak(`${Math.round(n * 100)}%`)
  }
  useLayoutEffect(() => {
    const b = box.current, w = go.current, i = b?.querySelector('img')?.getBoundingClientRect()
    go.current = null
    if (!b || !w || !i) return
    b.scrollLeft += i.left + w.x * i.width - w.px; b.scrollTop += i.top + w.y * i.height - w.py
  }, [k])
  const now = useRef({ k, to }); now.current = { k, to }
  // Ctrl and the wheel make it larger here, and not the window. Two fingers do the same: as a wheel, or in WebKit as a gesture.
  useEffect(() => {
    const b = box.current
    if (!b) return
    let from = 1
    const wheel = (e: WheelEvent) => { if (!e.ctrlKey && !e.metaKey) return; e.preventDefault(); e.stopPropagation(); now.current.to(now.current.k * Math.max(1 / 1.3, Math.min(1.3, Math.exp(-e.deltaY * 0.00182))), [e.clientX, e.clientY]) }
    const start = (e: Event) => { e.preventDefault(); from = now.current.k }, turn = (e: Event) => { e.preventDefault(); const g = e as Event & { scale: number; clientX: number; clientY: number }; now.current.to(from * g.scale, [g.clientX, g.clientY]) }
    b.addEventListener('wheel', wheel, { passive: false }); b.addEventListener('gesturestart', start); b.addEventListener('gesturechange', turn)
    return () => { b.removeEventListener('wheel', wheel); b.removeEventListener('gesturestart', start); b.removeEventListener('gesturechange', turn) }
  }, [])
  return { k, whole: z === null, to, fit: () => { setZ(null); speak('Fits') }, key: (e) => {
    if (e.ctrlKey || e.altKey || e.metaKey) return false
    if (e.key === '+' || e.key === '=') to(k * STEP); else if (e.key === '-') to(k / STEP); else if (e.key === '0') setZ(null); else return false
    return true
  } }
}

/// Moves what is larger than its place along with the pointer.
export function grab(e: Press) {
  if (e.button) return
  const b = e.currentTarget as HTMLElement, x = e.clientX + b.scrollLeft, y = e.clientY + b.scrollTop
  const mv = (m: PointerEvent) => { b.scrollLeft = x - m.clientX; b.scrollTop = y - m.clientY }
  b.setPointerCapture(e.pointerId); b.addEventListener('pointermove', mv); b.addEventListener('lostpointercapture', () => b.removeEventListener('pointermove', mv), { once: true })
}

export const ZoomBar = ({ z, className }: { z: Zoom; className?: string }) => <div className={cx('fp-z', className)} role="group" aria-label="Size">
  <B k="gho" h={26} icon="minus" lab="Smaller, −" onClick={() => z.to(z.k / STEP)} /><span>{Math.round(z.k * 100)}%</span><B k="gho" h={26} icon="plus" lab="Larger, +" onClick={() => z.to(z.k * STEP)} /><B k="gho" h={26} off={z.whole} title="As large as fits, 0" onClick={z.fit}>Fit</B></div>
