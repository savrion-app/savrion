import { useState, useSyncExternalStore } from 'react'
import { createRoot } from 'react-dom/client'
let n = 0; const subs = new Set()
function App() {
  const [text, setText] = useState(''), [m, bump] = useState(0), s = useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f) }, () => n)
  window.bump = () => bump((x) => x + 1); window.store = () => { n++; for (const f of subs) f() }; window.setText = setText; window.heard = text
  return <><input value={text} onChange={(e) => setText(e.target.value)} /><p>{m} {s}</p></>
}
createRoot(document.getElementById('root')).render(<App />)
