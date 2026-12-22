import { useEffect, useLayoutEffect, useReducer, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { AgentLogo, B, clock, cx, Icon } from './kit/kit'
import { Glide, hands } from './follow'
import { asText, type Row, stopLines } from './rows'
import { RowView } from './rowview'
import { agentName, busy, type Chat, keep, useSignal } from './store'
import { rowAt, spot } from './said'
import type { Task } from './types'
import { act, layerOpen, say, scale, speak, useCol } from './ui'
import { finds, firstOf } from './chat'
import { copy } from './md'
import { quotesOf } from './quotes'
import { editingQueue } from './chat-parts'
import { waiting } from './queue'

const OVER = 600
/// Where you were in each task, also after a restart: the row at the top of the view and how far into it. None: at the end.
/// An older version of Review kept its own places under this name too. Those aren't rows, so they don't count here (`of`).
const places = { all: keep.get<Record<string, [string, number]>>('places', {}), of(id: string) { const p = this.all[id]; return Array.isArray(p) ? p : null }, put(id: string, p: [string, number] | null) { if (JSON.stringify(this.all[id] ?? null) === JSON.stringify(p)) return; if (p) this.all[id] = p; else delete this.all[id]; keep.set('places', this.all) } }
/// How a chat ended when you left it at its end: its last row, how high that was at the normal text size, your last
/// message, for when that row became part of another, and the last event, because without a newer one nothing is new.
/// Only of the newest 200, because nearly every chat is left at its end.
type End = [last: string, high: number, mine: string | null, seq: number]
const ends = { all: keep.get<Record<string, End>>('ends', {}), put(id: string, e: End | null) { if (JSON.stringify(this.all[id] ?? null) === JSON.stringify(e)) return; delete this.all[id]; if (e) this.all[id] = e; const l = Object.keys(this.all); if (l.length > 200) delete this.all[l[0]]; keep.set('ends', this.all) } }
/// A message of yours can have another key after a restart, but its id stays.
const nameOf = (r: Row) => (r.k === 'me' ? r.id : r.key)
const lastEvent = (c: Chat) => c.events.at(-1)?.seq ?? 0
/// The row after which something new can stand, and how much of that row you saw. None: nothing new, or it isn't read anymore.
const newsOf = (e: End | undefined, chat: Chat): [string, number] | null => {
  const l = chat.rows.list, last = l.at(-1); if (!e || !last || (lastEvent(chat) <= e[3] && !(last.k === 'say' && last.live))) return null
  const r = l.findLast((x) => nameOf(x) === e[0]); if (r) return [r.key, e[1] * scale()]
  const mine = l.findLast((x) => nameOf(x) === e[2]); return mine ? [mine.key, Infinity] : null
}
/// So much of what you knew already stands above what is new.
const KNOWN = 60
/// Chats opened since the start. Those remember their place themselves, to the pixel.
const met = new WeakSet<Chat>()
const guess = (r: Row): number => {
  switch (r.k) {
    case 'me': return 78 + Math.min(40, r.text.length / 62) * 22
    case 'say': return 34 + (r.text.length / 78) * 23
    case 'plan': return 80 + (r.text.length / 70) * 26
    case 'work': return r.run ? 34 * Math.min(5, r.items.length) : 34
    case 'line': return 34
    case 'pics': return 112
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
  const [own, setOwn] = useState<string | null>(null), [far, setFar] = useState('')
  // What you just sent shows at once, also before the engine has it.
  // The first message goes to the agent when the copy is ready, but it stands above that from the beginning.
  // One that couldn't be sent stays where it was, with what you can do about it.
  // Which of them wait is known only after a look at the queue: without internet one waits that began as sent.
  const later = waiting(task, chat)
  const now = chat.mine.filter((m) => !m.waits || m.failed), first = now.some((m) => !m.failed) || chat.helper ? null : firstOf(task, chat), early = !chat.rows.list.some((r) => r.k === 'me')
  // The same bubble once the agent has read it.
  if (first && !chat.keys.has(first.id)) chat.keys.set(first.id, 'q' + first.id)
  const soon: Row[] = [...first ? [{ k: 'me', key: chat.keys.get(first.id)!, id: first.id, text: first.text, files: first.files, at: task.created, commit: null } as const] : [], ...now.map((m): Row => ({ k: 'me', key: m.key, id: m.key, text: m.text, files: m.files, at: m.at, commit: null, unsent: m.failed && m }))]
  const said: Row[] = !soon.length ? chat.rows.list : early && chat.rows.list.some((r) => r.k === 'ready') ? [...soon, ...chat.rows.list] : [...chat.rows.list, ...soon]
  // What waits stands below all of it, on your side.
  const all: Row[] = later.length ? [...said, ...later] : said
  const [whole, setWhole] = useState(false), [pick, setPick] = useState<{ x: number; y: number; text: string } | null>(null)
  const [{ want, news }] = useState(() => { const w = met.has(chat) || chat.view.top !== null ? null : places.of(here), n = w || chat.view.top !== null ? null : newsOf(ends.all[here], chat); met.add(chat); return { want: w ?? (n && [n[0], 0] as [string, number]), news: n } })
  const s = useRef({ want, news, keys: [] as string[], pre: new Float64Array(64), n: 0, a: 0, b: 0, stick: chat.view.top === null && !want, vh: 600, top: chat.view.top ?? 0, adj: 0, busy: false, mine: -1, opened: 0, unfolded: 0, from: 0, most: 0, low: 0, lowAt: -1e9, jump: 0, held: false, sent: chat.mine.at(-1)?.key, way: new Glide(), pin: null as [string, string] | null, kept: null as HTMLElement | null, back: null as string | null }).current
  const h = chat.view.heights

  const sums = (from: number) => {
    if (s.pre.length <= all.length) { const p = new Float64Array(all.length * 2 + 64); p.set(s.pre); s.pre = p }
    for (let i = from; i < all.length; i++) s.pre[i + 1] = s.pre[i] + (h.get(all[i].key) ?? guess(all[i]))
    s.n = all.length
  }
  const end = () => s.pre[s.n]
  const find = (y: number) => { let a = 0, b = Math.max(0, s.n - 1); while (a < b) { const m = (a + b + 1) >> 1; if (s.pre[m] <= y) a = m; else b = m - 1 } return a }
  const range = () => {
    const a = find(s.top - OVER), b = Math.min(s.n, find(s.top + s.vh + OVER) + 1), ch = a !== s.a || b !== s.b
    s.a = a; s.b = b
    return ch
  }
  // Your own message always brings you to the end.
  const sent = chat.mine.at(-1)?.key
  if (sent && sent !== s.sent && !s.stick) { s.jump = Math.max(0, end() - s.vh - s.top); s.stick = true; s.busy = false; s.want = s.news = null }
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
    if (s.want) { const i = s.keys.indexOf(s.want[0]); if (i >= 0) { s.top = s.pre[i] + s.want[1]; s.back = s.want[0]; s.want = null } else if (!chat.more) { s.want = null; s.stick = true } }
    if (s.stick) s.top = Math.max(0, end() - s.vh)
    range()
  }
  const place = () => {
    const b = box.current!
    if (s.stick) s.top = Math.max(0, end() - s.vh)
    // Writing scrollTop ends a running scroll. So while somebody scrolls, the rows shift and scrollTop stays.
    s.adj = s.busy && !s.stick ? s.top - b.scrollTop : 0
    // A short chat starts at the top and stays there: your message keeps its place while the answer grows below it.
    // On whole pixels of the screen, as letters are, so that they stay sharp while the graphics card moves them (follow.ts).
    win.current!.style.transform = `translateY(${Math.round((s.pre[s.from] - s.adj) * devicePixelRatio) / devicePixelRatio}px)`
    const tall = Math.max(s.vh, end()) - s.adj
    size.current!.style.height = tall + 'px'; 
    if (tall - s.vh < s.most) { s.low = tall - s.vh; s.lowAt = performance.now() }
    s.most = tall - s.vh
    if (!s.adj && Math.abs(b.scrollTop - s.top) > 1) { b.scrollTop = s.top; s.mine = b.scrollTop }
  }
  // You left the chat at its end and more was said since: it opens where that begins, once the real heights are known.
  // When all of it fits in the view, the chat stands at its end as usual. Gives whether it moved.
  const land = () => {
    if (!s.news) return false
    const [key, saw] = s.news, i = s.keys.indexOf(key), y = Math.max(0, s.pre[i] + Math.min(saw, h.get(key) ?? 0) - KNOWN * scale())
    if (i >= 0 && Math.abs(y - s.top) > 1) { s.top = y; s.back = key; return true }
    s.news = null; s.stick = i < 0 || y >= end() - s.vh - 1
    return false
  }
  const measure = () => {
    // Back at your place it counts from the row it was kept with, until the real heights are known: with guesses another row can seem to be there.
    const was = s.back === null ? -1 : s.keys.indexOf(s.back), anchor = was >= 0 ? was : find(s.top), off = s.top - s.pre[anchor]
    let low = -1
    for (const el of win.current!.children as HTMLCollectionOf<HTMLElement>) {
      const i = +el.dataset.i!, r = all[i], whole = el.offsetHeight, part = el.getBoundingClientRect().height, x = Math.abs(part - whole) < 1 ? part : whole
      // With the part of a pixel: rounded, many rows together end too low.
      if (r && Math.abs((h.get(r.key) ?? -1) - x) > .01) { h.set(r.key, x); if (low < 0 || i < low) low = i }
    }
    if (low >= 0) { sums(low); if (!s.stick) s.top = s.pre[anchor] + off } else s.back = null
    const moved = low < 0 && land()
    place()
    return range() || moved
  }
  const marks = () => {
    // The message that the top of the view belongs to, unless the next one is already coming into view.
    let i = find(s.top + 70)
    while (i >= 0 && (i >= said.length || all[i]?.k !== 'me')) i--
    const r = i >= 0 && s.top > s.pre[i + 1] - 20 ? all[i] : null
    // With hardly any chat in view it would only be in the way. The room is that of the chat with the strip of Latest (40, style.css):
    // that strip makes `vh` lower, so by `vh` it would come and go without end, and the screen broke.
    const room = box.current!.parentElement!.clientHeight
    setOwn(room > 130 ? r?.key ?? null : null)
    // One place for both: the way down, or what waits there when none of it is in view.
    const fold = later[1]?.waits!.more, n = later.length + (fold && !fold.open ? fold.n : 0), hid = n > 0 && s.pre[said.length] + 60 > s.top + s.vh
    setFar(room <= 130 + 40 * scale() || s.stick ? '' : hid ? `${n} waiting` : end() - s.top - s.vh > 400 ? 'Latest' : '')
  }
  // Steps that fold away or appear would make the chat jump, so it glides to its new place.
  // What you fold yourself is moved by motion.ts, which keeps the line you pressed under your mouse. Both together would move it twice.
  const glide = () => { const you = s.opened !== s.unfolded; s.unfolded = s.opened; s.way.done(win.current!, all, s.a, s.b, (i) => ({ y: s.pre[i] - s.top, h: s.pre[i + 1] - s.pre[i] }), s.stick && !you, s.jump); s.jump = 0 }
  useLayoutEffect(() => {
    if (s.want) void chat.loadOlder()
    // What stands under the chat can have changed with it, such as the line about the work: one move, not two.
    s.vh = box.current!.clientHeight
    let more = measure()
    // Opened at the end: it goes on following when the end is still in view, or while the agent works and what you clicked stays in view.
    if (s.held) {
      s.held = false
      const past = end() - s.vh - s.top, f = document.activeElement, y = f && win.current!.contains(f) ? f.getBoundingClientRect().top - box.current!.getBoundingClientRect().top : -1
      if (past <= 1 || (busy(task) && y - past > 40)) { s.stick = true; place(); more = range() || more }
    }
    if (more) { again(); return }
    glide(); marks(); keep()
  })
  // What the keyboard brought into view stays there while rows above it are drawn and measured, or a line comes over the chat.
  // It lets go as soon as you scroll yourself.
  const keep = () => {
    const f = s.kept, b = box.current
    if (!f || !b || !f.isConnected || document.activeElement !== f) { s.kept = null; return }
    const r = f.getBoundingClientRect(), v = b.getBoundingClientRect()
    const d = r.top < v.top ? r.top - v.top : r.bottom > v.bottom ? Math.min(r.bottom - v.bottom, r.top - v.top) : 0
    if (Math.abs(d) > 1) to(s.top + d)
  }
  const latest = useRef({ measure, place, range, marks, glide, keep }); latest.current = { measure, place, range, marks, glide, keep }
  useLayoutEffect(() => {
    const b = box.current!
    s.vh = b.clientHeight
    const ro = new ResizeObserver(() => {
      s.vh = b.clientHeight
      if (latest.current.measure()) flushSync(again); else { latest.current.glide(); latest.current.marks(); latest.current.keep() }
    })
    ro.observe(b); ro.observe(win.current!)
    // At another text size this list goes, and by then the new size counts already.
    const drawn = scale()
    const save = () => {
      if (s.want) return
      const l = chat.rows.list, last = l.at(-1), mine = l.findLast((r) => r.k === 'me')
      ends.put(here, s.stick && last ? [nameOf(last), Math.round((h.get(last.key) ?? 0) / drawn), mine ? nameOf(mine) : null, lastEvent(chat)] : null)
      let at = find(s.top)
      // The name of a message that you sent since the start isn't known anymore after a restart, so the place counts from the row above it.
      while (at > 0 && /^(p\d|q)/.test(s.keys[at])) at--
      places.put(here, s.stick || !s.keys.length ? null : [s.keys[at], Math.round(s.top - s.pre[at])])
    }
    const settle = () => { save(); s.busy = false; if (s.adj) latest.current.place(); latest.current.marks(); latest.current.keep(); if (s.top < 2000) void chat.loadOlder() }
    const focus = (e: FocusEvent) => { const t = e.target as HTMLElement; s.kept = win.current!.contains(t) && t.matches(':focus-visible') ? t : null }
    const away = (e: Event) => { if (!(e instanceof KeyboardEvent) || ['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' '].includes(e.key)) s.kept = null }
    for (const k of ['wheel', 'pointerdown', 'touchmove', 'keydown'] as const) b.addEventListener(k, away, { passive: true })
    b.addEventListener('focusin', focus)
    const hand = hands(b)
    const on = () => {
      if (Math.abs(b.scrollTop - s.mine) < 1) { s.mine = -1; return }
      // The page was shorter for a moment, so the browser moved it, not you. Anything else is you, or a screen reader.
      if (s.stick && !hand.up() && performance.now() - s.lowAt < 150 && b.scrollTop >= s.low - 1) { latest.current.place(); return }
      s.busy = true; s.back = s.news = null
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
    return () => { hand.off(); s.way.stop(); ro.disconnect(); for (const k of ['wheel', 'pointerdown', 'touchmove', 'keydown'] as const) b.removeEventListener(k, away); b.removeEventListener('focusin', focus); b.removeEventListener('scroll', on); b.removeEventListener('scrollend', settle); removeEventListener('pagehide', save); save(); chat.view.top = s.stick ? null : s.top }
  }, [])
  const to = (y: number, stick = false) => { s.busy = false; s.back = s.news = null; s.jump = stick && !s.stick ? Math.max(0, end() - s.vh - s.top) : 0; s.stick = stick; s.top = Math.max(0, y); if (latest.current.range()) flushSync(again); latest.current.place(); latest.current.glide(); latest.current.marks() }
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
    spot.it = null; s.want = s.news = null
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
      if (e.key === 'PageUp' || e.key === 'PageDown' || e.key === 'End') s.kept = null
      const t = e.target as HTMLElement, f = t.closest?.<HTMLInputElement>('input,textarea')
      // In an empty message box there is no end of the text to go to.
      if (e.ctrlKey && e.key === 'End' && (!f || (f.closest('.box') && !f.value))) { e.preventDefault(); to(end(), true) }
      else if (e.key === 'PageUp' || e.key === 'PageDown') { e.preventDefault(); const y = s.top + (e.key === 'PageUp' ? -1 : 1) * (s.vh - 60); to(Math.min(y, end() - s.vh), y >= end() - s.vh) }
    }
    addEventListener('keydown', key); return () => removeEventListener('keydown', key)
  }, [])

  // Ctrl A means the whole chat, also the part that isn't drawn or not even read yet. So copying takes it from the data.
  const all2 = useRef(whole), rich = useRef<typeof import('./rich')>(null); all2.current = whole
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!active.current) return
      const t = e.target as HTMLElement, f = t.closest?.('input,textarea') as HTMLTextAreaElement | null
      if (e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'a' && !layerOpen() && (!f || (f.closest('.box') && !f.value)) && !t.closest?.('.panel')) {
        e.preventDefault(); getSelection()?.removeAllRanges(); setWhole(true); speak('The whole chat is selected'); void import('./rich').then((m) => { rich.current = m }, () => {})
        void (async () => { while (chat.more) { const n = chat.events.length; await chat.loadOlder(); if (chat.events.length === n) await new Promise((r) => setTimeout(r, 50)) } })()
      } else if (all2.current && !['Control', 'Shift', 'Alt'].includes(e.key) && !(e.ctrlKey && 'c' === e.key.toLowerCase())) { setWhole(false); if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation() } }
    }
    const copy = (e: ClipboardEvent) => {
      if (!all2.current || !active.current) return
      e.preventDefault()
      const who = agentName(task.agent), text = () => asText(chat.rows.list, who), done = () => say('The whole chat is copied')
      // Formatted too, for Word and mail. Not for a chat as long as a few books, which would stop the window for seconds.
      const html = (t: string) => { try { return t.length < 2e6 && rich.current?.chatHtml(chat.rows.list, who) } catch { return '' } }
      if (!chat.more) { const t = text(), h = html(t); e.clipboardData!.setData('text/plain', t); if (h) e.clipboardData!.setData('text/html', h); done() }
      else void (async () => { while (chat.more) await new Promise((r) => setTimeout(r, 50)); const t = text(), h = html(t); await (h ? rich.current!.put(t, h) : navigator.clipboard.writeText(t)).then(done, () => say('Couldn’t copy', { bad: true })) })()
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
        // Above where the selection starts, as a reader's eye is there. Below its end when the top of the view is too close.
        const rs = [...g.getRangeAt(0).getClientRects()].filter((x) => x.width), a = rs[0], z = rs.at(-1), v = box.current?.getBoundingClientRect(), k = scale(), w = 210 * k, h = 32 * k
        if (!a || !z || !v || z.bottom < v.top || a.top > v.bottom) return
        const up = a.top - h - 8 > v.top + 4, y = up ? a.top - h - 8 : Math.min(z.bottom + 8, v.bottom - h - 4)
        setPick({ x: Math.max(v.left + 8, Math.min(up ? a.left : z.left, v.right - w - 8)), y, text })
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
  // A message that waits and that you are changing stays drawn too, or your words would be gone with it.
  if (later.length && parts.at(-1)![1] < all.length && editingQueue(task.id)) parts.push([Math.max(parts.at(-1)![1], said.length), all.length])
  s.from = parts[0][0]
  // A stop is said by its card, so the lines about it at the end don't say it again.
  const quiet = task.state === 'stopped' && !chat.helper ? stopLines(said) : said.length
  for (const [n, [from, to]] of parts.entries()) { if (n) rows.push(<div key={'between ' + n} aria-hidden style={{ height: s.pre[from] - s.pre[parts[n - 1][1]] }} />); for (let i = from; i < to; i++) {
    const r = all[i]
    // What went wrong stands in the card below already, also when the agent said it itself just before.
    const twice = !chat.helper && r.k === 'line' && ((r.icon === 'note' && task.state === 'failed' && !!task.problem?.detail && i >= said.length - 3 && r.text.includes(task.problem.detail)) || (r.icon === 'fail' && i === said.length - 1 && task.state === 'failed') || (i >= quiet && i < said.length && task.state === 'stopped'))
    // Each answer begins with the agent's logo, quietly, beside its first line.
    const turn = i > 0 && all[i - 1].k === 'me' && r.k !== 'me'
    rows.push(<div key={r.key} data-i={i} className={cx('row', 'r-' + r.k, i > 0 && 'after-' + all[i - 1].k)}>{turn && !twice && <span className="turn-a" aria-hidden><AgentLogo a={task.agent} z={16} /></span>}{!twice && <RowView r={r} chat={chat} last={i === foot} openAt={openAt} opened={s.opened} />}</div>)
  } }
  return (
    <div className={cx('chat-mid', !!far && 'far')}>
      {msg?.k === 'me' && <button type="button" className="own" title={msg.text.slice(0, 400)} aria-description={chat.helper ? 'Goes to what it was asked' : 'Goes to your message'} onClick={() => { const i = s.keys.indexOf(msg.key); to(s.pre[i] - 20) }}><i>{chat.helper ? 'Asked' : 'You'}</i>{' '}<span dir="auto">{(quotesOf(msg.text, true).rest || msg.text).slice(0, 300)}</span>{' '}<small>{clock(msg.at)}</small><Icon n="arrow-up" z={16} /></button>}
      <div className={cx('scroll', whole && 'whole')} ref={box} tabIndex={-1} role="log" aria-label={chat.helper ? 'Chat of a subagent' : `Chat with ${agentName(task.agent)}`} aria-live="off" data-chat><div ref={size} className="size"><div ref={win} className="rows">{rows}</div></div></div>
      {pick && <div className="quote" role="toolbar" aria-label="Selected text" style={{ left: pick.x, top: pick.y }} onPointerDown={(e) => e.preventDefault()}>
        {act.quote && <B k="gho" icon="message-square" onClick={() => { act.quote!(pick.text); getSelection()?.removeAllRanges(); setPick(null); act.focus?.() }}>Ask about this</B>}
        <B k="gho" icon="copy" onClick={() => { copy(pick.text); getSelection()?.removeAllRanges(); setPick(null) }}>Copy</B></div>}
      {far && <B className="latest" icon="arrow-down" onClick={() => to(end(), true)}>{far}</B>}
    </div>
  )
}
