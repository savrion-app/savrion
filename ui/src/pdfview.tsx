import { useContext, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { B, Icon } from './kit/kit'
import { Ghost } from './panel'
import type { FromFrame, Place, ToFrame } from './pdf/said'
import { Foot, nameOf, No, Of, saysOf, type Seen, sizeOf, useLinks } from './see'
import { shell } from './store'
import { speak, useLayer } from './ui'
import { shortcutLabel } from './command'
import './zoom.css'

/// A PDF beside the chat. It's drawn in a frame that can't reach the app or the internet (pdf/frame.ts); this gives it the bytes and has
/// the buttons around it.
const colour = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim()
/// The frame says something within this time, or it never will.
const PATIENCE = 25_000

export default function Pdf({ path, size, stamp, add }: Seen) {
  const task = useContext(Of), see = shell()?.see, el = useRef<HTMLIFrameElement>(null), port = useRef<MessagePort | null>(null)
  // Another version of the file gets a frame of its own, at the place where you were. In the same frame, the last word of the one before
  // could be taken for the first of the new one, and then the bytes went nowhere.
  const file = `${task} ${path}`, version = `${file} ${stamp}`, at = useRef<{ file: string; place: Place } | null>(null), shows = useRef(version), hadFocus = useRef(false)
  if (shows.current !== version) { shows.current = version; hadFocus.current = !!el.current && document.activeElement === el.current }
  const [no, setNo] = useState<string | null>(see ? null : 'A PDF can’t be shown in this window.'), [pages, setPages] = useState(0), [n, setN] = useState(1), [z, setZ] = useState({ k: 1, whole: true })
  const [locked, setLocked] = useState<{ wrong: boolean; busy: boolean } | null>(null), [find, setFind] = useState(0), [found, setFound] = useState<{ at: number; of: number; busy: boolean } | null>(null), [visit, ask] = useLinks()
  const tell = (m: ToFrame) => port.current?.postMessage(m), v = useRef({ visit }); v.current = { visit }
  // The text box that somebody wrote in since this file was opened, and which file asks for a password now.
  const wrote = useRef<EventTarget | null>(null), asks = useRef('')
  useEffect(() => { wrote.current = null; const note = (e: Event) => { wrote.current = e.target }; document.addEventListener('input', note); return () => document.removeEventListener('input', note) }, [task, path])
  useEffect(() => {
    if (!see) return
    let on = true
    // A new version of a locked file keeps its password box: without it, the rest of what you type would go to your message.
    setNo(null); setPages(0); setLocked((l) => (l && asks.current === file ? { ...l, busy: true } : null))
    const f = el.current!, ch = new MessageChannel(), late = setTimeout(() => { if (on) setNo('This PDF takes too long to show here.') }, PATIENCE)
    port.current = ch.port1
    ch.port1.onmessage = ({ data: m }: MessageEvent<FromFrame>) => {
      if (!on) return
      if (m.is === 'open') { clearTimeout(late); if (asks.current === file && document.activeElement?.closest('.see-p')) hadFocus.current = true; asks.current = ''; setLocked(null); setPages(m.pages); speak(`${m.pages} ${m.pages === 1 ? 'page' : 'pages'}`) }
      else if (m.is === 'page') setN(m.n)
      else if (m.is === 'place') at.current = { file, place: m.at }
      else if (m.is === 'size') setZ({ k: m.k, whole: m.whole })
      else if (m.is === 'locked') { clearTimeout(late); asks.current = file; setLocked({ wrong: m.wrong, busy: false }) }
      else if (m.is === 'bad') { clearTimeout(late); setNo(m.why === 'damaged' ? 'This PDF is damaged, so it can’t be shown here.' : 'This PDF can’t be shown here.') }
      else if (m.is === 'link') v.current.visit(m.to)
      else if (m.is === 'found') setFound({ at: m.at, of: m.of, busy: m.busy })
      // Keys of the app, pressed while you read. The frame is ours and nothing in a PDF can press one.
      else if (m.is === 'key') { if ((m.ctrl || m.meta) && !m.alt && !m.shift && m.key.toLowerCase() === 'f') setFind((x) => x + 1); else f.dispatchEvent(new KeyboardEvent('keydown', { key: m.key, code: m.code, ctrlKey: m.ctrl, altKey: m.alt, shiftKey: m.shift, metaKey: m.meta, bubbles: true, cancelable: true })) }
    }
    const ready = new Promise<void>((yes) => { f.onload = () => yes() })
    f.src = see.frame
    void Promise.all([see.bytes(task, path), ready]).then(([data]) => {
      if (!on) return
      f.contentWindow!.postMessage(0, '*', [ch.port2])
      ch.port1.postMessage({ do: 'open', data, ground: colour('--r'), mark: colour('--ion'), place: at.current?.file === file ? at.current.place : null } satisfies ToFrame, [data])
    }).catch((e) => { clearTimeout(late); if (on) setNo(saysOf(e, 'This PDF can’t be shown here.')) })
    return () => { on = false; clearTimeout(late); ch.port1.close(); port.current = null; f.onload = null }
  }, [task, path, stamp])
  // The theme can change while it's open.
  useEffect(() => { const o = new MutationObserver(() => tell({ do: 'ground', ground: colour('--r'), mark: colour('--ion') })); o.observe(document.documentElement, { attributes: true }); return () => o.disconnect() }, [])
  const open = pages > 0 && !no
  // Only now the frame can be seen, and a hidden one takes no keyboard.
  useLayoutEffect(() => { if (open && hadFocus.current) { hadFocus.current = false; el.current!.focus(); tell({ do: 'focus' }) } }, [open])
  return <><div className="see-in" onKeyDown={(e) => { if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'f' && open) { e.preventDefault(); e.stopPropagation(); setFind((x) => x + 1) } }}>
    {see && <iframe key={version} ref={el} className="see-f fp-s" sandbox="allow-scripts" title={nameOf(path)} style={{ visibility: open ? undefined : 'hidden' }} />}
    {!open && <div className="see-over">{no ? <No path={path}>{no}</No> : locked ? <Password {...locked} free={() => document.activeElement !== wrote.current} give={(text) => { setLocked({ ...locked, busy: true }); tell({ do: 'password', text }) }} /> : <div className="fp-g"><Ghost n={8} /></div>}</div>}
    {open && find > 0 && <Find key={find} found={found} tell={tell} close={() => { setFind(0); setFound(null); tell({ do: 'find', q: '' }); tell({ do: 'focus' }); el.current?.focus() }} />}
    {open && <div className="fp-z" role="group" aria-label="Pages and size">
      {pages > 1 && <><B k="gho" h={26} icon="chevrons-up" lab="Previous page" off={n <= 1} onClick={() => tell({ do: 'page', n: n - 1 })} /><span className="see-n"><Page n={n} of={pages} go={(x) => tell({ do: 'page', n: x })} /></span><B k="gho" h={26} icon="chevrons-down" lab="Next page" off={n >= pages} onClick={() => tell({ do: 'page', n: n + 1 })} /></>}
      <B k="gho" h={26} icon="minus" lab="Smaller, −" onClick={() => tell({ do: 'size', by: 1 / 1.2 })} /><span>{Math.round(z.k * 100)}%</span><B k="gho" h={26} icon="plus" lab="Larger, +" onClick={() => tell({ do: 'size', by: 1.2 })} /><B k="gho" h={26} off={z.whole} title="As wide as its place, 0" onClick={() => tell({ do: 'size', by: 'fit' })}>Fit</B>
      <B k="gho" h={26} icon="search" lab={`Find in this PDF, ${shortcutLabel('Ctrl F')}`} onClick={() => setFind((x) => x + 1)} /></div>}
  </div>
  <Foot path={path} add={add} facts={[pages > 0 && `${pages.toLocaleString('en')} ${pages === 1 ? 'page' : 'pages'}`, sizeOf(size)]} />{ask}</>
}

/// The number of the page is a box to type another one in.
function Page({ n, of, go }: { n: number; of: number; go: (n: number) => void }) {
  const [t, setT] = useState<string | null>(null), done = () => { const x = parseInt(t ?? ''); setT(null); if (x >= 1) go(Math.min(of, x)) }
  return <><input aria-label={`Page, of ${of}`} inputMode="numeric" value={t ?? String(n)} onFocus={(e) => e.target.select()} onChange={(e) => setT(e.target.value.replace(/\D/g, ''))} onBlur={() => { if (t !== null) done() }} onKeyDown={(e) => { e.stopPropagation(); if (e.key === 'Enter') { done(); e.currentTarget.select() } }} /> of {of.toLocaleString('en')}</>
}

function Find({ found, tell, close }: { found: { at: number; of: number; busy: boolean } | null; tell: (m: ToFrame) => void; close: () => void }) {
  const input = useRef<HTMLInputElement>(null), [q, setQ] = useState('')
  useLayer(close, true, true); useEffect(() => input.current!.focus(), [])
  return <div className="see-q" role="search"><Icon n="search" z={14} /><input ref={input} value={q} placeholder="Find in this PDF" aria-label="Find in this PDF" spellCheck={false} autoComplete="off" onChange={(e) => { setQ(e.target.value); tell({ do: 'find', q: e.target.value }) }}
    onKeyDown={(e) => { if (e.key === 'Enter' && q) { e.preventDefault(); tell({ do: 'find', q, again: e.shiftKey ? -1 : 1 }) } }} />
    <small role="status">{q && found ? (found.of ? `${found.at} of ${found.of.toLocaleString('en')}` : found.busy ? '' : 'Not found') : ''}</small>
    <B k="gho" h={26} icon="chevrons-up" lab="Previous, Shift Enter" off={!found?.of} onClick={() => tell({ do: 'find', q, again: -1 })} /><B k="gho" h={26} icon="chevrons-down" lab="Next, Enter" off={!found?.of} onClick={() => tell({ do: 'find', q, again: 1 })} /><B k="gho" h={26} icon="x" lab="Close, Esc" onClick={close} /></div>
}

/// Goes to the frame once and is kept nowhere. In a chat, what you type without a text box goes to your message, and there a password
/// would stand readable. So this box has the keyboard before it's drawn and stays while the password is checked. `free`: nobody is
/// writing somewhere else at this moment, whose keyboard it would take.
function Password({ wrong, busy, free, give }: { wrong: boolean; busy: boolean; free: () => boolean; give: (text: string) => void }) {
  const input = useRef<HTMLInputElement>(null)
  useLayoutEffect(() => { if (free()) input.current!.focus() }, [])
  const send = () => { const i = input.current!, text = i.value; i.focus(); if (busy || !text) return; i.value = ''; give(text) }
  return <form className="ft-none big" onSubmit={(e) => { e.preventDefault(); send() }}><Icon n="lock" z={20} /><span role="status">{wrong ? 'That isn’t the password. Try again.' : 'This PDF has a password.'}</span>
    <span className="see-p"><input ref={input} type="password" aria-label="Password" placeholder="Password" autoComplete="off" /><B k="pri" h={30} onMouseDown={(e) => e.preventDefault()} onClick={send}>Open</B></span></form>
}
