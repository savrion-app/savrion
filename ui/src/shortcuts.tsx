import { appShortcut, shortcutLabel } from './command'
import { useEffect, useState } from 'react'
import { keysOpen } from './frame'
import { B, Dialog, Icon } from './kit/kit'
import { keyTable } from './themeset'
import { pressedKeys } from './theme'
import { go } from './ui'

/// All shortcuts, with Ctrl /. It loads a moment after the start: nobody needs it in the first second.
const Keys = ({ k }: { k: string }) => <span className="keys">{shortcutLabel(k).split(' ').map((x, i) => (x === 'or' || x === 'to' ? <i key={i}>{x}</i> : <kbd key={i}>{x}</kbd>))}</span>
export function Shortcuts() {
  const [on, setOn] = useState(() => performance.now() - (keysOpen.wanted ?? -1e9) < 5000), [q, setQ] = useState('')
  useEffect(() => { keysOpen.wanted = undefined; keysOpen.f = (x) => { setQ(''); setOn((o) => x ?? !o) }; return () => { keysOpen.f = undefined } }, [])
  if (!on) return null
  const f = q.trim().toLowerCase(), fits = (t: string, k: string) => !f || t.toLowerCase().includes(f) || k.toLowerCase().startsWith(f) || shortcutLabel(k).toLowerCase().startsWith(f)
  const cols = keyTable().map((c) => c.map(([h, l]) => [h, l.filter(([t, k]) => fits(t, k))] as const).filter(([, l]) => l.length)).filter((c) => c.length)
  return (
    <Dialog label="All shortcuts" close={() => setOn(false)} className="shortcuts">
      <header><Icon n="search" /><input aria-label="Search shortcuts" placeholder="Search, or press a key combination" value={q} onChange={(e) => setQ(e.target.value)}
        onKeyDown={(e) => {
          // Pressing the keys themselves also finds them.
          if (!appShortcut(e.nativeEvent) || !(e.ctrlKey || e.altKey || /^F\d+$/.test(e.key)) || ['Control', 'Alt', 'Shift'].includes(e.key) || (e.ctrlKey && '/av'.includes(e.key.toLowerCase()))) return
          e.preventDefault(); e.stopPropagation(); setQ(shortcutLabel(pressedKeys(e.nativeEvent)))
        }} /><B k="gho" icon="pencil" lab="Change shortcuts" onClick={() => { setOn(false); go({ at: 'settings', page: 'keys' }) }} /><B k="gho" icon="x" lab="Close, Esc" onClick={() => setOn(false)} /></header>
      <div className="keys-l scroll" tabIndex={-1}>{cols.map((c, i) => <div key={i}>{c.map(([h, l]) => <section key={h}><h3>{h}</h3>{l.map(([t, k]) => <div key={t}><span>{t}</span><Keys k={k} /></div>)}</section>)}</div>)}{!cols.length && <p>Nothing has that name or key.</p>}</div>
      <footer>Single letters only work while you aren’t typing.</footer>
    </Dialog>
  )
}
