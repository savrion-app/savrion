import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import './answerpic.css'
import { B, cx, Dialog, Icon } from './kit/kit'
import type { Pic } from './files-show'
import { useInk } from './ink'
import { copyPicture, savePicture } from './picdo'
import { shownName } from './shown'
import { speak } from './ui'
import { grab, STEP, useZoom, ZoomBar } from './zoom'
import { shortcutLabel } from './command'

/// One picture large. The arrow keys and the buttons go to the other pictures of the same chat, Esc closes it. While it's larger
/// than its place the arrows move over it, and the buttons still go to the others.
export default function Viewer({ list, at, close, fail }: { list: Pic[]; at: number; close: () => void; fail: (src: string) => void }) {
  const [i, setI] = useState(at), [lost, setLost] = useState<string | null>(null), n = list.length, p = list[Math.min(i, n - 1)]
  const go = (d: number) => setI((x) => Math.max(0, Math.min(n - 1, x + d)))
  const bad = !p?.src || lost === p.src, src = bad ? null : p.src!, ink = useInk(src, p?.path ?? '')
  // The tick stands on the button you pressed, and only for the picture it was about.
  const [did, setDid] = useState<string | null>(null), now = useRef(src); now.current = src
  useEffect(() => { if (!did) return; const t = setTimeout(() => setDid(null), 1500); return () => clearTimeout(t) }, [did])
  useEffect(() => setDid(null), [src])
  const copy = () => { if (src) void copyPicture(src).then((ok) => { if (ok && now.current === src) { setDid('copy'); speak('Copied') } }) }
  const save = () => { if (src) void savePicture(src).then((ok) => { if (ok && now.current === src) setDid('save') }) }
  const keys = useRef({ copy, seen: null as { zoom: (e: KeyboardEvent) => boolean; pan: (e: KeyboardEvent) => boolean } | null }); keys.current.copy = copy
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'c' && !getSelection()?.toString()) { e.preventDefault(); e.stopPropagation(); keys.current.copy(); return }
      if (e.altKey || e.ctrlKey || e.metaKey || e.defaultPrevented) return
      if (keys.current.seen?.zoom(e) || keys.current.seen?.pan(e)) { e.preventDefault(); e.stopPropagation(); return }
      const d = e.key === 'ArrowLeft' ? -1 : e.key === 'ArrowRight' ? 1 : e.key === 'Home' ? -n : e.key === 'End' ? n : 0
      if (d) { e.preventDefault(); e.stopPropagation(); go(d) }
    }
    addEventListener('keydown', key, true)
    return () => removeEventListener('keydown', key, true)
  }, [n])
  if (!p) return null
  return <Dialog label={p.name} close={close} className="pic">
    <header>
      <span title={shownName(p.path)}>{p.name}</span>
      {n > 1 && <small className="pic-n" aria-live="polite">{i + 1} of {n}</small>}
      {src && <><B k="gho" icon={did === 'copy' ? 'check' : 'copy'} title={`Copy this picture, ${shortcutLabel('Ctrl C')}`} onClick={copy}>{did === 'copy' ? 'Copied' : 'Copy'}</B>
        <B k="gho" icon={did === 'save' ? 'check' : 'arrow-down'} title="Save this picture somewhere else" onClick={save}>{did === 'save' ? 'Saved' : 'Save as'}</B></>}
      <B data-first k="gho" icon="x" lab="Close, Esc" onClick={close} />
    </header>
    <div className="pic-in">
      {n > 1 && <B k="gho" icon="arrow-left" lab="Previous picture, Left arrow" off={i === 0} onClick={() => go(-1)} />}
      {bad ? <span className="pic-no big"><Icon n="image" z={16} /><span>{p.name}</span><small>can’t be loaded</small></span>
        : <Stage key={p.src} src={p.src!} name={p.name} ink={ink} keys={keys.current} lost={() => { setLost(p.src); fail(p.src!) }} />}
      {n > 1 && <B k="gho" icon="arrow-right" lab="Next picture, Right arrow" off={i === n - 1} onClick={() => go(1)} />}
    </div>
  </Dialog>
}

type Keys = { seen: { zoom: (e: KeyboardEvent) => boolean; pan: (e: KeyboardEvent) => boolean } | null }
/// The picture itself. Every picture begins as large as fits.
function Stage({ src, name, ink, keys, lost }: { src: string; name: string; ink?: string; keys: Keys; lost: () => void }) {
  const box = useRef<HTMLDivElement>(null), [wh, setWh] = useState<[number, number] | null>(null), [fit, setFit] = useState(1), [big, setBig] = useState(false)
  const z = useZoom(box, fit), set = !z.whole && wh !== null
  // How large it is when it fits is up to the browser, so that's measured, and again when the window changes.
  useLayoutEffect(() => {
    const b = box.current!, i = b.querySelector('img')!
    const look = () => { if (wh && z.whole && i.offsetWidth) setFit(i.offsetWidth / wh[0]); setBig(b.scrollWidth > b.clientWidth + 1 || b.scrollHeight > b.clientHeight + 1) }
    const ro = new ResizeObserver(look); ro.observe(i); ro.observe(b); look()
    return () => ro.disconnect()
  }, [wh, z.whole, z.k])
  useLayoutEffect(() => {
    keys.seen = { zoom: z.key, pan: (e) => {
      const b = box.current!, x = e.key === 'ArrowLeft' ? -1 : e.key === 'ArrowRight' ? 1 : 0, y = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0
      if (!big || !(x || y)) return false
      b.scrollBy(x * 80, y * 80); return true
    } }
    return () => { keys.seen = null }
  })
  return <><div ref={box} className={cx('pic-s scroll', set && 'set', big && 'big')} onPointerDown={big ? grab : undefined} onDoubleClick={(e) => (z.whole ? z.to(z.k < 1 ? 1 : z.k * STEP * STEP, [e.clientX, e.clientY]) : z.fit())}>
    <img src={src} alt={name} className={ink} draggable={false} style={set ? { width: wh[0] * z.k, height: wh[1] * z.k } : undefined} onLoad={(e) => { const i = e.currentTarget; if (i.naturalWidth) setWh([i.naturalWidth, i.naturalHeight]) }} onError={lost} /></div>
    {wh && <ZoomBar z={z} />}</>
}
