import { type KeyboardEvent as Key, type ReactNode, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import { createPortal } from 'react-dom'
import { finds } from './chat'
import { B, Icon } from './kit/kit'
import { plainText } from './md'
import { fold } from './nav'
import { called, pageLine } from './plain'
import { type Item, readRun, type Row } from './rows'
import { shown, shownName } from './shown'
import { type Chat, useTask } from './store'
import { chatShown } from './subagents-open'
import { Diff } from './diff'
import { act, scale, speak, useLayer, useUi } from './ui'

/// Find, in a chat and in Review. It looks through the data, because only what is in view is drawn. What is drawn gets its
/// marks from the browser (CSS highlights), so the text itself never changes.

/// `at`: how far down it is, from 0 to 1. `show` brings it into view, and `part` is what it stands in: there it's number `n`.
export type Hit = { key: string; at: number; n: number; show: () => void; part: () => Element | null | undefined }
/// Gives what it finds piece by piece, so that the first ones show while the rest is still being read.
export type Look = (q: string) => AsyncGenerator<Hit[]>

/// Where `q` stands in a text. Both without capitals and accents.
export const spots = (text: string, q: string) => { const out: number[] = []; for (let i = q ? text.indexOf(q) : -1; i >= 0; i = text.indexOf(q, i + q.length)) out.push(i); return out }

const BLOCK = 'p,li,h3,td,th,pre,blockquote,button,.bubble,.line-t,.note,.out-c,.info,.dl > span'
const LEAVE = '.num,.sg,.foot,.me-a,small,.line-r,.codebox-h,.comment,.chips,.over-bar,.more,.sect > header,.change,[data-drawn] :not(figcaption)'
/// The same words as they are drawn now. A word can go on over a coloured or bold part.
function ranges(root: Element, q: string): Range[] {
  const out: Range[] = [], w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
  let of: Element | null = null, nodes: Text[] = [], text = ''
  const end = () => {
    for (const i of spots(fold(text), q)) {
      const r = document.createRange(); let at = 0, from = false
      for (const n of nodes) {
        if (!from && i < at + n.length) { r.setStart(n, i - at); from = true }
        if (from && i + q.length <= at + n.length) { r.setEnd(n, i + q.length - at); out.push(r); break }
        at += n.length
      }
    }
    nodes = []; text = ''
  }
  for (let n = w.nextNode() as Text | null; n; n = w.nextNode() as Text | null) {
    const p = n.parentElement!
    if (p.closest(LEAVE)) continue
    const b = p.closest(BLOCK) ?? root
    if (b !== of) { end(); of = b }
    nodes.push(n); text += n.data
  }
  end()
  return out
}
const mark = (k: string, r: Range[]) => { if (r.length) CSS.highlights.set(k, new Highlight(...r)); else CSS.highlights.delete(k) }

/// Remembers what you looked for, also in another task.
let before = ''
/// Stands in the thing it looks through. `stamp` changes when the text did.
/// `live`: a chat whose text can grow while you look for something in it. Nothing listens to it before you do.
/// `mine`: it only opens from there, and Ctrl F outside of it goes on working as before.
export function Finding(p: { box: () => HTMLElement | null; look: Look; stamp?: string; live?: Chat; shut?: () => void; mine?: { find?: () => void } }) {
  const [open, setOpen] = useState(0)
  useLayoutEffect(() => { const f = () => setOpen((n) => n + 1); const on = p.mine ?? act; on.find = f; return () => { if (on.find === f) on.find = undefined } }, [])
  return open ? <Bar {...p} again={open} close={() => { setOpen(0); p.shut?.() }} /> : null
}
const still = () => () => {}
/// While an agent writes there is new text all the time, so it looks again twice a second at most.
function useText(chat?: Chat) {
  const v = useSyncExternalStore(chat?.signal.sub ?? still, () => chat?.signal.v ?? 0), [stamp, set] = useState(v)
  useEffect(() => { const i = setTimeout(() => set(v), 500); return () => clearTimeout(i) }, [v])
  return stamp
}
function Bar({ box, look, stamp, live, again, close }: { box: () => HTMLElement | null; look: Look; stamp?: string; live?: Chat; again: number; close: () => void }) {
  const input = useRef<HTMLInputElement>(null), [text, setText] = useState(() => { const s = getSelection()?.toString().trim() ?? ''; return s && s.length < 100 && !s.includes('\n') ? s : before })
  const [hits, setHits] = useState<Hit[]>([]), [at, setAt] = useState(-1), [busy, setBusy] = useState(false), q = fold(text.trim()) === '' ? '' : fold(text)
  const s = useRef({ hits: [] as Hit[], at: -1, q: '', from: 0, on: null as Hit | null, range: null as Range | null }).current, words = useText(live)
  useLayer(close, true, true)
  // The focus goes back to where you were.
  const back = useRef(document.activeElement as HTMLElement | null).current
  useEffect(() => { input.current!.focus(); input.current!.select() }, [again])
  useEffect(() => () => { mark('find', []); mark('find-on', []); if (document.activeElement === document.body || !document.activeElement) back?.focus?.({ preventScroll: true }) }, [])

  const paint = () => { const b = box(); if (!b || !s.q) { mark('find', []); mark('find-on', []); return } mark('find', ranges(b, s.q)); const p = s.on?.part(); s.range = p ? ranges(p, s.q)[s.on!.n] ?? null : null; mark('find-on', s.range ? [s.range] : []) }
  const go = (i: number) => {
    const h = s.hits[i]
    if (!h) return
    s.at = i; s.on = h; setAt(i); h.show()
    // What was folded or far away is only there after the window has drawn.
    let tries = 0
    const see = () => {
      if (s.on !== h) return
      paint()
      const b = box()
      if (!b) return
      if (!s.range) { if (++tries < 30) requestAnimationFrame(see); return }
      const r = s.range.getBoundingClientRect(), v = b.getBoundingClientRect()
      if (r.top < v.top + 90 || r.bottom > v.bottom - 30) b.scrollTop += r.top - v.top - v.height * 0.35
      // A long line of code scrolls sideways, and a long output by itself.
      for (let e = s.range.startContainer.parentElement; e && e !== b; e = e.parentElement) {
        const x = e.getBoundingClientRect(), y = s.range.getBoundingClientRect()
        if (e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).overflowX !== 'visible' && (y.right > x.right - 20 || y.left < x.left + 60)) e.scrollLeft += y.left - x.left - x.width * 0.4
        if (e.scrollHeight > e.clientHeight + 1 && getComputedStyle(e).overflowY !== 'visible' && (y.bottom > x.bottom || y.top < x.top)) e.scrollTop += y.top - x.top - x.height * 0.4
      }
    }
    requestAnimationFrame(see)
  }
  useEffect(() => {
    let on = true
    const same = s.q === q, keep = same ? s.on?.key : undefined
    if (!same) { const b = box(); s.from = s.range && b ? s.on!.at : b ? b.scrollTop / Math.max(1, b.scrollHeight) : 0 }
    s.q = q; before = text
    if (!q) { s.hits = []; s.on = null; s.at = -1; setHits([]); setAt(-1); setBusy(false); paint(); return }
    const run = async () => {
      const all: Hit[] = []; let shownAt = performance.now(), found = false
      // The first one from where you are. When there is none below, the last one above it.
      const start = (end: boolean) => {
        if (found) return
        const i = keep ? all.findIndex((h) => h.key === keep) : all.findIndex((h) => h.at >= s.from - 1e-9)
        if (i < 0 && !end) return
        found = true
        if (i >= 0 && keep) { s.at = i; s.on = all[i]; setAt(i); paint() } else if (all.length) go(i < 0 ? all.length - 1 : i); else { s.on = null; s.at = -1; setAt(-1); paint() }
      }
      setBusy(true)
      for await (const h of look(q)) {
        if (!on) return
        all.push(...h)
        if (performance.now() - shownAt > 60) { s.hits = all; setHits([...all]); start(false); shownAt = performance.now(); await new Promise((r) => setTimeout(r)); if (!on) return }
      }
      s.hits = all; setHits([...all]); setBusy(false); start(true)
      speak(all.length ? `${all.length} found` : 'Nothing found')
    }
    const t = setTimeout(() => void run(), same ? 0 : 60)
    return () => { on = false; clearTimeout(t) }
  }, [q, stamp, words])
  // Marks follow whatever gets drawn.
  useEffect(() => {
    const b = box()
    if (!b) return
    let frame = 0
    const soon = () => { frame ||= requestAnimationFrame(() => { frame = 0; paint() }) }, mo = new MutationObserver(soon)
    mo.observe(b, { childList: true, subtree: true, characterData: true })
    return () => { mo.disconnect(); cancelAnimationFrame(frame) }
  }, [])

  const step = (d: 1 | -1) => { const n = s.hits.length; if (n) go((s.at + d + n) % n) }
  const move = useRef(step); move.current = step
  useEffect(() => { const key = (e: KeyboardEvent) => { if (e.key === 'F3') { e.preventDefault(); e.stopPropagation(); move.current(e.shiftKey ? -1 : 1) } }; addEventListener('keydown', key, true); return () => removeEventListener('keydown', key, true) }, [])
  const key = (e: Key) => {
    if (e.nativeEvent.isComposing) return
    if (e.key === 'Enter' || e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); e.stopPropagation(); step((e.key === 'Enter' && e.shiftKey) || e.key === 'ArrowUp' ? -1 : 1) }
  }
  const says = !q ? '' : hits.length ? `${at + 1} of ${hits.length.toLocaleString('en')}${busy ? '…' : ''}` : busy ? 'Looking' : 'Nothing found'
  // So many that they would be one block: then one for every place you can tell apart.
  const ticks = [...new Set(hits.map((h) => Math.round(h.at * 400)))]
  return <>
    {ticks.length > 0 && <div className="ticks" aria-hidden>{ticks.map((t) => <i key={t} style={{ top: t / 4 + '%' }} />)}{hits[at] && <i className="on" style={{ top: hits[at].at * 100 + '%' }} />}</div>}
    <div className="finder" role="search"><Icon n="search" z={15} /><input ref={input} aria-label="Find" placeholder="Find" value={text} spellCheck={false} autoComplete="off" onChange={(e) => setText(e.target.value)} onKeyDown={key} />
      <small role="status">{says}</small><B k="gho" h={26} icon="arrow-up" lab="Previous, Shift Enter" off={!hits.length} onClick={() => step(-1)} /><B k="gho" h={26} icon="arrow-down" lab="Next, Enter" off={!hits.length} onClick={() => step(1)} /><B k="gho" h={26} icon="x" lab="Close, Esc" onClick={close} /></div>
  </>
}

// ---------- the chat

/// A text in a row: what it says, what it stands in, and what has to be open before you can see it.
/// `line`: in a diff, how far down the line is, counted in lines and gaps. Only what is in view of a diff is drawn.
type Piece = { text: string; part: (row: Element) => Element | null | undefined; open: string[]; skip?: number; line?: { y: [number, number]; box: (row: Element) => Element | null | undefined } }
const stepName = (it: Extract<Item, { k: 'step' }>) => {
  const { step: s, state } = it, f = s.kind === 'edit' ? s.file ?? s.title : null
  return f ? `${state === 'run' ? 'Writing ' : state === 'cut' ? 'Was writing ' : state === 'fail' ? 'Couldn’t change ' : state === 'not' ? 'Didn’t change ' : 'Changed '}${shownName(f)}` : s.kind === 'read' ? `${state === 'run' ? 'Reading ' : state === 'not' ? 'Didn’t read ' : 'Read '}${shownName(s.title)}` : s.kind === 'page' ? shownName(pageLine(s.title, state)) : s.why ?? shownName(called(s))
}
function piecesOf(r: Row): Piece[] {
  const in1 = (sel: string) => (row: Element) => row.querySelector(sel)
  switch (r.k) {
    case 'me': return [{ text: r.text, part: in1('.bubble'), open: [] }]
    case 'say': return [{ text: plainText(r.text), part: in1('.say'), open: [] }]
    case 'plan': return [{ text: `${r.title}\n${plainText(r.text)}`, part: in1('.say'), open: [] }]
    case 'line': return [{ text: `${r.soft} ${shown(r.text)}`, part: in1('.info'), open: [] }]
    case 'foot': case 'pics': return []
    case 'ready': return r.items.flatMap((it, k): Piece[] => {
      const of = (sel: string) => (row: Element) => row.querySelector('.ready-l')?.children[k]?.querySelector(sel), open = [r.key]
      return [{ text: shown(it.title), part: of('.line-t'), open }, ...(it.output ? [{ text: shown(it.output), part: of('.out pre'), open: [...open, 'x' + it.id] }] : [])]
    })
    case 'work': return r.items.flatMap((it, k): Piece[] => {
      const open = [r.run ? r.key + 'e' : r.key], of = (sel: string) => (row: Element) => { const b = row.querySelector(r.run ? '.work' : '.work-in'); return b?.children[k + (r.run ? b.children.length - r.items.length : 0)]?.querySelector(sel) }
      if (it.k === 'note') return [{ text: plainText(it.text), part: (row) => { const b = row.querySelector(r.run ? '.work' : '.work-in'); return b?.children[k + (r.run ? b.children.length - r.items.length : 0)] }, open }]
      if (it.k === 'think') return it.text ? [{ text: it.text, part: of('.note'), open: [...open, 'x' + it.id] }] : []
      if (it.k === 'helper') return [{ text: it.title, part: of('.line-t'), open }]
      // Files read one after the other are one line until that is opened.
      const g = readRun(r.items, k), name = { text: stepName(it), part: of('.line-t'), open: g >= 0 ? [...open, 'g' + r.items[g].id] : open }, cmd = it.step.kind === 'command' ? `$ ${shown(it.step.title)}\n` : ''
      // An edit shows its diff, line by line, the same way as it is drawn.
      if (it.step.diff && (!it.output || it.state === 'not')) {
        const d = new Diff(it.step.diff, it.step.file ?? it.step.title), out: Piece[] = [name]; let lines = 0, gaps = 0
        for (let i = 0; i < d.length; i++) {
          if (d.sign[i] === '@') { gaps++; continue }
          out.push({ text: d.text[i], part: of(`.dl[data-l="${i}"] > span`), open: [...open, 'x' + it.id], line: { y: [lines++, gaps], box: of('.out.diff') } })
        }
        return out
      }
      // A command without a reason has its name on the line already, so it isn't found twice.
      const told = it.step.why || called(it.step) !== it.step.title
      return it.output || (cmd && told) ? [name, { text: cmd + it.output, part: of('.out'), open: [...open, 'x' + it.id], skip: told ? 0 : cmd.length }] : [name]
    })
  }
}
const read = new WeakMap<Row, (Piece & { low: string })[]>()
const textsOf = (r: Row) => read.get(r) ?? (read.set(r, piecesOf(r).map((p) => ({ ...p, low: fold(p.text) }))), read.get(r)!)

/// Belongs once in the window. It puts itself in the chat that is open.
export function FindInChat({ id }: { id: string }) {
  const t = useTask(id); useUi()
  return t && !t.deleted ? <InChat key={chatShown(t).helper ?? t.chat} chat={chatShown(t)} /> : null
}
function InChat({ chat }: { chat: Chat }): ReactNode {
  // Not to every word of an answer: the bar does that once it is open.
  useSyncExternalStore(chat.signal.sub, () => chat.state)
  const [into, setInto] = useState<Element | null>(null), opened = useRef<[string, boolean | undefined][]>([])
  // The chat of a subagent can be read already before it's drawn, so then it looks again.
  useEffect(() => { let n = 0, next = 0; const look = () => { const el = document.querySelector('.col.on .chat-mid:not(.loading)') ?? document.querySelector('.chat-mid:not(.loading)'); if (el) setInto(el); else if (n++ < 120) next = requestAnimationFrame(look) }; look(); return () => cancelAnimationFrame(next) }, [chat.state])
  if (!into?.isConnected || chat.state !== 'ready') return null
  // Going on to another one folds what was opened for the last one. What you stop at stays open.
  const show = (row: string, keys: string[], line?: Piece['line']) => {
    const c = finds.chat
    if (!c) return
    const need = keys.filter((k) => chat.open.get(k) !== true), old = opened.current.filter(([k]) => !keys.includes(k))
    if (need.length || old.length) c.open(() => { for (const [k, was] of old) if (was === undefined) chat.open.delete(k); else chat.open.set(k, was); opened.current = opened.current.filter(([k]) => keys.includes(k)); for (const k of need) { opened.current.push([k, chat.open.get(k)]); chat.open.set(k, true) } })
    const i = chat.rows.list.findIndex((r) => r.key === row)
    if (i >= 0) requestAnimationFrame(() => finds.chat?.to(i))
    // The diff scrolls by itself, so it's brought to the line first. Then the line is drawn and Find can mark it.
    let tries = 0
    const reach = () => {
      const r = into.querySelector(`.row[data-i="${chat.rows.list.findIndex((x) => x.key === row)}"]`), o = r && line!.box(r), k = scale()
      if (!(o instanceof HTMLElement)) { if (++tries < 30) requestAnimationFrame(reach); return }
      // The same heights as Lines draws: 20 for a line and 28 for a gap.
      const y = line!.y[0] * 20 * k + line!.y[1] * 28 * k
      if (y < o.scrollTop || y > o.scrollTop + o.clientHeight - 24 * k) o.scrollTop = Math.max(0, y - o.clientHeight * 0.35)
    }
    if (line && i >= 0) requestAnimationFrame(reach)
  }
  const look: Look = async function* (q) {
    while (chat.more) { const n = chat.events.length; await chat.loadOlder(); if (chat.events.length === n) await new Promise((r) => setTimeout(r, 40)) }
    const list = chat.rows.list; let hits: Hit[] = []
    for (const [i, r] of list.entries()) {
      textsOf(r).forEach((p, k) => spots(p.low, q).forEach((y, n) => {
        if (y >= (p.skip ?? 0)) hits.push({ key: `${r.key} ${k} ${n}`, at: finds.chat?.at(i) ?? 0, n, show: () => show(r.key, p.open, p.line), part: () => { const row = into.querySelector(`.row[data-i="${chat.rows.list.findIndex((x) => x.key === r.key)}"]`); return row && p.part(row) } })
      }))
      if (i % 200 === 199) { yield hits; hits = [] }
    }
    yield hits
  }
  return createPortal(<Finding box={() => into.querySelector<HTMLElement>('[data-chat]')} look={look} live={chat} shut={() => { opened.current = [] }} />, into)
}
