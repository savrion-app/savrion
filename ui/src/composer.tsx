import { type ReactNode, Suspense, useEffect, useLayoutEffect, useReducer, useRef, useState } from 'react'
import { Chips, keepFile } from './files'
import { AgentLogo, B, cx, Dialog, Icon, Pick, Ring } from './kit/kit'
import { PlanetButton } from './kit/planet'
import { endOf, type Typed, typedAt } from './mention'
import { icons, menu as modeMenu, ModeMenu } from './mode'
import { part } from './part'
import type { Hold, Host, Sheet } from './prompt'
import { agentName, drop, elsewhere, keep, modelLabel, onMoment, settingName, shell, world } from './store'
import type { AgentInfo, AgentKind, Context, Effort, Setting, When } from './types'
import { act, justClosed, layerOpen, say, useCol } from './ui'
import { asAccount, type PickAccount } from './accounts'
import { other, sent, settle, wrote } from './undo'

export type Choice = { agent: AgentKind; model: string | null; effort: Effort | null; setting: Setting }
/// How long a turn usually takes at this effort, for this user. Only when the engine has enough turns of its own.
export const estimateOf = (a: AgentInfo | undefined, e: Effort | null) => { const m = a?.estimates?.find((x) => x.effort === e); return m ? `about ${Math.max(1, Math.round(m.ms / 60_000))} min` : null }
/// What to do before an agent can work. The same words wherever an agent isn't ready yet.
export const howToSetUp = (a: AgentInfo) => (a.acp?.trouble ? a.acp.trouble : a.found ? 'It’s installed. The first start can be slow, and Savrion asks again by itself.' : a.kind === 'fake' ? '' : `Install ${a.kind === 'claude' ? 'Claude Code' : agentName(a.kind)}, then check again.`)
/// The short form of the same.
export const notThere = (a: AgentInfo) => (a.acp && !a.acp.on ? 'Off' : a.acp?.trouble ? 'Doesn’t work yet' : a.version !== null ? 'Not signed in' : a.found ? 'Doesn’t answer yet' : 'Not installed')
export const isReady = (a: AgentInfo) => a.version !== null && a.signed_in !== false

/// The menu of the models, with the effort. Read right after the first screen.
type ModelMenuProps = { value: Choice; /** In a chat the agent stays the same. */ fixed: boolean; set: (c: Partial<Choice>) => void; close: () => void; /** Only where an account can be chosen. */ accounts?: PickAccount }
const modelMenu = part<ModelMenuProps>(() => import('./modelmenu').then((m) => m.ModelMenu)), Models = modelMenu
export const ModelMenu = (p: ModelMenuProps) => <Suspense fallback={null}><Models {...p} /></Suspense>

/// The lists behind `@`, `/` and the plus come in a file of their own, after the first screen.
let lists: typeof import('./prompt') | null = null
export const readLists = () => Promise.all([import('./prompt').then((m) => { lists = m }), modeMenu.read(), modelMenu.read()])

const chips = () => import('./chips')

type Props = {
  /// Whose files `@` finds, and in which copy.
  project?: string; task?: string
  /** Keep a missing project's id with the draft without asking it for files. */
  draftProject?: string
  id: string; label: string; hint: string; run: boolean; /** Stop is there, also when it doesn't work, such as while a question waits. */ halts?: boolean; value: Choice; fixed: boolean; set: (c: Partial<Choice>) => void
  /// Gives true when the text was taken. Otherwise it stays in the box. `late`: it's a message of its own, never the answer to the open question.
  /// `hold`: it waits for a time or for a limit.
  send: (text: string, files: string[], when: When, late: boolean, hold?: Hold | null) => Promise<boolean>
  accounts?: PickAccount
  stop?: () => void; context?: Context | null; lead?: ReactNode; above?: ReactNode; down?: boolean
  /// The part of the question that is open now. `free`: words can be its answer.
  asks?: { key: string; free: boolean } | null
  /// Enter in an empty box, for the answer that is selected.
  empty?: () => void; arrows?: (d: 1 | -1) => boolean; last?: () => string | undefined
}

/// What isn't sent yet. `born`: the question that was open when you began, because only then it can be the answer to it.
type Draft = { text: string; files: string[]; texts: Record<string, string>; born: string | null }
// In this page the box shows only the next draft. After a restart both are editable, never sent automatically.
const pending = new Map<string, { first: Draft; next: Draft }>()
// A paste may finish after switching chats. A restart check covers the entire window.
const savingFiles = new Map<Promise<void>, string>(), unsaved = new Set<string>()
// A page capture can keep saving after its tab or composer closes. Only its own chat needs to wait.
const pageNotes = new Map<string, Promise<boolean>>()
export function savePageNotes(id: string, add: () => Promise<boolean>) {
  if (pageNotes.has(id)) { say('Still saving the previous page notes'); return }
  pageNotes.set(id, add().catch(() => { say('Couldn’t add the page notes'); return false }).finally(() => pageNotes.delete(id)))
}
// A returning window owns the latest draft. Its saved copy includes any unconfirmed text.
export function takeBackDraft(id: string) { pending.delete(id) }
const draft = (id: string): Draft => { const k = 'draft:' + id; return pending.get(id)?.next ?? { text: keep.get(k, ''), files: keep.get(k + ':files', []), texts: keep.get(k + ':texts', {}), born: keep.get(k + ':born', null) } }
// A returning new-task draft has its own destination. The last choice for a fresh task can be different.
type Destination = Pick<Choice, 'agent' | 'model' | 'effort'> & { account: string; fake: boolean; project: string }
const destinationKey = 'draft:new:destination'
export function draftDestination() {
  // Switching screens can come before the delayed save or even the old box's unmount.
  // Send briefly clears the box even when a missing destination will put the draft right back.
  const d = pending.get('new')?.first ?? boxes.get('new')?.current() ?? draft('new')
  return d.text.trim() || d.files.length ? keep.get<Destination | null>(destinationKey, null) : null
}
const together = (a: Draft, b: Draft): Draft => ({ text: b.text ? joined(a.text, b.text) : a.text, files: [...new Set([...a.files, ...b.files])], texts: { ...a.texts, ...b.texts }, born: a.born })
function store(id: string, d: Draft) {
  const sending = pending.get(id)
  if (sending) { sending.next = d; d = together(sending.first, d) }
  const k = 'draft:' + id, texts = Object.fromEntries(Object.entries(d.texts).filter(([p]) => d.files.includes(p)))
  const kept = keep.set(k, d.text) && keep.set(k + ':files', d.files.length ? d.files : null) && keep.set(k + ':born', d.born)
  // Pasted text is already in its file. Keep a second copy for editing only if it fits.
  const ok = kept && (keep.set(k + ':texts', Object.keys(texts).length ? texts : null) || keep.set(k + ':texts', null))
  if (ok && id === 'new' && !d.text.trim() && !d.files.length) keep.set(destinationKey, null)
  if (ok) unsaved.delete(id); else unsaved.add(id)
  return ok
}
const sameDraft = (a: Draft, b: Draft) => a.text === b.text && a.born === b.born && JSON.stringify(a.files) === JSON.stringify(b.files)
const joined = (a: string, b: string) => (a.trim() ? `${a.trimEnd()}\n${b}` : b)

/// Puts text back in the box of the chat that is open, for editing a message that waits.
export const putText: { f: ((text: string, files: string[]) => void) | null } = { f: null }
/// The box of every chat on the screen.
const boxes = new Map<string, {
  current: () => Draft
  give: (text: string, files: string[], durable?: boolean) => boolean
  finish: (back?: Draft, waits?: Hold | null) => void
  attach: (path: string, asText?: string) => void
  flush: () => void
}>()
export function savingDraft() {
  for (const box of boxes.values()) box.flush()
  return savingFiles.size > 0 || pageNotes.size > 0 || unsaved.size > 0
}
// A paste can start while a page note is being saved, and vice versa. The box can also be remounted.
export async function saveBeforeMove(id: string) {
  for (;;) {
    boxes.get(id)?.flush()
    const note = pageNotes.get(id), files = [...savingFiles].filter(([, task]) => task === id).map(([file]) => file)
    if (!note && !files.length) {
      if (unsaved.has(id)) say('Couldn’t save the draft in this chat')
      return !unsaved.has(id)
    }
    const saved = await Promise.allSettled([note, ...files])
    if (saved.some((r) => r.status === 'rejected' || r.value === false)) return false
  }
}
/// Puts text in the box of any task, also when another chat is open.
export function giveBack(id: string, text: string, files: string[], durable = false) {
  const b = boxes.get(id); if (b) return b.give(text, files, durable)
  const d = draft(id); return store(id, { ...d, text: joined(d.text, text), files: [...new Set([...d.files, ...files])] })
}
// Every window hears it, and only the one with the chat puts it back.
onMoment.unsent = (task, text, files) => {
  if (elsewhere(task)) return false
  const saved = giveBack(task, text, files, true)
  say(saved ? 'Your message wasn’t read. It’s back in the box' : 'Your message wasn’t read. Savrion couldn’t save it in the box')
  return saved
}

/// On its own or first, these always stop an agent that works. A few more words belong to it, such as "stop editing".
const STOP = /^\s*(stop|cancel|wait|pause|halt|hold on)(?![\p{L}\p{N}_-])/iu
export const stops = (text: string): 'alone' | 'first' | null => (!STOP.test(text) ? null : text.trim().split(/\s+/).length <= 3 ? 'alone' : 'first')
/// Longer pasted texts become a chip, in lines or in signs: one line of a few MB would stop the window.
const LONG = 40, SIGNS = 20_000

export function Composer(p: Props) {
  const d = useRef<Draft>(null!), { on } = useCol(); d.current ??= draft(p.id)
  const [, again] = useReducer((n: number) => n + 1, 0), { text, files, texts, born } = d.current
  const [open, setOpen] = useState<'mode' | 'model' | Sheet | null>(null), [over, setOver] = useState(false), [full, setFull] = useState(false), [coming, setComing] = useState(0)
  const el = useRef<HTMLTextAreaElement>(null), timer = useRef(0), sending = useRef(false), stopped = useRef(0), adding = useRef(new Set<Promise<unknown>>()), toEnd = useRef(true), reads = useRef(new Set<Promise<unknown>>()), gone = useRef(false)
  const [menu, setMenu] = useState<Typed | null>(null), keys = useRef<((e: React.KeyboardEvent) => boolean) | null>(null), plus = useRef<number | null>(null), away = useRef(-1), warm = useRef(0)
  // A time that is over means nothing anymore.
  const holdKey = `draft:${p.id}:hold`
  const [hold, putHold] = useState<Hold | null>(() => { const h = keep.get<Hold | null>(holdKey, null); return pending.has(p.id) || h?.until && Date.parse(h.until) < Date.now() ? null : h }), setHold = (h: Hold | null) => { putHold(h); keep.set(holdKey, h) }
  useEffect(() => { if ((menu || open || hold) && !lists) void readLists().then(again, () => {}) }, [menu, open, hold])
  const save = () => { clearTimeout(timer.current); timer.current = 0; return store(p.id, d.current) }
  /// `typed`: the browser can undo it. `undone`: it is an undo itself.
  const put = (c: Partial<Draft>, how?: 'typed' | 'undone') => {
    const was = d.current, had = was.text.trim() !== '' || was.files.length > 0
    d.current = { ...was, ...c, born: c.born !== undefined ? c.born : had ? was.born : p.asks?.key ?? null }
    if (c.text !== undefined && how !== 'undone') wrote(p.id, was.text, c.text, how === 'typed')
    // Also while you go on typing, so that a crash of the page takes less than a word.
    timer.current ||= window.setTimeout(save, 400); again()
  }
  useEffect(() => { gone.current = false; settle(p.id); readAll(d.current.files); addEventListener('pagehide', save); return () => { gone.current = true; removeEventListener('pagehide', save); save() } }, [])
  const some = text.trim() !== '' || files.length > 0, early = some && !!p.asks && born !== p.asks.key

  /// Looks what a file is, and takes what an agent can use of it instead (chips.tsx). Enter waits for it.
  const read = (f: string, password?: string) => {
    const x = chips().then((m) => m.look(f, password).then((l) => { if (l && !gone.current && d.current.files.includes(f) && (l.give !== f || l.from !== f)) put({ files: m.put(d.current.files, f, l) }) })).catch(() => {}).finally(() => reads.current.delete(x))
    reads.current.add(x)
  }
  const readAll = (l: string[]) => { for (const f of l) if (!d.current.texts[f]) read(f) }
  const add = (more: string[]) => { if (!more.length) return; put({ files: [...new Set([...d.current.files, ...more])] }); readAll(more) }
  // Reading a paste or picking a file can finish after a switch to another chat and back.
  const attach = (path: string, asText?: string) => {
    if (gone.current) {
      const box = boxes.get(p.id)
      if (box) return box.attach(path, asText)
      const d = draft(p.id)
      if (asText) d.texts = { ...d.texts, [path]: asText }
      store(p.id, { ...d, files: [...new Set([...d.files, path])] })
      return
    }
    if (asText) put({ texts: { ...d.current.texts, [path]: asText } })
    add([path])
  }
  /// Enter waits for this box. A restart also waits for files in other boxes.
  const later = (f: Promise<string | null>, asText?: string) => {
    const x = f.then((path) => {
      if (path) attach(path, asText)
      else if (asText && gone.current) giveBack(p.id, asText, [])
      else if (asText) { toEnd.current = true; put({ text: joined(d.current.text, asText) }) }
    }).finally(() => { savingFiles.delete(x); adding.current.delete(x); setComing(adding.current.size) })
    savingFiles.set(x, p.id); adding.current.add(x); setComing(adding.current.size)
  }
  const bring = (b: Blob, name: string, asText?: string) => later(keepFile(b, name), asText)

  const send = async (when: When, answer = false) => {
    if (sending.current || pending.has(p.id) || (!some && !adding.current.size)) return
    const word = files.length || coming || hold ? null : stops(text)
    if (word && p.stop && (p.run || p.asks)) {
      if (word === 'alone') { put({ text: '' }); p.stop(); return }
      when = 'now'
    } else if (word && /^\W*\p{L}+( on)?\W*$/u.test(text)) { put({ text: '' }); say('Nothing is running'); return }
    sending.current = true
    if (adding.current.size + reads.current.size) {
      while (adding.current.size + reads.current.size) await Promise.all([...adding.current, ...reads.current])
      // It turned out to have a password, or it can't be read. You see that before it goes.
      if ((await chips()).needsYou(d.current.files)) { sending.current = false; return }
    }
    const was = d.current, waits = hold
    if (gone.current) { sending.current = false; return }
    if (!save()) { sending.current = false; say('Savrion couldn’t save this draft. Copy it somewhere safe before closing'); return }
    // The box is empty at once. If the engine says no, your words come back.
    put({ text: '', files: [], texts: {} }); sent(p.id); setFull(false); setOpen(null); setMenu(null); if (waits) putHold(null)
    const request = { first: was, next: d.current }
    pending.set(p.id, request)
    const ok = await p.send(was.text.trim(), was.files, waits ? 'when_done' : when, word === 'first' || (early && !answer) || !!waits, waits).catch(() => false)
    sending.current = false
    // A reply from before a window handoff can't clear its edits or settle a newer send.
    if (pending.get(p.id) !== request) return
    pending.delete(p.id)
    const box = boxes.get(p.id)
    if (box) box.finish(ok ? undefined : was, waits)
    else if (ok && !elsewhere(p.id) && sameDraft(draft(p.id), together(was, request.next))) {
      // Another window might have taken over the draft while this one waited.
      store(p.id, request.next)
      if (waits) keep.set(holdKey, null)
    }
  }
  const halts = p.run || !!p.halts
  const stop = () => { if (!p.stop || performance.now() - stopped.current < 600) return; stopped.current = performance.now(); p.stop() }

  const write = (t: string) => { toEnd.current = true; put({ text: t }); el.current?.focus() }
  /// As if you typed it, so that Ctrl Z takes it back.
  const swap = (a: number, b: number, t: string) => { const e = el.current; if (!e || (a === b && !t)) return; e.focus({ preventScroll: true }); e.setSelectionRange(a, b); if (!document.execCommand(t ? 'insertText' : 'delete', false, t)) write(e.value.slice(0, a) + t + e.value.slice(b)) }
  /// Looks whether a list belongs to what stands before the cursor. One you closed stays closed, until you begin a new one.
  const look = (t: string, at: number) => {
    const x = typedAt(t, at, plus.current), mine = x?.kind === '/' && plus.current !== null
    if (!x || !mine) plus.current = null
    if (!x || x.from !== away.current) away.current = -1
    setMenu(x && x.from !== away.current ? x : null)
  }
  /// Nothing fitted what you typed behind the plus, so those are words of your message.
  const listed = () => !!document.getElementById('pmt')
  /// Behind the plus you only typed to find something, so the message is as it was when you choose nothing.
  const shutMenu = () => { const m = menu, look = listed(); setMenu(null); if (!m) return; if (m.bare) { plus.current = null; if (look) swap(m.from, endOf(m), ''); away.current = typedAt(el.current!.value, m.from)?.from ?? -1; setMenu(null) } else away.current = m.from }
  const pick = () => void shell()?.pickFiles().then((f) => { add(f); el.current?.focus() })
  const plusMenu = () => {
    if (menu?.kind === '/' && listed()) return shutMenu()
    const e = el.current!, at = e.selectionEnd; e.focus({ preventScroll: true }); e.setSelectionRange(at, at)
    setOpen(null); away.current = -1; plus.current = at; setMenu(typedAt(e.value, at, at))
  }
  const host: Host = { project: p.project ?? null, task: p.task ?? null, value: p.value, run: p.run || !!p.asks, context: p.context, down: p.down, big: full, el, text, files, add, swap: (a, b, t) => { plus.current = null; setMenu(null); el.current?.focus({ preventScroll: true }); swap(a, b, t) }, set: p.set, open: setOpen, pick, hold, setHold, later, tell: (t) => void p.send(t, [], p.run || p.asks ? 'when_done' : 'now', true) }
  useLayoutEffect(() => {
    // Kept at once: going back in the chat puts another box here, which reads what is kept.
    const give = (t: string, f: string[], durable = false) => {
      const text = joined(d.current.text, t)
      if (durable && !store(p.id, { ...d.current, text, files: [...new Set([...d.current.files, ...f])] })) return false
      add(f); write(text); return save()
    }
    const finish = (back?: Draft, waits?: Hold | null) => {
      if (back) { toEnd.current = true; put(together(back, d.current)) }
      if (waits && !hold) setHold(back ? waits : null)
      save()
    }
    const box = { current: () => d.current, give, finish, attach, flush: () => { if (timer.current || unsaved.has(p.id)) save() } }
    boxes.set(p.id, box); return () => { if (boxes.get(p.id) === box) boxes.delete(p.id) }
  })
  useLayoutEffect(() => {
    if (toEnd.current && el.current) { toEnd.current = false; const e = el.current; e.setSelectionRange(e.value.length, e.value.length); e.scrollTop = e.scrollHeight }
    if (!on) return
    act.files = pick
    act.save = async () => { while (adding.current.size) await Promise.all(adding.current); save() }
    act.stop = halts ? stop : undefined
    act.mode = () => setOpen((o) => (o === 'mode' ? null : 'mode'))
    act.focus = () => el.current?.focus()
    // Above your own words, and several after each other, each with its own remark.
    act.quote = (t) => write(`${d.current.text.trim() ? d.current.text.trimEnd() + '\n\n' : ''}${t.trim().split('\n').map((l) => '> ' + l).join('\n')}\n\n`)
    act.attach = (t, name) => { void bring(new Blob([t], { type: 'text/plain' }), name, t); el.current?.focus() }
    putText.f = boxes.get(p.id)!.give
    return () => { act.files = act.save = act.stop = act.mode = act.focus = act.quote = act.attach = undefined; putText.f = null }
  })
  useEffect(() => {
    if (!on) return
    if (!layerOpen()) el.current?.focus({ preventScroll: true })
    const f = (f: string[] | null, o: boolean) => { setOver(o); if (f) { add(f); el.current?.focus() } }
    drop.f = f
    // What comes from another program instead of a folder has no path.
    const hang = (e: DragEvent) => {
      const some = e.dataTransfer?.types.includes('Files') ?? false
      if (e.type === 'drop') { setOver(false); if (some) { e.preventDefault(); for (const x of e.dataTransfer!.files) bring(x, x.name || 'picture.png'); el.current?.focus() } }
      else if (e.type === 'dragover') { if (some) { drop.at?.(e.clientX, e.clientY); setOver(true) } } else if (!e.relatedTarget) setOver(false)
    }
    for (const n of ['dragover', 'dragleave', 'drop'] as const) addEventListener(n, hang)
    return () => { setOver(false); if (drop.f === f) drop.f = undefined; for (const n of ['dragover', 'dragleave', 'drop'] as const) removeEventListener(n, hang) }
  }, [on])
  // When a menu or the larger box goes away, you can go on typing at once, where you were.
  const shut = useRef({ open, full, at: 0 })
  useEffect(() => {
    const was = shut.current, moved = was.full !== full
    if (moved || (was.open && !open)) { el.current?.focus({ preventScroll: true }); if (moved) el.current?.setSelectionRange(was.at, was.at) }
    shut.current = { ...was, open, full }
  }, [open, full])

  /// The browser undoes first, right after this key. When it had nothing, an earlier version comes back.
  const undid = useRef(false)
  const undo = (back: boolean) => {
    undid.current = false
    setTimeout(() => { if (undid.current || !el.current) return; const t = other(p.id, d.current.text, back); if (t !== null) { toEnd.current = true; put({ text: t }, 'undone') } })
  }
  const typed = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing) return
    const k = e.key.toLowerCase(); if (e.ctrlKey && !e.altKey && (k === 'z' || k === 'y')) { undo(k === 'z' && !e.shiftKey); return }
    if (menu && keys.current?.(e)) return
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault()
      if (!some && !adding.current.size) { if (!e.ctrlKey && !e.altKey && !e.repeat) p.empty?.(); return }
      void send(!p.run && !p.asks ? 'now' : e.ctrlKey ? 'now' : e.altKey ? 'when_done' : 'after_step')
    } else if ((e.key === 'ArrowUp' || e.key === 'ArrowDown') && !text && !e.altKey && !e.ctrlKey) {
      if (p.arrows?.(e.key === 'ArrowUp' ? -1 : 1)) e.preventDefault()
      else if (e.key === 'ArrowUp') { const l = p.last?.(); if (l) { e.preventDefault(); write(l) } }
    }
  }
  const pasted = (e: React.ClipboardEvent) => {
    const t = e.clipboardData.getData('text'), f = [...e.clipboardData.files]
    if (f.length && !t) { e.preventDefault(); for (const x of f) bring(x, x.name || 'picture.png') }
    else if (t.length > SIGNS || t.split('\n').length > LONG) { e.preventDefault(); bring(new Blob([t], { type: 'text/plain' }), 'pasted-text.txt', t) }
  }
  const back = (f: string) => { const t = d.current.texts[f]; put({ files: d.current.files.filter((x) => x !== f) }); write(joined(d.current.text, t)) }
  const long = text.length > 1500 || text.split('\n').length > 12
  const account = p.accounts?.of(p.value.agent), agent = account ? world.agents.find((a) => a.kind === p.value.agent) : undefined
  useLayoutEffect(() => {
    if (p.id !== 'new' || !some || !world.agents.length) return
    const { agent, model, effort } = p.value
    keep.set(destinationKey, { agent, model, effort, account: account ?? '', project: p.draftProject ?? p.project ?? '', fake: world.agents.some((a) => a.kind === 'fake') } satisfies Destination)
  }, [p.id, some, p.value.agent, p.value.model, p.value.effort, account, p.project, p.draftProject, world.agents.length])
  const model = modelLabel(p.value.agent, p.value.model, p.value.effort, agent && asAccount(agent, account)) || agentName(p.value.agent)
  const box = (
    <div className={cx('box', over && 'over')} onPointerDown={(e) => { if (e.target === e.currentTarget) { e.preventDefault(); el.current?.focus() } }}>
      <Chips files={files} texts={texts} coming={coming} remove={(f) => { put({ files: d.current.files.filter((x) => x !== f) }); el.current?.focus() }} back={back} open={read} />
      {early && <div className="box-n"><span>You began this before the question. Enter sends it after.</span>{p.asks!.free && <B k="gho" h={26} onClick={() => void send('after_step', true)}>Send it as the answer</B>}</div>}
      {hold && lists && <lists.Waits hold={hold} clear={() => { setHold(null); el.current?.focus() }} />}
      <textarea ref={el} data-first rows={1} dir="auto" value={text} aria-label={p.label} placeholder={over ? 'Let go to add the file' : p.hint} spellCheck={text.length < 5000} onChange={(e) => {
        const t = e.target.value, by = (e.nativeEvent as InputEvent).inputType?.startsWith('history'); if (by) undid.current = true; put({ text: t }, by ? 'undone' : 'typed'); if (open) setOpen(null); look(t, e.target.selectionStart)
        if (p.project && Date.now() - warm.current > 300_000) { warm.current = Date.now(); void readLists().then(() => lists!.warm(p.project!, p.task ?? null), () => {}) }
      }} onSelect={(e) => { if (menu && e.currentTarget.selectionStart === e.currentTarget.selectionEnd) look(e.currentTarget.value, e.currentTarget.selectionStart) }} onKeyDown={typed} onPaste={pasted} />
      {menu && lists && <lists.PromptMenu key={menu.kind} at={menu} host={host} keys={keys} shut={shutMenu} />}
      <div className="box-r">
        <span className={cx('drop', p.down && 'down')}>
          <B k="gho" icon="plus" lab="Files, commands and more" data-plus aria-haspopup="listbox" aria-expanded={menu?.kind === '/'} data-opens={open === 'hold' ? 'on' : undefined} onMouseDown={(e) => e.preventDefault()} onClick={plusMenu} />
          {open === 'hold' && lists && <lists.HoldMenu host={host} close={() => setOpen(null)} />}
        </span>
        {p.lead}
        <span className={cx('drop', p.down && 'down')}>
          <Pick lead={<AgentLogo a={p.value.agent} z={14} />} aria-haspopup="dialog" aria-expanded={open === 'model'} data-opens={open === 'model' ? 'on' : undefined} aria-label={`Model: ${model}`} onClick={() => setOpen(open === 'model' ? null : 'model')}>{model}</Pick>
          {/* It stays open for the effort, but typing and Enter already work in the box again. */}
          {open === 'model' && <ModelMenu value={p.value} fixed={p.fixed} accounts={p.accounts} set={(c) => { p.set(c); if (c.model) el.current?.focus() }} close={() => setOpen(null)} />}
        </span>
        <span className={cx('drop', p.down && 'down')}>
          <Pick lead={<Icon n={icons[p.value.setting]} z={14} />} aria-haspopup="menu" aria-expanded={open === 'mode'} data-opens={open === 'mode' ? 'on' : undefined} aria-label={`Setting: ${settingName[p.value.setting]}`} onClick={() => setOpen(open === 'mode' ? null : 'mode')}>{settingName[p.value.setting]}</Pick>
          {open === 'mode' && <ModeMenu value={p.value.setting} agent={p.value.agent === 'fake' ? 'the agent' : agentName(p.value.agent)} set={(setting) => p.set({ setting })} close={() => setOpen(null)} task={p.task} />}
        </span>
        <span className="gap" />
        {(long || full) && <B k="gho" icon="square-pen" lab={full ? 'Back to the small box, Esc' : 'Write in a larger box'} onClick={() => { shut.current.at = el.current?.selectionStart ?? text.length; setFull(!full) }} />}
        {p.context && <span className="drop"><Fullness c={p.context} open={open === 'memory'} press={() => setOpen(open === 'memory' ? null : 'memory')} />{open === 'memory' && lists && <lists.MemoryCard host={host} close={() => setOpen(null)} />}</span>}
        {halts && some && <button type="button" className="esc" title="Stop, Esc" onClick={stop}>Esc stops</button>}
        <PlanetButton run={p.run} halts={halts} full={some} quiet={!!p.asks} onClick={() => { if (some) void send(p.run || p.asks ? 'after_step' : 'now'); else if (halts) stop(); else el.current?.focus() }} />
      </div>
    </div>
  )
  return <>{p.above}{full ? <Dialog close={() => { shut.current.at = el.current?.selectionStart ?? 0; setFull(false) }} label={p.label} className="write">{box}</Dialog> : box}{open === 'saved' && lists && <lists.SavedPrompts close={() => setOpen(null)} />}</>
}
/// How full the memory of the chat is. The number only shows when it starts to matter.
const Fullness = ({ c, open, press }: { c: Context; open: boolean; press: () => void }) => {
  const n = Math.min(100, Math.round((c.used / Math.max(1, c.max)) * 100))
  const t = `${n}% of the chat’s memory is used. When it’s full, older messages are summed up`
  return <button type="button" className={cx('mem', n >= 85 && 'warn')} aria-haspopup="dialog" aria-expanded={open} data-opens={open ? 'on' : undefined} aria-label={t} title={t} onClick={press}><Ring p={n}>{n >= 60 ? `${n}%` : null}</Ring></button>
}
export const escStops = () => { if (!justClosed()) act.stop?.() }
