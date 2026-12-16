import { useEffect, useState } from 'react'
import { B, Dialog, Icon } from './kit/kit'
import type { Pic } from './files'
import { shownName } from './shown'

/// One picture large. The arrow keys and the buttons go to the other pictures of the same chat, Esc closes it.
export default function Viewer({ list, at, close, fail }: { list: Pic[]; at: number; close: () => void; fail: (src: string) => void }) {
  const [i, setI] = useState(at), [lost, setLost] = useState<string | null>(null), n = list.length, p = list[Math.min(i, n - 1)]
  const go = (d: number) => setI((x) => Math.max(0, Math.min(n - 1, x + d)))
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.altKey || e.ctrlKey || e.metaKey || e.defaultPrevented) return
      const d = e.key === 'ArrowLeft' ? -1 : e.key === 'ArrowRight' ? 1 : e.key === 'Home' ? -n : e.key === 'End' ? n : 0
      if (d) { e.preventDefault(); e.stopPropagation(); go(d) }
    }
    addEventListener('keydown', key, true)
    return () => removeEventListener('keydown', key, true)
  }, [n])
  if (!p) return null
  const bad = !p.src || lost === p.src
  return <Dialog label={p.name} close={close} className="pic">
    <header>
      <span title={shownName(p.path)}>{p.name}</span>
      {n > 1 && <small className="pic-n" aria-live="polite">{i + 1} of {n}</small>}
      <B k="gho" icon="x" lab="Close, Esc" onClick={close} />
    </header>
    <div className="pic-in">
      {n > 1 && <B k="gho" icon="arrow-left" lab="Previous picture, Left arrow" off={i === 0} onClick={() => go(-1)} />}
      {bad ? <span className="pic-no big"><Icon n="image" z={16} /><span>{p.name}</span><small>can’t be loaded</small></span>
        : <img key={p.src} src={p.src!} alt={p.name} onError={() => { setLost(p.src); fail(p.src!) }} />}
      {n > 1 && <B k="gho" icon="arrow-right" lab="Next picture, Right arrow" off={i === n - 1} onClick={() => go(1)} />}
    </div>
  </Dialog>
}
