import { lazy, type ReactNode, Suspense, useEffect, useLayoutEffect, useReducer, useRef, useState } from 'react'
import { SetupCard } from './setup-open'
import { flushSync } from 'react-dom'
import { type Asking, canUndo, doingOf, HaltCard, inline, NextStep, partOf, QuestionCard, tell, useGiven, useLeft, useOnce } from './ask'
import { type Choice, Composer, giveBack } from './composer'
import { B, clock, count, cx, Dialog, Icon, Mark, Ring, took } from './kit/kit'
import { Glide, hands } from './follow'
import { Details, Panel, useOpened } from './panel'
import { asText, noteOf, type Row } from './rows'
import { RowView, Timer } from './rowview'
import { heldWords, movingWhen } from './usage'
import { agentName, busy, type Chat, chatOf, stoppable, drop, keep, useSignal, useTask } from './store'
import { intoOf } from './tasks'
import { rowAt, spot } from './said'
import { useSettings } from './theme'
import { Beside } from './where'
import { giveDropped, moving } from './works'
import { Runs } from './runs-open'
import { part, useThere } from './part'
import { hideSubs, openOf } from './subagents-open'
import type { Question, Queued, Task } from './types'
import { going } from './goopen'
import { act, layerOpen, looked, medium, move, readTo, say, scale, speak, tabs, useCol, useUi } from './ui'

// What shows the subagents comes when there are any.
const Clash = part(() => import('./clash').then((m) => m.ClashCard))
const PutLine = part(() => import('./later').then((m) => m.PutLine)), SubLine = part(() => import('./subagents-line').then((m) => m.SubLine)), Subs = part(() => import('./subagents-panel').then((m) => m.SubsPanel)), SubView = part(() => import('./subagents-panel').then((m) => m.SubView))

/// Set by the list of the open chat for Find: goes to a row, opens what is folded without moving your place, and says how far down a row is.
export const finds: { chat: { to: (i: number) => void; open: (f: () => void) => void; at: (i: number) => number } | null } = { chat: null }

const OVER = 600
/// The message a new task begins with, while its copy is being made ready.
const Brings = lazy(() => import('./brought').then((m) => ({ default: m.BroughtLine })))
const firstOf = (t: Task, c: Chat) => (t.setup && c.state === 'ready' && (t.setup.running || t.setup.ask) && !c.rows.list.some((r) => r.k === 'me') ? t.queue[0] ?? null : null)
/// Where you were in each task, also after a restart: the row at the top of the view and how far into it. None: at the end.
const places = { all: keep.get<Record<string, [string, number]>>('places', {}), put(id: string, p: [string, number] | null) { if (JSON.stringify(this.all[id] ?? null) === JSON.stringify(p)) return; if (p) this.all[id] = p; else delete this.all[id]; keep.set('places', this.all) } }
/// Chats opened since the start. Those remember their place themselves, to the pixel.
const met = new WeakSet<Chat>()
const guess = (r: Row): number => {
  switch (r.k) {
    case 'me': return 78 + Math.min(40, r.text.length / 62) * 22
    case 'say': return 34 + (r.text.length / 78) * 23
    case 'plan': return 80 + (r.text.length / 70) * 26
    case 'work': return r.run ? 34 * Math.min(5, r.items.length) : 34
    case 'line': return 34
    case 'foot': return 40
    case 'ready': return 34 + r.items.length * 28
  }
}

/// The messages. Only the ones in view are drawn. Heights are real for what was drawn and a guess for the rest,
/// and the first message in view stays where it is whatever changes above it.
export function List({ chat, task }: { chat: Chat; task: Task }) {
  useSignal(chat.signal)
  // The chat of a subagent keeps a place of its own, and there the words above the steps are the agent's.
  const here = chat.helper ? `${task.id} ${chat.helper}` : task.id
  const box = useRef<HTMLDivElement>(null), win = useRef<HTMLDivElement>(null), size = useRef<HTMLDivElement>(null)
  const [, again] = useReducer((n: number) => n + 1, 0)
  const [own, setOwn] = useState<string | null>(null), [far, setFar] = useState(false)
  // What you just sent shows at once, also before the engine has it.
  // The first message goes to the agent when the copy is ready, but it stands above that from the beginning.
  const now = chat.mine.filter((m) => !m.waits), first = now.length || chat.helper ? null : firstOf(task, chat), early = !chat.rows.list.some((r) => r.k === 'me')
  const soon: Row[] = first ? [{ k: 'me', key: 'q' + first.id, id: first.id, text: first.text, files: first.files, at: task.created, commit: null }] : now.map((m) => ({ k: 'me', key: m.key, id: m.key, text: m.text, files: m.files, at: m.at, commit: null }))
  const all: Row[] = !soon.length ? chat.rows.list : early && chat.rows.list.some((r) => r.k === 'ready') ? [...soon, ...chat.rows.list] : [...chat.rows.list, ...soon]
  const [whole, setWhole] = useState(false), [pick, setPick] = useState<{ x: number; y: number; text: string } | null>(null)
  const [want] = useState(() => { const w = met.has(chat) || chat.view.top !== null ? null : places.all[here] ?? null; met.add(chat); return w })
  const s = useRef({ want, keys: [] as string[], pre: new Float64Array(64), n: 0, a: 0, b: 0, stick: chat.view.top === null && !want, vh: 600, top: chat.view.top ?? 0, adj: 0, busy: false, mine: -1, opened: 0, unfolded: 0, from: 0, most: 0, low: 0, lowAt: -1e9, jump: 0, held: false, sent: chat.mine.at(-1)?.key, way: new Glide(), pin: null as [string, string] | null }).current
  const h = chat.view.heights

  const sums = (from: number) => {
    if (s.pre.length <= all.length) { const p = new Float64Array(all.length * 2 + 64); p.set(s.pre); s.pre = p }
    for (let i = from; i < all.length; i++) s.pre[i + 1] = s.pre[i] + (h.get(all[i].key) ?? guess(all[i]))
    s.n = all.length
  }
  const end = () => s.pre[s.n]
  const find = (y: number) => { let a = 0, b = Math.max(0, s.n - 1); while (a < b) { const m = (a + b + 1) >> 1; if (s.pre[m] <= y) a = m; else b = m - 1 } return a }
  // A short chat stands at the bottom, right above the message box.
  const lead = () => Math.max(0, s.vh - end())
  const range = () => {
    const a = find(s.top - OVER), b = Math.min(s.n, find(s.top + s.vh + OVER) + 1), ch = a !== s.a || b !== s.b
    s.a = a; s.b = b
    return ch
  }
  // Your own message always brings you to the end.
  const sent = chat.mine.at(-1)?.key
  if (sent && sent !== s.sent && !s.stick) { s.jump = Math.max(0, end() - s.vh - s.top); s.stick = true; s.busy = false; s.want = null }
  s.sent = sent ?? s.sent
  {
    // Where does the list differ from the last time? Almost always only at its end.
    const k = s.keys, n = Math.min(k.length, all.length)
    let i = 0
    while (i < n && k[i] === all[i].key) i++
    if (i < all.length || k.length !== all.length) {
      const at = find(s.top), anchor = s.stick || !k.length ? null : k[at], off = s.top - s.pre[at]
      k.length = i
      for (let x = i; x < all.length; x++) k.push(all[x].key)
      sums(i)
      if (anchor !== null) { const now = k.indexOf(anchor); if (now >= 0) s.top = s.pre[now] + off }
    }
    // The place from before the restart, as soon as its row is here. Older parts of the chat are read until it is.
    if (s.want) { const i = s.keys.indexOf(s.want[0]); if (i >= 0) { s.top = s.pre[i] + s.want[1]; s.want = null } else if (!chat.more) { s.want = null; s.stick = true } }
    if (s.stick) s.top = Math.max(0, end() - s.vh)
    range()
  }
  const place = () => {
    const b = box.current!
    if (s.stick) s.top = Math.max(0, end() - s.vh)
    // Writing scrollTop ends a running scroll. So while somebody scrolls, the rows shift and scrollTop stays.
    s.adj = s.busy && !s.stick ? s.top - b.scrollTop : 0
    win.current!.style.transform = `translateY(${s.pre[s.from] - s.adj + lead()}px)`
    const tall = Math.max(s.vh, end()) - s.adj
    size.current!.style.height = tall + 'px'; 
    if (tall - s.vh < s.most) { s.low = tall - s.vh; s.lowAt = performance.now() }
    s.most = tall - s.vh
    if (!s.adj && Math.abs(b.scrollTop - s.top) > 1) { b.scrollTop = s.top; s.mine = b.scrollTop }
  }
  const measure = () => {
    const anchor = find(s.top), off = s.top - s.pre[anchor]
    let low = -1
    for (const el of win.current!.children as HTMLCollectionOf<HTMLElement>) {
      const i = +el.dataset.i!, r = all[i], whole = el.offsetHeight, part = el.getBoundingClientRect().height, x = Math.abs(part - whole) < 1 ? part : whole
      // With the part of a pixel: rounded, many rows together end too low.
      if (r && Math.abs((h.get(r.key) ?? -1) - x) > .01) { h.set(r.key, x); if (low < 0 || i < low) low = i }
    }
    if (low >= 0) { sums(low); if (!s.stick) s.top = s.pre[anchor] + off }
    place()
    return range()
  }
  const marks = () => {
    // The message that the top of the view belongs to, unless the next one is already coming into view.
    let i = find(s.top + 70)
    while (i >= 0 && all[i]?.k !== 'me') i--
    const r = i >= 0 && s.top > s.pre[i + 1] - 20 ? all[i] : null
    // With hardly any chat in view it would only be in the way.
    setOwn(s.vh > 130 ? r?.key ?? null : null); setFar(s.vh > 130 && !s.stick && end() - s.top - s.vh > 400)
  }
  // Steps that fold away or appear would make the chat jump, so it glides to its new place.
  // What you fold yourself is moved by motion.ts, which keeps the line you pressed under your mouse. Both together would move it twice.
  const glide = () => { const you = s.opened !== s.unfolded; s.unfolded = s.opened; s.way.done(win.current!, all, s.a, s.b, (i) => ({ y: s.pre[i] - s.top + lead(), h: s.pre[i + 1] - s.pre[i] }), s.stick && !you, s.jump); s.jump = 0 }
  useLayoutEffect(() => {
    if (s.want) void chat.loadOlder()
    let more = measure()
    // Opened at the end: it goes on following when the end is still in view, or while the agent works and what you clicked stays in view.
    if (s.held) {
      s.held = false
      const past = end() - s.vh - s.top, f = document.activeElement, y = f && win.current!.contains(f) ? f.getBoundingClientRect().top - box.current!.getBoundingClientRect().top : -1
      if (past <= 1 || (busy(task) && y - past > 40)) { s.stick = true; place(); more = range() || more }
    }
    if (more) { again(); return }
    glide(); marks()
  })
  const latest = useRef({ measure, place, range, marks, glide }); latest.current = { measure, place, range, marks, glide }
  useLayoutEffect(() => {
    const b = box.current!
    s.vh = b.clientHeight
    const ro = new ResizeObserver(() => {
      s.vh = b.clientHeight
      if (latest.current.measure()) flushSync(again); else { latest.current.glide(); latest.current.marks() }
    })
    ro.observe(b); ro.observe(win.current!)
    const save = () => { if (s.want) return; const at = find(s.top); places.put(here, s.stick || !s.keys.length ? null : [s.keys[at], Math.round(s.top - s.pre[at])]) }
    const settle = () => { save(); s.busy = false; if (s.adj) latest.current.place(); latest.current.marks(); if (s.top < 2000) void chat.loadOlder() }
    const hand = hands(b)
    const on = () => {
      if (Math.abs(b.scrollTop - s.mine) < 1) { s.mine = -1; return }
      // The page was shorter for a moment, so the browser moved it, not you. Anything else is you, or a screen reader.
      if (s.stick && !hand.up() && performance.now() - s.lowAt < 150 && b.scrollTop >= s.low - 1) { latest.current.place(); return }
      s.busy = true
      const was = s.top
      s.top = b.scrollTop + s.adj
      // Any move up lets go of the end, also a small one while text arrives.
      s.stick = s.top > end() - s.vh - (s.top >= was ? 24 : 1) || b.scrollTop + b.clientHeight >= b.scrollHeight - 1
      if (b.scrollTop <= 0 && s.adj) settle()
      if (latest.current.range()) flushSync(again)
      else latest.current.marks()
    }
    b.addEventListener('scroll', on, { passive: true }); b.addEventListener('scrollend', settle); addEventListener('pagehide', save)
    if (s.top < 2000) void chat.loadOlder()
    return () => { hand.off(); s.way.stop(); ro.disconnect(); b.removeEventListener('scroll', on); b.removeEventListener('scrollend', settle); removeEventListener('pagehide', save); save(); chat.view.top = s.stick ? null : s.top }
  }, [])
  const to = (y: number, stick = false) => { s.busy = false; s.jump = stick && !s.stick ? Math.max(0, end() - s.vh - s.top) : 0; s.stick = stick; s.top = Math.max(0, y); if (latest.current.range()) flushSync(again); latest.current.place(); latest.current.glide(); latest.current.marks() }
  // Opening something keeps its first line in place, also at the end of the chat.
  const openAt = useRef((f: () => void) => { if (s.stick) { s.held = true; s.stick = false } s.opened++; f(); again() }).current
  const { on } = useCol(), active = useRef(on); active.current = on
  useEffect(() => { if (on) finds.chat = { to: (i) => to(s.pre[i] - 60), open: openAt, at: (i) => s.pre[i] / Math.max(1, end()) }; return () => { finds.chat = null } }, [on])
  // A message that was found in the search: its row comes into view and lights up once. Older parts are read until it's there.
  useSignal(spot.s)
  useLayoutEffect(() => {
    const x = spot.it
    if (!x || x.task !== task.id || chat.helper) return
    const at = rowAt(chat, x.seq)
    if (!at) { if (chat.more) void chat.loadOlder(); else spot.it = null; return }
    spot.it = null; s.want = null
    if (at.open && !chat.open.get(at.open)) openAt(() => chat.open.set(at.open!, true))
    to(s.pre[at.row] - 60)
    const key = all[at.row]?.key
    setTimeout(() => {
      const i = s.keys.indexOf(key ?? ''), row = win.current?.querySelector(`[data-i="${i}"]`), el = (at.note && row?.querySelector(`[data-note="${CSS.escape(at.note)}"]`)) || row?.querySelector('.bubble, .say') || row
      if (!el || !box.current) return
      const d = el.getBoundingClientRect().top - box.current.getBoundingClientRect().top
      if (d < 0 || d > s.vh - 80) to(s.top + d - 60)
      el.animate([{ backgroundColor: 'var(--lit)', boxShadow: '0 0 0 8px var(--lit)' }, { backgroundColor: 'var(--lit)', boxShadow: '0 0 0 8px var(--lit)', offset: 0.6 }, {}], 2600)
    }, 60)
  })
  // The keys for scrolling work from everywhere in the chat, also while the message box has the focus.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.defaultPrevented || !active.current) return
      const t = e.target as HTMLElement, field = !!t.closest?.('input,textarea')
      if (e.ctrlKey && e.key === 'End' && !field) { e.preventDefault(); to(end(), true) }
      else if (e.key === 'PageUp' || e.key === 'PageDown') { e.preventDefault(); const y = s.top + (e.key === 'PageUp' ? -1 : 1) * (s.vh - 60); to(Math.min(y, end() - s.vh), y >= end() - s.vh) }
    }
    addEventListener('keydown', key); return () => removeEventListener('keydown', key)
  }, [])

  // Ctrl A means the whole chat, also the part that isn't drawn or not even read yet. So copying takes it from the data.
  const all2 = useRef(whole); all2.current = whole
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!active.current) return
      const t = e.target as HTMLElement, f = t.closest?.('input,textarea') as HTMLTextAreaElement | null
      if (e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'a' && !layerOpen() && (!f || (f.closest('.box') && !f.value)) && !t.closest?.('.panel')) {
        e.preventDefault(); getSelection()?.removeAllRanges(); setWhole(true); speak('The whole chat is selected')
        void (async () => { while (chat.more) { const n = chat.events.length; await chat.loadOlder(); if (chat.events.length === n) await new Promise((r) => setTimeout(r, 50)) } })()
      } else if (all2.current && !['Control', 'Shift', 'Alt'].includes(e.key) && !(e.ctrlKey && 'c' === e.key.toLowerCase())) { setWhole(false); if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation() } }
    }
    const copy = (e: ClipboardEvent) => {
      if (!all2.current || !active.current) return
      e.preventDefault()
      const text = () => asText(chat.rows.list, agentName(task.agent)), done = () => say('The whole chat is copied')
      if (!chat.more) { e.clipboardData!.setData('text/plain', text()); done() }
      else void (async () => { while (chat.more) await new Promise((r) => setTimeout(r, 50)); await navigator.clipboard.writeText(text()).then(done, () => say('Couldn’t copy')) })()
    }
    const off = () => { if (all2.current) setWhole(false) }
    // What is selected stays drawn, so that a selection survives scrolling.
    let soon = 0
    const look = () => {
      const g = getSelection(), w = win.current, of = (n: Node | null | undefined) => { const e = n instanceof Element ? n : n?.parentElement, r = e && w?.contains(e) ? e.closest<HTMLElement>('[data-i]') : null; return r ? +r.dataset.i! : -1 }
      const a = g && !g.isCollapsed ? of(g.anchorNode) : -1, b = g && !g.isCollapsed ? of(g.focusNode) : -1, had = !!s.pin
      s.pin = a < 0 && b < 0 ? null : [s.keys[a < 0 ? b : b < 0 ? a : Math.min(a, b)], s.keys[Math.max(a, b)]]
      if (had && !s.pin) again()
      clearTimeout(soon); setPick(null)
      if (a >= 0 && b >= 0) soon = window.setTimeout(() => {
        const g = getSelection(), text = g?.toString().trim(); if (!g || !text || !g.rangeCount) return
        const r = [...g.getRangeAt(0).getClientRects()].at(-1), v = box.current?.getBoundingClientRect()
        if (r && v && r.bottom > v.top && r.bottom < v.bottom) setPick({ x: Math.min(r.right, v.right - 90 * scale()), y: Math.min(r.bottom + 6, v.bottom - 34 * scale()), text })
      }, 250)
    }
    const gone = () => setPick(null), b = box.current!
    addEventListener('keydown', key, true); document.addEventListener('copy', copy); document.addEventListener('pointerdown', off); document.addEventListener('selectionchange', look); b.addEventListener('scroll', gone, { passive: true })
    return () => { clearTimeout(soon); removeEventListener('keydown', key, true); document.removeEventListener('copy', copy); document.removeEventListener('pointerdown', off); document.removeEventListener('selectionchange', look); b.removeEventListener('scroll', gone) }
  }, [])

  const rows = [], foot = all.findLastIndex((r) => r.k === 'foot'), msg = own ? all.find((r) => r.key === own) : null
  const parts: [number, number][] = [[s.a, s.b]]
  if (s.pin) {
    const a = s.keys.indexOf(s.pin[0]), b = s.keys.indexOf(s.pin[1]) + 1
    if (a >= 0 && b > a) { if (a <= s.b && b >= s.a) parts[0] = [Math.min(a, s.a), Math.max(b, s.b)]; else if (b < s.a) parts.unshift([a, b]); else parts.push([a, b]) }
  }
  s.from = parts[0][0]
  for (const [n, [from, to]] of parts.entries()) { if (n) rows.push(<div key="between" aria-hidden style={{ height: s.pre[from] - s.pre[parts[0][1]] }} />); for (let i = from; i < to; i++) {
    const r = all[i]
    // What went wrong stands in the card below already.
    const twice = !chat.helper && r.k === 'line' && r.icon === 'fail' && i === all.length - 1 && task.state === 'failed'
    rows.push(<div key={r.key} data-i={i} className={cx('row', 'r-' + r.k, i > 0 && 'after-' + all[i - 1].k)}>{!twice && <RowView r={r} chat={chat} last={i === foot} openAt={openAt} opened={s.opened} />}</div>)
  } }
  return (
    <div className="chat-mid">
      {msg?.k === 'me' && <button type="button" className="own" title={msg.text.slice(0, 400)} aria-label={chat.helper ? 'Go to what it was asked' : 'Go to your message'} onClick={() => { const i = s.keys.indexOf(msg.key); to(s.pre[i] - 20) }}><i>{chat.helper ? 'Asked' : 'You'}</i><span dir="auto">{msg.text.slice(0, 300)}</span><small>{clock(msg.at)}</small><Icon n="arrow-up" z={16} /></button>}
      <div className={cx('scroll', whole && 'whole')} ref={box} tabIndex={-1} role="log" aria-label={chat.helper ? 'Chat of a subagent' : `Chat with ${agentName(task.agent)}`} aria-live="off" data-chat><div ref={size} className="size"><div ref={win} className="rows">{rows}</div></div></div>
      {pick && <B className="quote" style={{ left: pick.x, top: pick.y }} onPointerDown={(e) => e.preventDefault()} onClick={() => { act.quote?.(pick.text); getSelection()?.removeAllRanges() }}>Quote</B>}
      {far && <B className="latest" icon="arrow-down" onClick={() => to(end(), true)}>Latest</B>}
    </div>
  )
}

/// Between two steps nothing else moves, so this says that the agent is busy.
function Busy({ task, chat }: { task: Task; chat: Chat }) {
  useSignal(chat.signal)
  const left = useLeft(chat.rows.wait?.next ?? undefined)
  // The steps that get the copy ready tell it themselves.
  if (!busy(task) || task.setup?.running) return null
  const l = chat.rows.list.at(-1), it = l?.k === 'work' && l.run ? l.items.at(-1) : null, who = agentName(task.agent), w = chat.rows.wait
  if (w) return <div className="busy"><Mark s="work" /><span>{who}’s servers don’t answer</span><small>{left > 900 ? `tries again in ${took(left)}` : 'tries again now'}</small></div>
  // A command that can write waits for this.
  const k = task.keeping
  if (k) return <div className="busy"><Mark s="work" /><span>Keeping a copy of your files first{k.of > 0 && `, ${k.done.toLocaleString('en')} of ${k.of.toLocaleString('en')}`}</span></div>
  if (chat.rows.sums) return <div className="busy"><Mark s="work" /><span>{who} sums up older messages, to make room</span><small><Timer from={task.since} /></small></div>
  // The agent waits for its subagents, or has answered while they go on: the line about them says it.
  if (task.subagents > 0 && (l?.k === 'foot' || it?.k === 'helper')) return null
  const shown = (l?.k === 'say' && l.live) || (it && ((it.k === 'step' || it.k === 'helper') ? it.state === 'run' : it.k === 'think' && it.live))
  // What it last said it does. A step that runs has its own mark and its own time, so then it's only the words. It stays while the steps of it run, and goes when the turn ends. All of it is in the folded work.
  const said = task.agent === 'claude' ? noteOf(chat.rows.list) : null
  if (said) return <div className="busy said">{shown ? <i /> : <Mark s="work" />}<span key={said} dir="auto" title={said}>{inline(said)}</span>{!shown && <small><Timer from={task.since} /></small>}</div>
  return <div className="busy">{!shown && <><Mark s="work" /><span>{task.state === 'starting' ? `Starting ${who}` : `${who} is thinking`}</span><small><Timer from={task.since} /></small></>}</div>
}
/// The list the agent made for itself. One line, and all of it after a click.
function Todo({ task, chat }: { task: Task; chat: Chat }) {
  useSignal(chat.signal)
  const [open, setOpen] = useState(false), all = chat.rows.todo, n = all.filter((x) => x.state === 'done').length
  if (!busy(task) || all.length < 2 || n === all.length) return null
  const at = all.find((x) => x.state === 'doing') ?? all.find((x) => x.state === 'open')
  return <div className="todo">
    <button type="button" className="line" aria-expanded={open} title={at?.text} onClick={() => setOpen(!open)}><Ring p={(n / all.length) * 100} /><span className="line-t" dir="auto">{at?.text}</span><span className="line-r">{n} of {all.length} done</span><Icon n="chevron-right" z={14} className="tw" /></button>
    {open && <ol>{all.map((x, i) => <li key={i} className={x.state}>{x.state === 'done' ? <Icon n="check" z={14} /> : x.state === 'doing' ? <Mark s="work" /> : <i />}<span dir="auto">{x.text}</span></li>)}</ol>}
  </div>
}

/// A move to another agent that waits: when it happens, and a way to take it back.
function Moving({ task }: { task: Task }) {
  const [busy, once] = useOnce(), m = task.moving
  if (!m) return null
  const words = `Moves to ${agentName(m.agent)} ${movingWhen(m, task.agent)}`
  return <div className="queue still"><div className="q held moving"><Icon n="clock" z={13} /><span title={words}>{words}</span><B k="gho" h={24} off={busy} onClick={() => once(() => tell({ cmd: 'task.move.cancel', args: { task: task.id } }))}>Don’t move</B></div></div>
}
function Queue({ task, chat }: { task: Task; chat: Chat }) {
  useSignal(chat.signal)
  // Until the engine agrees, the new order is only here.
  const [order, setOrder] = useState<string[] | null>(null), [lift, setLift] = useState<string | null>(null), list = useRef<HTMLDivElement>(null)
  const all = order ? order.flatMap((id) => task.queue.find((q) => q.id === id) ?? []).concat(task.queue.filter((q) => !order.includes(q.id))) : task.queue
  // A message that already stands in the chat isn't waiting anymore.
  const first = firstOf(task, chat), queue = all.filter((q) => q !== first && !chat.mine.some((m) => !m.waits && m.text === q.text)), soonest = chat.mine.filter((m) => m.waits && !queue.some((q) => q.text === m.text))
  if (!queue.length && !soonest.length) return null
  const run = busy(task) || task.state === 'question', groups = run ? [queue.filter((q) => q.when !== 'when_done'), queue.filter((q) => q.when === 'when_done')] : [queue]
  const tells = (id: string, g: Queued[], to: number) => {
    const rest = g.filter((q) => q.id !== id), o = [...rest.slice(0, to).map((q) => q.id), id, ...rest.slice(to).map((q) => q.id)]
    setOrder([...o, ...queue.filter((q) => !g.includes(q)).map((q) => q.id)])
    return rest[to]?.id ?? null
  }
  const send = (id: string, before: string | null) => void tell({ cmd: 'queue.move', args: { task: task.id, queued: id, before } }).finally(() => setOrder(null))
  const drag = (q: Queued, g: Queued[]) => (e: React.PointerEvent) => {
    e.preventDefault(); setLift(q.id)
    let before: string | null | undefined
    const at = (m: PointerEvent) => {
      const rows = [...list.current!.querySelectorAll<HTMLElement>('[data-q]')].filter((r) => r.dataset.q !== q.id && g.some((x) => x.id === r.dataset.q))
      before = tells(q.id, g, rows.filter((r) => { const b = r.getBoundingClientRect(); return b.top + b.height / 2 < m.clientY }).length)
    }
    const end = () => { removeEventListener('pointermove', at); removeEventListener('pointerup', end); removeEventListener('pointercancel', end); setLift(null); if (before !== undefined) send(q.id, before) }
    addEventListener('pointermove', at); addEventListener('pointerup', end); addEventListener('pointercancel', end)
  }
  const row = (q: Queued, g: Queued[]) => <Waiting key={q.id} task={task} q={q} run={busy(task)} lift={lift === q.id} grip={g.length > 1 ? <button type="button" className="b gho only grab" aria-label="Move, with the arrow up and down" title="Drag to move" onPointerDown={drag(q, g)} onKeyDown={(e) => {
    const d = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0, to = g.indexOf(q) + d
    if (d) { e.preventDefault(); e.stopPropagation(); if (to >= 0 && to < g.length) { send(q.id, tells(q.id, g, to)); speak(`Now number ${to + 1} of ${g.length}`) } }
  }}><svg aria-hidden className="i" width="14rem" height="14rem" viewBox="0 0 14 14" fill="currentColor">{[3.5, 7, 10.5].map((y) => [5, 9].map((x) => <circle key={x + ' ' + y} cx={x} cy={y} r="1" />))}</svg></button> : null} />
  const name = (n: number) => (!run ? `${count(queue.length || soonest.length, 'message')} ${agentName(task.agent)} hasn’t seen yet` : n ? 'When it’s done' : task.state === 'question' ? 'After the question' : 'After this step')
  // While nothing runs, these messages are what happens next, so what you can do with them stays in view.
  return <div className={cx('queue', !run && 'still')} ref={list}>{groups.map((g, n) => (g.length > 0 || (!n && soonest.length > 0)) && <section key={n}><h3>{name(n)}</h3>{g.map((q) => row(q, g))}{!n && soonest.map((m) => <div className="q soon" key={m.key}><span dir="auto">{m.text || count(m.files.length, 'file')}</span></div>)}</section>)}</div>
}
function Waiting({ task, q, run, grip, lift }: { task: Task; q: Queued; run: boolean; grip: ReactNode; lift: boolean }) {
  const [edit, setEdit] = useState<string | null>(null), [busy, once] = useOnce(), left = useRef<string | null>(null), pen = useRef<HTMLDivElement>(null)
  left.current = edit !== null && edit.trim() !== q.text ? edit : null
  // When the agent takes the message while you are changing it, your words don't get lost.
  useEffect(() => () => { if (left.current) { giveBack(task.id, left.current, []); say('The agent already has the old message. Your new words are in the box') } }, [])
  const off = () => tell({ cmd: 'task.unqueue', args: { task: task.id, queued: q.id } })
  const shut = () => { left.current = null; setEdit(null); setTimeout(() => pen.current?.querySelector<HTMLElement>('[data-pen]')?.focus()) }
  const save = () => { const t = edit!.trim(); if (!t || t === q.text) shut(); else once(() => tell({ cmd: 'queue.edit', args: { task: task.id, queued: q.id, text: t } }).then((r) => { if (r) shut() })) }
  if (edit !== null) return <div className="q edit" data-q={q.id} ref={pen}>
    <textarea autoFocus dir="auto" rows={1} aria-label="Change the message that waits" value={edit} onFocus={(e) => e.target.setSelectionRange(edit.length, edit.length)} onChange={(e) => setEdit(e.target.value)} onKeyDown={(e) => {
      if (e.nativeEvent.isComposing) return
      if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); save() } else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); e.nativeEvent.stopImmediatePropagation(); shut() }
    }} />
    <B k="gho" h={26} keys="Enter" off={busy} onClick={save}>Save</B><B k="gho" h={26} icon="x" lab="Leave it as it was, Esc" onClick={shut} /></div>
  // A held message says when it goes. Send now lets it go as it was sent; the cross takes it away.
  const held = heldWords(q), release = () => once(() => tell({ cmd: 'queue.hold', args: { task: task.id, queued: q.id, until: null, limit: null } }))
  return <div className={cx('q', lift && 'lift', held && 'held')} data-q={q.id} ref={pen}>{grip}<span title={q.text} dir="auto">{q.text || count(q.files.length, 'file')}</span>{q.text && q.files.length > 0 && <small>{count(q.files.length, 'file')}</small>}
    {held && <small className="q-when" title={held}><Icon n="clock" z={12} />{held.split(', when')[0]}</small>}
    {held ? <B k="gho" h={24} off={busy} onClick={release}>{!run ? 'Send now' : q.when === 'when_done' ? 'Send when done' : 'Send after this step'}</B> : <B k="gho" h={24} off={busy} onClick={() => once(() => off().then((r) => r && tell({ cmd: 'task.send', args: { task: task.id, text: q.text, files: q.files, when: 'now' } })))}>{run ? 'Interrupt and send' : 'Send only this'}</B>}
    <B k="gho" h={24} icon="pencil" lab="Edit" data-pen onClick={() => setEdit(q.text)} /><B k="gho" h={24} icon="x" lab="Remove" off={busy} onClick={() => once(off)} /></div>
}

export function ChatView({ id }: { id: string }) {
  const now = useTask(id), kept = useRef<Task | null>(null)
  // A card whose file isn't there yet, in the first second or on a slow disk: the chat stays as it was, and then moves once.
  const there = useThere(now?.question ? QuestionCard : now?.state === 'stopped' || now?.state === 'failed' ? HaltCard : null)
  if (there || !now || kept.current?.id !== id) kept.current = there ? now ?? null : null
  const task = kept.current
  if (now && !task) return <div className="chat"><div className="chat-mid loading" /></div>
  return task ? <Open key={task.chat} task={task} /> : <div className="empty">This task is gone.</div>
}
function Open({ task }: { task: Task }) {
  const chat = chatOf(task), turn = useRef(0), u = useUi(), { on } = useCol(), api = useRef<Asking | null>(null)
  const [sheet, setSheet] = useState(false), [slow, setSlow] = useState(false), file = useOpened(task)
  // A changed setting shows at once. When the engine says no, the old one is back.
  const [want, setWant] = useState<Partial<Choice>>({}), [backing, once] = useOnce()
  useSignal(chat.signal)
  useEffect(() => { void chat.load(); const t = setTimeout(() => setSlow(true), 300); return () => clearTimeout(t) }, [chat])
  useEffect(() => { const f = () => { if (document.hasFocus()) { readTo(task); if (task.state === 'ready') looked(task) } }; f(); addEventListener('focus', f); return () => removeEventListener('focus', f) }, [task.seq, task.state])
  useEffect(() => setSheet(false), [task.question?.id])
  useEffect(() => { if (!on || task.works !== 'alone' || task.deleted) return; const f = (p: string) => { giveDropped(task, p); return true }; drop.folder = f; return () => { if (drop.folder === f) drop.folder = undefined } }, [on, task.id, task.works, task.deleted])
  const panel = on && (medium() ? u.over === 'panel' : u.panel), beside = panel && (tabs.of.get(task.id) ?? 'changes') === 'changes', run = busy(task), q = task.question, halted = task.state === 'stopped' || task.state === 'failed'
  const list = chat.rows.list, last = list.findLast((r) => r.k === 'me'), cut = list.findLast((r) => r.k === 'work')
  const it = cut?.k === 'work' ? cut.items.findLast((x) => x.k === 'step') : null, doing = it?.k === 'step' && it.state === 'cut' ? doingOf(it.step.kind, it.step.file) : null
  const who = agentName(task.agent), asks = q && task.setup?.ask?.question === q.id ? task.setup.ask : null; useGivenOf(q)
  // Right after an answer the card goes, and the chat above would slide down under your mouse, Undo with it.
  // The box keeps the card's height for a moment, so Undo stays where you saw it, and a next card takes that place.
  const dock = useRef<HTMLDivElement>(null), tall = useRef(0), hold = useRef(0), askedRef = useRef('')
  useLayoutEffect(() => {
    const d = dock.current; if (!d) return
    const was = tall.current, now = d.offsetHeight
    // In a short window the question can fill the chat. Release its space so the answer and Undo can appear.
    if (q?.id !== askedRef.current && askedRef.current && !q && was > now && canUndo() && d.parentElement!.clientHeight - was >= 120 * scale()) {
      d.style.minHeight = `${was}px`; clearTimeout(hold.current)
      hold.current = window.setTimeout(() => { d.style.minHeight = ''; tall.current = d.offsetHeight }, 1200)
    } else if (q && d.style.minHeight) { clearTimeout(hold.current); d.style.minHeight = '' }
    askedRef.current = q?.id ?? ''; if (!d.style.minHeight) tall.current = d.offsetHeight
  })
  useEffect(() => () => clearTimeout(hold.current), [])
  const hint = asks ? `Say more, ${who} reads it when it starts` : q ? (q.kind === 'plan' ? 'Or say what should be different' : q.kind === 'choice' && q.parts[partOf(q)]?.free ? (q.parts[partOf(q)].answers.some((a) => a.id !== 'decline' && a.id !== 'skip') ? 'Or type your own answer' : 'Type your answer') : 'Or say something else') : run ? `Say more while ${who} works` : task.state === 'merging' ? 'Go on as soon as it’s merged' : task.state === 'merged' ? `What’s next? ${who} goes on from the newest ${intoOf(task)}` : `Message ${who}, @ for a file, / for a command`
  // With the sidebar on the right the changes stand on the left, also in the page, so that Tab goes the way you see.
  const right = useSettings().sidebar === 'right', side = panel && <Panel task={task} open={file}>{sheet && q ? <Sheet><Details task={task} q={q} close={() => setSheet(false)} /></Sheet> : openOf(task.id).list && <Sheet key="subs"><Suspense fallback={null}><Subs task={task} close={() => hideSubs(task.id)} /></Suspense></Sheet>}</Panel>
  const sub = openOf(task.id).chat
  return (
    <>
      {right && side}
      {sub ? <div className="chat" data-part="chat"><Suspense fallback={null}><SubView key={sub} task={task} id={sub} List={List} /></Suspense></div> : <div className="chat" data-part="chat">
        {chat.state === 'ready' ? <List key={chat.id + scale()} chat={chat} task={task} /> : <div className="chat-mid loading">{chat.problem ? <div className="empty"><p>{chat.problem.text}</p><B onClick={() => void chat.load()}>Try again</B></div> : slow && <div className="ghosts" role="img" aria-label="Loading"><i /><i /><i /></div>}</div>}
        <div className="dock" data-part="box" ref={dock}>
          {chat.state === 'ready' && <><Todo task={task} chat={chat} /><Busy task={task} chat={chat} /></>}
          {!!task.programs?.length && !task.deleted && !task.put.archived && <Suspense fallback={null}><Runs task={task} /></Suspense>}
          {task.subagents > 0 && !task.deleted && <Suspense fallback={null}><SubLine task={task} /></Suspense>}
          {/* With the changes open, the next step stands there. */}
          <Beside task={task} />
          {task.solve && !task.deleted && task.state !== 'merging' && task.state !== 'merged' && task.state !== 'question' ? <Suspense fallback={null}><Clash task={task} beside={beside} /></Suspense> : <NextStep task={task} beside={beside} />}
          {asks && q ? <Suspense fallback={null}><SetupCard key={q.id} task={task} ask={asks} /></Suspense> : q && <QuestionCard key={q.id} task={task} q={q} api={api} details={() => setSheet(!sheet)} />}
          {halted && !moving.has(task.id) && chat.state === 'ready' && <HaltCard key={task.since} task={task} undo={last?.k === 'me' ? last.commit : null} doing={doing} why={chat.rows.stopped} />}
          {task.deleted ? <div className="strip"><Icon n="trash" z={15} /><span>You deleted this task. It stays for 30 days.</span><span className="gap" /><B off={backing} onClick={() => once(() => tell({ cmd: 'task.bring_back', args: { task: task.id } }))}>Bring it back</B></div> : <Composer key={task.id} id={task.id} project={task.project} task={task.id} label={`Message ${who}`} hint={hint} run={run} halts={stoppable(task)} fixed context={task.context} accounts={{ of: (k) => (k === task.agent ? task.account ?? '' : ''), set: (_, account) => going.set({ is: 'hand', task: task.id, account }) }} above={<>{task.project && !task.deleted && !q && <Suspense fallback={null}><Brings project={task.project} task={task.id} /></Suspense>}{!run && (task.put.later || task.put.archived || (task.put.from && !task.put.from.on)) && <Suspense fallback={null}><PutLine task={task} /></Suspense>}<Moving task={task} /><Queue task={task} chat={chat} /></>}
            value={{ agent: task.agent, model: task.model, effort: task.effort, setting: task.setting, ...want }} asks={q && !asks ? { key: `${q.id} ${partOf(q)}`, free: q.kind !== 'permission' && !!q.parts[partOf(q)]?.free } : null}
            set={(c) => {
              const n = ++turn.current; setWant((w) => ({ ...w, ...c }))
              void tell({ cmd: 'task.set', args: { task: task.id, title: null, setting: c.setting ?? null, model: c.model ?? null, effort: c.effort ?? null } }).then((r) => setTimeout(() => { if (n === turn.current) setWant({}) }, r ? 300 : 0))
            }}
            send={async (text, f, when, late, hold) => {
              // An answer is only text. The agent reads a file by its path.
              if (q && api.current && !late && (q.kind !== 'choice' || q.parts[partOf(q)]?.free)) return api.current.words([text, ...f].filter(Boolean).join('\n'))
              const waits = !!hold || (when !== 'now' && (run || !!q)), off = chat.show(text, f, waits), r = await tell({ cmd: 'task.send', args: { task: task.id, text, files: f, when, until: hold?.until ?? null, limit: hold?.limit ?? null } })
              if (r) setTimeout(off, waits ? 400 : 5000); else off()
              return !!r
            }}
            stop={() => void tell({ cmd: 'task.stop', args: { task: task.id } })}
            empty={() => api.current?.enter()} arrows={(d) => api.current?.arrows(d) ?? false}
            last={() => (last?.k === 'me' ? last.text : undefined)} />}
        </div>
      </div>}
      {!right && side}
      {!panel && sheet && q && <Dialog label="Details" close={() => setSheet(false)} className="facts"><Details task={task} q={q} close={() => setSheet(false)} /></Dialog>}
    </>
  )
}
/// A question with several parts: which one is open changes what typed words mean.
const none: Question = { id: '', kind: 'choice', asked: '', parts: [], step: null, steps: [] }
const useGivenOf = (q: Question | null) => void useGiven(q ?? none)
function Sheet({ children }: { children: ReactNode }) {
  const el = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => { move(el.current, [{ opacity: 0, transform: 'translateY(24px)' }, {}], 260) }, [])
  // It starts right under the head of the panel, so that no half line of the changes peeks out above it.
  useLayoutEffect(() => {
    const s = el.current, p = s?.parentElement, h = p?.querySelector<HTMLElement>(':scope > .panel-h')
    if (!s || !h || p!.classList.contains('bare-p')) return
    const fit = () => { s.style.top = `${h.offsetTop + h.offsetHeight + 4}px` }
    fit(); const o = new ResizeObserver(fit); o.observe(h); return () => o.disconnect()
  }, [])
  return <div className="sheet" ref={el}>{children}</div>
}
