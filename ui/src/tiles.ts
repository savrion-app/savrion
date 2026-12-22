import type { Look, Msg } from './tiles-draw'
import { calm } from './ui'

/// Small tiles that waves of light run through while a picture or a sound is made. When the picture is there, each tile turns over,
/// shows its piece of it, and they close into the picture. It says nothing about how far it is, because nobody knows that.
/// Here is what the page has to do for it: the size, the colour, and whether anybody can see it. A worker draws (tiles-draw.ts).
/// Nothing is drawn while it's off screen, the window is hidden or motion is off, and there is no worker when nothing is made.

export type Board = { over: (on: boolean) => void; end: (img: HTMLImageElement, done: () => void) => void; stop: () => void }

const live = new Map<number, { look: () => void; came: () => void }>(), root = document.documentElement, slow = matchMedia('(prefers-reduced-motion: reduce)')
let count = 0, send: ((m: Msg, move?: Transferable[]) => void) | null = null, close = () => {}
const beside = typeof Worker === 'function' && 'transferControlToOffscreen' in HTMLCanvasElement.prototype
const came = (id: number) => live.get(id)?.came()
function open() {
  if (send) return
  if (beside) {
    const w = new Worker(new URL('./tiles-worker.ts', import.meta.url), { type: 'module' })
    w.onmessage = (e: MessageEvent<number>) => came(e.data)
    send = (m, move = []) => w.postMessage(m, move); close = () => w.terminate()
  } else {
    // A system without that: the same drawing, in the page.
    let on = true
    const ready = import('./tiles-draw').then((m) => m.engine(came))
    send = (m) => void ready.then((take) => { if (on || 'gone' in m) take(m) }); close = () => { on = false }
  }
}
const all = () => { for (const x of live.values()) x.look() }
const themes = new MutationObserver(all)
const join = (id: number, x: { look: () => void; came: () => void }) => {
  if (!live.size) { open(); themes.observe(root, { attributes: true }); slow.addEventListener('change', all); document.addEventListener('visibilitychange', all) }
  live.set(id, x)
}
const leave = (id: number) => {
  send?.({ id, gone: true }); live.delete(id)
  if (live.size) return
  themes.disconnect(); slow.removeEventListener('change', all); document.removeEventListener('visibilitychange', all)
  close(); send = null
}

/// `of`: two at the same time don't move as one. `row`: one line of small ones, for a sound. `first`: a picture lies under it.
export function board(box: HTMLElement, of: string, row: boolean, first: boolean): Board {
  // A canvas can only be given away once, so every board has a new one.
  const id = ++count, c = box.appendChild(document.createElement('canvas'))
  let see = false, over = first, was = '', done: (() => void) | null = null, late = 0
  const finish = () => { clearTimeout(late); const f = done; done = null; f?.() }
  const look = () => {
    const k = Math.min(2, devicePixelRatio || 1), w = Math.round(c.clientWidth * k), h = Math.round(c.clientHeight * k), now: Look = {
      w, h, k: row ? Math.max(8, Math.round(c.clientWidth / 12)) : Math.max(5, Math.round(c.clientWidth / 35)), see: see && !document.hidden, calm: calm(), over, ink: getComputedStyle(c).color,
    }, key = JSON.stringify(now)
    if (!w || !h || key === was) return
    was = key; send?.({ id, look: now })
    if (done && (!now.see || now.calm)) finish()
  }
  join(id, { look, came: finish })
  const canvas = beside ? c.transferControlToOffscreen() : c
  send!({ id, add: canvas, of, row }, beside ? [canvas as OffscreenCanvas] : [])
  const io = new IntersectionObserver(([e]) => { see = e.isIntersecting; look() }), ro = new ResizeObserver(look)
  io.observe(c); ro.observe(c); look()
  return {
    over: (on) => { over = on; look() },
    /// The picture is there. Where nobody can see it turn, it's just there.
    end: (img, f) => {
      done = f
      if (calm() || document.hidden || !see) return finish()
      late = window.setTimeout(finish, 5000)
      // As large as it's shown, and as it's cut there (object-fit: cover).
      const q = Math.min(2, devicePixelRatio || 1), W = Math.round(c.clientWidth * q), H = Math.round(c.clientHeight * q), { naturalWidth: w, naturalHeight: h } = img, k = Math.max(W / w, H / h), sw = W / k, sh = H / k
      void createImageBitmap(img, (w - sw) / 2, (h - sh) / 2, sw, sh, { resizeWidth: W, resizeHeight: H, resizeQuality: 'high' }).then((bits) => { if (done && send) send({ id, bits }, [bits]); else bits.close() }, finish)
    },
    stop: () => { io.disconnect(); ro.disconnect(); clearTimeout(late); done = null; leave(id); c.remove() },
  }
}
