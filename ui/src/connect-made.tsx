import { type CSSProperties, type ReactNode, useEffect, useReducer, useRef, useState } from 'react'
import { tell } from './ask'
import { putText } from './composer'
import { facts, priceOf, ServiceLogo } from './connect-facts'
import { fail, openInChat, pic, shows, useGone } from './files-show'
import { B, Icon } from './kit/kit'
import { base } from './kit/more'
import { Timer } from './row-tools'
import { shown, shownName } from './shown'
import { ask, type Chat, shell } from './store'
import { board, type Board } from './tiles'
import type { MadeOf } from './types'
import { say, view } from './ui'
import './connect-made.css'

/// A picture or speech that an agent had made with a connection of yours. It stands in the chat by itself, also when the steps are
/// folded, and has its place there from the moment the request begins.

type Props = { m: MadeOf; at: string; chat: Chat }

async function save(task: string, file: string) {
  const to = await shell()?.saveAs(base(file))
  if (to && (await tell({ cmd: 'task.save', args: { task, path: file, to, over: true } }))) say(`Saved as ${shownName(base(to))}`)
}
/// The clipboard only takes PNG, so any other kind is drawn again.
async function copy(src: string) {
  const png = async () => {
    // Asked for once more: only then the window lets the page have what is in it.
    const img = new Image()
    img.crossOrigin = 'anonymous'; img.src = src
    await img.decode()
    const c = document.createElement('canvas')
    c.width = img.naturalWidth; c.height = img.naturalHeight
    c.getContext('2d')!.drawImage(img, 0, 0)
    return new Promise<Blob>((ok, no) => c.toBlob((b) => (b ? ok(b) : no(new Error('no picture'))), 'image/png'))
  }
  await navigator.clipboard.write([new ClipboardItem({ 'image/png': png() })]).then(() => say('Picture copied'), () => say('The picture couldn’t be copied'))
}
const By = ({ m, extra }: { m: MadeOf; extra?: string }) => {
  const price = priceOf(m.cost)
  return <span className="mk-by" title={price ? undefined : `${facts[m.service].name} didn’t say what it cost`}><ServiceLogo of={m.service} z={12} />{[extra, facts[m.service].name, price].filter(Boolean).join(' · ')}</span>
}

/// What moves while it's made (tiles.ts). `img`: the picture is there, and comes out of the tiles.
function Tiles({ of, row, over, img, done }: { of: string; row?: boolean; over?: boolean; img?: HTMLImageElement | null; done?: () => void }) {
  const c = useRef<HTMLSpanElement>(null), b = useRef<Board>(null), now = useRef(done)
  now.current = done
  useEffect(() => { const x = b.current = board(c.current!, of, !!row, !!over); return () => x.stop() }, [of, row])
  useEffect(() => b.current?.over(!!over), [over])
  useEffect(() => { if (img) b.current?.end(img, () => now.current?.()) }, [img])
  return <span ref={c} className={over ? 'mk-tiles over' : 'mk-tiles'} aria-hidden />
}

/// Whether it is still on its way, and how it looks so far. The engine knows: after Savrion closed halfway, nothing in the chat
/// says so. It isn't asked while nobody can see it.
function useMaking(m: MadeOf, at: string) {
  const going = !m.file && !m.trouble, box = useRef<HTMLElement>(null), seen = useRef(true), [cut, setCut] = useState(false), [draft, setDraft] = useState<string | null>(null)
  useEffect(() => {
    const el = box.current
    if (!going || !el) return
    const io = new IntersectionObserver(([e]) => { seen.current = e.isIntersecting })
    io.observe(el)
    return () => io.disconnect()
  }, [going, cut])
  useEffect(() => {
    // The last draft stays until the picture has come out of it.
    if (!going) return
    setCut(false); setDraft(null)
    let t = 0, gone = 0, on = true
    const look = async () => {
      if (seen.current && !document.hidden) await ask({ cmd: 'connect.making', args: { id: m.id } }).then((r) => {
        if (!on || r.is !== 'making') return
        // Its end can be on the way to this window, so it's asked twice.
        gone = r.going ? 0 : gone + 1; setCut(gone > 1); if (r.draft) setDraft(r.draft)
      }, () => {})
      if (on) t = window.setTimeout(look, gone ? 500 : 1500)
    }
    void look()
    return () => { on = false; clearTimeout(t) }
  }, [going, m.id, at])
  return { going: going && !cut, box, draft, why: m.trouble ?? (cut ? 'Savrion closed before this was done.' : null) }
}

const Stop = ({ m }: { m: MadeOf }) => <B k="gho" h={26} onClick={() => void tell({ cmd: 'connect.stop', args: { id: m.id } })}>Stop</B>
/// It didn't come. The press asks the service itself, so the agent doesn't have to do it over.
function No({ m, chat, why }: { m: MadeOf; chat: Chat; why: string }) {
  const [wait, setWait] = useState(false)
  return <p className="mk-no" title={shown(m.about)}><Icon n={m.kind === 'speech' ? 'play' : 'image'} z={14} /><span role="status">{why}</span>
    <B k="gho" h={26} off={wait} onClick={() => { setWait(true); void tell({ cmd: 'connect.again', args: { task: chat.task, id: m.id } }).then(() => setWait(false)) }}>Try again</B></p>
}
const Going = ({ m, at, children }: { m: MadeOf; at: string; children: ReactNode }) => <><span className="mk-by"><ServiceLogo of={m.service} z={12} /><span><span role="status">{children}</span><span className="nums" aria-hidden>{'\u00a0· '}<Timer from={at} /></span></span></span><span className="mk-acts"><Stop m={m} /></span></>

function Picture({ m, at, chat }: Props) {
  useGone()
  const { going, box, draft, why } = useMaking(m, at), about = shown(m.about), p = m.file ? pic(m.file) : null
  // It comes into view only when it was seen being made. In an older chat it's just there.
  const [came, setCame] = useState(!going), [img, setImg] = useState<HTMLImageElement | null>(null), old = m.from ? pic(m.from) : null
  useEffect(() => { if (going) { setCame(false); setImg(null) } }, [going])
  if (why) return <No m={m} chat={chat} why={why} />
  if (p && !shows(p)) return <p className="mk-no" role="note"><Icon n="image" z={14} />This picture isn’t here anymore: {p.name}</p>
  const open = () => openInChat(chat.rows.list, chat.task, p!), [w, h] = m.size ?? [1, 1], under = came ? null : draft ? pic(draft).src : old && shows(old) ? old.src : null
  return <figure className="mk-pic" ref={box}>
    <div className="mk-place" data-came={came || undefined} style={{ '--w': w, '--h': h } as CSSProperties}>
      {under && <img key={under} className="mk-under" src={under} alt="" draggable={false} />}
      {p && <button type="button" className="mk-img" aria-label={`Open the picture: ${about}`} title={about} onClick={open}><img src={p.src!} alt={about} draggable={false} onLoad={(e) => { if (!came) setImg(e.currentTarget) }} onError={() => fail(p.src!)} /></button>}
      {!came && <Tiles of={m.id} over={!!under} img={img} done={() => setCame(true)} />}
    </div>
    <figcaption>{p ? <><By m={m} />
      <span className="mk-acts">
        <B k="gho" h={26} onClick={open}>Open</B>
        <B k="gho" h={26} onClick={() => void save(chat.task, m.file!)}>Save</B>
        <B k="gho" h={26} onClick={() => void copy(p.src!)}>Copy</B>
        {!chat.helper && <B k="gho" h={26} onClick={() => putText.f?.('Change this picture: ', [m.file!])}>Change this</B>}
      </span>{img && <span className="hidden" role="status">The picture is ready</span>}</> : <Going m={m} at={at}>{m.from ? 'Changing the picture' : 'Making your picture'}</Going>}</figcaption>
  </figure>
}

const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`
/// Kept outside the row: the rows of a chat come and go as you scroll, and the voice goes on.
const sounds = new Map<string, HTMLAudioElement>()
const soundOf = (src: string) => {
  let a = sounds.get(src)
  if (!a) { a = new Audio(); a.preload = 'metadata'; a.src = src; sounds.set(src, a) }
  return a
}
const EVENTS = ['play', 'pause', 'ended', 'timeupdate', 'durationchange', 'error'] as const
function Speech({ m, at: since, chat }: Props) {
  const { going, box, why } = useMaking(m, since), src = m.file ? shell()?.picture(m.file) ?? null : null, a = src ? soundOf(src) : null, [, again] = useReducer((n: number) => n + 1, 0), about = shown(m.about), made = useRef(going)
  if (going) made.current = true
  useEffect(() => {
    if (!a) return
    for (const e of EVENTS) a.addEventListener(e, again)
    again()
    return () => {
      for (const e of EVENTS) a.removeEventListener(e, again)
      // Another chat or page: then nobody can see where the voice comes from.
      setTimeout(() => { const v = view(); if (v.at !== 'chat' || v.task !== chat.task) a.pause() })
    }
  }, [a, chat.task])
  if (why) return <No m={m} chat={chat} why={why} />
  if (going) return <div className="mk-say" role="group" aria-label={`Speech: ${about.slice(0, 80)}`} ref={(el) => { box.current = el }}>
    <span className="mk-play off" aria-hidden />
    <div className="mk-in"><p dir="auto" title={about}>{about}</p><span className="mk-line"><Tiles of={m.id} row /></span><div className="mk-f"><Going m={m} at={since}>Making the sound</Going></div></div>
  </div>
  if (!a || a.error) return <p className="mk-no" role="note"><Icon n="play" z={14} />This sound can’t be played: {shownName(base(m.file ?? ''))}</p>
  const on = !a.paused && !a.ended, at = a.ended ? 0 : a.currentTime, long = Number.isFinite(a.duration) ? a.duration : 0
  const play = () => {
    if (on) return a.pause()
    // Only one speaks at a time.
    for (const x of sounds.values()) if (x !== a) x.pause()
    void a.play().catch(() => again())
  }
  return <div className={made.current ? 'mk-say new' : 'mk-say'} role="group" aria-label={`Speech: ${about.slice(0, 80)}`}>
    <button type="button" className="mk-play" aria-label={on ? 'Pause' : 'Play'} title={on ? 'Pause' : 'Play'} onClick={play}><Icon n={on ? 'pause' : 'play'} z={16} /></button>
    <div className="mk-in">
      <p dir="auto" title={about}>{about}</p>
      <input type="range" className="mk-bar" aria-label="Where it is" aria-valuetext={`${clock(at)} of ${clock(long)}`} min={0} max={long || 1} step={0.1} value={Math.min(at, long || 1)} disabled={!long}
        style={{ '--at': `${long ? (at / long) * 100 : 0}%` } as CSSProperties} onChange={(e) => { a.currentTime = Number(e.target.value); again() }} />
      <div className="mk-f"><span className="nums">{clock(at)}{long > 0 && ` / ${clock(long)}`}</span><By m={m} extra={m.voice ? shown(m.voice) : undefined} />
        <B k="gho" h={26} onClick={() => void save(chat.task, m.file!)}>Save</B>{made.current && <span className="hidden" role="status">The sound is ready</span>}</div>
    </div>
  </div>
}

export const Made = (p: Props) => (p.m.kind === 'speech' ? <Speech {...p} /> : <Picture {...p} />)
