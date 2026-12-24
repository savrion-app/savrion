import { useContext, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { B, Icon } from './kit/kit'
import { Ghost } from './panel'
import { Foot, nameOf, No, Of, openOwn, saysOf, type Seen, sizeOf, useLinks } from './see'
import { shell } from './store'
import { hold, late } from './nav'
import { linkIn } from './tree'
import { bigPanel, showFile, tabs } from './ui'

/// A web page from a file, as it looks. It stands in a frame that can't reach the app, without scripts and without the internet. When the
/// page wants one of those, a line above it says so and you can allow it for as long as you look at it. The rules themselves are
/// in see.rs: what is said here only decides what is asked for.
type FromPage = { savrion?: 'page'; held?: 'script' | 'net'; link?: string; esc?: boolean; here?: boolean | number; ready?: boolean; failed?: boolean }

/// More messages than this in a second, or more milliseconds of it to read them, and the page is only there to hold the app up.
const MOST = 200, BUSY = 300
/// The page tells about its scripts and about the internet apart. The line above it waits so long for more news, so that both buttons
/// come at once and stand still.
const CALM = 400

export default function Page({ path, size, stamp, add }: Seen) {
  const task = useContext(Of), see = shell()?.see, el = useRef<HTMLIFrameElement>(null), [visit, ask] = useLinks()
  const [allow, setAllow] = useState({ scripts: false, net: false }), [held, setHeld] = useState({ script: false, net: false }), [src, setSrc] = useState<string | null>(null), [no, setNo] = useState<string | null>(see ? null : 'A web page can’t be shown in this window.'), [there, setThere] = useState(false)
  // `back`: the keyboard was in the line when it went to wait for more news, so it comes back there.
  const [calm, setCalm] = useState(held), line = useRef<HTMLDivElement>(null), back = useRef(false)
  useEffect(() => { const t = setTimeout(() => setCalm(held), CALM); return () => clearTimeout(t) }, [held])
  const heard = useRef(0), loads = useRef(0), later = useRef(0), asked = useRef({ last: 0, open: new Set<number>() }), sent = useRef({ from: 0, n: 0, ms: 0 })
  // Each question has a number. Only an answer to one that is still open counts: whatever else a page sends says nothing about how it is.
  const question = () => { const q = asked.current; q.open.add(++q.last); el.current?.contentWindow?.postMessage({ there: q.last }, '*') }
  useEffect(() => {
    if (!see) return
    let on = true
    setHeld({ script: false, net: false }); setNo(null); setThere(false); back.current = false
    see.page(task, path, allow.scripts, allow.net).then((a) => { if (on) { clearTimeout(later.current); loads.current = 0; sent.current = { from: 0, n: 0, ms: 0 }; setSrc(a) } }, (e) => { if (on) setNo(saysOf(e, 'This page can’t be shown here.')) })
    return () => { on = false; clearTimeout(later.current) }
  }, [task, path, stamp, allow.scripts, allow.net])
  useEffect(() => {
    const f = (e: MessageEvent<FromPage>) => {
      if (!el.current || e.source !== el.current.contentWindow) return
      // Counted before anything in it is read. The frame goes at once: what still waits behind this one would come first otherwise.
      const now = performance.now(), s = sent.current
      if (now - s.from > 1000) sent.current = { from: now, n: 1, ms: 0 }
      else if (++s.n > MOST || s.ms > BUSY) { clearTimeout(later.current); return flushSync(() => { setSrc(null); setNo('This page sent too much at once, so it was closed.') }) }
      const m = e.data
      sent.current.ms += performance.now() - now
      if (m?.savrion !== 'page') return
      if (m.here === true) setThere(true)
      else if (typeof m.here === 'number') { if (!asked.current.open.delete(m.here)) return; heard.current = now; clearTimeout(later.current); if (m.ready) setThere(true) }
      else if (m.failed) { clearTimeout(later.current); setSrc(null); setNo('This page can’t be shown here.') }
      else if (m.held === 'script' || m.held === 'net') { const k = m.held; if (line.current?.contains(document.activeElement)) back.current = true; setHeld((h) => (h[k] ? h : { ...h, [k]: true })) }
      else if (m.esc) { if (tabs.big) bigPanel(false); el.current.blur() }
      else if (typeof m.link === 'string') {
        // Another file of the project opens here too. Its address begins like that of this page.
        const root = src!.split('/page/')[0] + '/page/', mine = m.link.startsWith(root)
        if (mine) { const to = linkIn('', m.link.slice(root.length).split('/').slice(1).join('/')); if (to && to !== path) showFile(task, to) } else visit(m.link, allow.scripts)
      }
    }
    addEventListener('message', f)
    return () => removeEventListener('message', f)
  }, [src, allow.scripts, path])
  // Scripts of the page can hang. Then the frame goes, and with it what hung.
  useEffect(() => {
    if (!allow.scripts || !src || no) return
    heard.current = performance.now()
    const i = setInterval(() => { if (document.hidden) { heard.current = performance.now(); return } question(); if (performance.now() - heard.current > 12_000) { clearTimeout(later.current); setSrc(null); setNo('This page stopped answering, so it was closed.') } }, 3000)
    return () => clearInterval(i)
  }, [allow.scripts, src, no])
  // Every page of ours answers when it's asked. What the frame went to without that is a place it may not go to. With scripts the page
  // can be busy, so then the check above decides.
  const loaded = () => {
    const n = ++loads.current, gone = () => { setSrc(null); setNo('This page wanted to go to another address, so it was closed.') }
    if (n > 1) setThere(false)
    clearTimeout(later.current); if (!allow.scripts || n > 1) later.current = window.setTimeout(gone, 3000)
    // What was asked before was asked to the page that stood here then.
    asked.current.open.clear(); question()
  }
  useEffect(() => () => clearTimeout(later.current), [])
  // Rules can stop what a script asks for, but no browser stops it from connecting to a site at all.
  const once = see?.alone ? ' Once scripts run, the page can let a website know that you opened it.' : ''
  const script = held.script && !allow.scripts, net = held.net && !allow.net, says = script && net ? `Scripts and the internet are off for this page.${once}` : script ? `Scripts are off for this page.${once}` : 'This page wants something from the internet. That’s off.'
  const shows = (script || net) && calm === held && !no
  useLayoutEffect(() => {
    if (!shows) return
    hold()
    if (back.current && document.activeElement === document.body) line.current?.querySelector('button')?.focus()
    back.current = false
  }, [shows])
  // The line goes in the same draw. What the page still asks for comes back in it.
  const yes = (to: Partial<typeof allow>) => late(() => { setHeld({ script: false, net: false }); setAllow((a) => ({ ...a, ...to })) })
  return <>{shows && <div className="see-l" role="status" ref={line}><Icon n="shield-check" z={14} /><span>{says}</span>
    <div>{script && (see?.alone ? <B k="gho" h={26} title="Only for this page, until you close it. They can’t reach your files or Savrion." onClick={yes({ scripts: true })}>Run scripts</B> : <B k="gho" h={26} icon="external-link" title="On this system scripts only run in your browser" onClick={() => openOwn(task, path)}>Open in your browser</B>)}
    {net && <B k="gho" h={26} icon="globe" title="Only for this page, until you close it. Sites can see that you opened it." onClick={yes({ net: true })}>Allow internet</B>}</div></div>}
    <div className="see-in">{src && !no && <iframe key={src} ref={el} className="see-f fp-s" src={src} sandbox="allow-scripts" referrerPolicy="no-referrer" onLoad={loaded} title={nameOf(path)} style={{ background: '#fff' }} />}
      {(no || !there) && <div className="see-over">{no ? <No path={path} more={allow.scripts && <B onClick={() => { setNo(null); setSrc(null); setAllow({ scripts: false, net: false }) }}>Show without scripts</B>}>{no}</No> : <div className="fp-g"><Ghost n={8} /></div>}</div>}</div>
    <Foot path={path} add={add} facts={['Web page', sizeOf(size)]} />{ask}</>
}
