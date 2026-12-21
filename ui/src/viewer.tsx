import { useEffect, useRef, useState } from 'react'
import './answerpic.css'
import { B, Dialog, Icon } from './kit/kit'
import type { Pic } from './files'
import { useInk } from './ink'
import { copyPicture, savePicture } from './picdo'
import { shownName } from './shown'
import { speak } from './ui'

/// One picture large. The arrow keys and the buttons go to the other pictures of the same chat, Esc closes it.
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
  const keys = useRef({ copy }); keys.current = { copy }
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'c' && !getSelection()?.toString()) { e.preventDefault(); e.stopPropagation(); keys.current.copy(); return }
      if (e.altKey || e.ctrlKey || e.metaKey || e.defaultPrevented) return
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
      {src && <><B k="gho" icon={did === 'copy' ? 'check' : 'copy'} title="Copy this picture, Ctrl C" onClick={copy}>{did === 'copy' ? 'Copied' : 'Copy'}</B>
        <B k="gho" icon={did === 'save' ? 'check' : 'arrow-down'} title="Save this picture somewhere else" onClick={save}>{did === 'save' ? 'Saved' : 'Save as'}</B></>}
      <B data-first k="gho" icon="x" lab="Close, Esc" onClick={close} />
    </header>
    <div className="pic-in">
      {n > 1 && <B k="gho" icon="arrow-left" lab="Previous picture, Left arrow" off={i === 0} onClick={() => go(-1)} />}
      {bad ? <span className="pic-no big"><Icon n="image" z={16} /><span>{p.name}</span><small>can’t be loaded</small></span>
        : <img key={p.src} src={p.src!} alt={p.name} className={ink} onError={() => { setLost(p.src); fail(p.src!) }} />}
      {n > 1 && <B k="gho" icon="arrow-right" lab="Next picture, Right arrow" off={i === n - 1} onClick={() => go(1)} />}
    </div>
  </Dialog>
}
