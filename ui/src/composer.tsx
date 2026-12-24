import { type ReactNode, Suspense, useEffect, useLayoutEffect, useReducer, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { destinationKey, loadSchedule, readSchedule, scheduledVersion, setAsideSchedule, writeSchedule } from './schedule-loader'
import { copiesSaved, keepConflict, keepDamaged, keepFollowUp, separate, settled } from './start-recovery'
import { type Helper, validHelper } from './helper-model'
import { Chips } from './files'
import { AgentLogo, B, cx, Dialog, Icon, Meter, Pick } from './kit/kit'
import { SendButton } from './kit/planet'
import { endOf, type Typed, typedAt } from './mention'
import { fitted, mic } from './mic'
import { icons, menu as modeMenu } from './mode'
import { part } from './part'
import type { Hold, Host, Sheet } from './prompt'
import { agentName, ask, draftFiles, drop, effortName, elsewhere, keep, modelLabel, modelShort, onMoment, settingName, shell, useSignal, world } from './store'
import type { AgentInfo, AgentKind, Context, Effort, Setting, When, WorksIn } from './types'
import { keyOf } from './theme'
import { act, justClosed, layerOpen, say, useCol } from './ui'
import { asAccount, type PickAccount } from './accounts'
import { settings } from './theme'
import { other, sent, settle, wrote } from './undo'
import { QuoteCards, quoted, quotesOf } from './quotes'

export type Choice = { agent: AgentKind; model: string | null; effort: Effort | null; setting: Setting }
/// How long a turn usually takes at this effort, for this user. Only when the engine has enough turns of its own.
export const estimateOf = (a: AgentInfo | undefined, e: Effort | null) => { const m = a?.estimates?.find((x) => x.effort === e); return m ? `about ${Math.max(1, Math.round(m.ms / 60_000))} min` : null }
/// What to do before an agent can work. The same words wherever an agent isn't ready yet.
export const howToSetUp = (a: AgentInfo) => (a.acp?.trouble ? a.acp.trouble : a.found ? 'It’s installed. The first start can be slow, and Savrion asks again by itself.' : a.kind === 'fake' ? '' : `Install ${a.old ? 'or update ' : ''}${a.kind === 'claude' ? 'Claude Code' : agentName(a.kind)}, then check again.`)
/// The short form of the same.
export const notThere = (a: AgentInfo) => (a.acp && !a.acp.on ? 'Off' : a.acp?.trouble ? 'Doesn’t work yet' : a.version !== null ? 'Not signed in' : a.found ? 'Doesn’t answer yet' : a.old ? 'Needs an update' : 'Not installed')
export const isReady = (a: AgentInfo) => a.version !== null && a.signed_in !== false
/// Missing from the list while the engine still looks for these two, so nothing says that it's gone. Missing afterwards: it's gone.
export const looking = (k: AgentKind, all: AgentInfo[]) => world.looking && (k === 'claude' || k === 'codex') && !all.some((a) => a.kind === k)

/// A second agent or model that gets the same message, in a task of its own. Only on the New task page.
export type Also = Pick<Choice, 'agent' | 'model' | 'effort'>
type Two = [Also | null, (a: Also | null) => void]
/// The menu of the models, with the effort. Read right after the first screen.
export type ModelMenuProps = { also?: Two; helpers?: [Helper | null, (h: Helper | null) => void]; value: Choice; /** Only in the composer: how much the agent may decide, as the last part of the menu, and which part shows first. */ mode?: { agent: string; task?: string; page: 'models' | 'mode' }; /** In a chat the agent stays the same. */ fixed: boolean; set: (c: Partial<Choice>) => void; close: () => void; /** Only where an account can be chosen. */ accounts?: PickAccount }
const modelMenu = part<ModelMenuProps>(() => import('./modelmenu').then((m) => m.ModelMenu)), Models = modelMenu
/// Pointing at the button already reads the menu, so it opens at once.
const warmMenu = () => { modelMenu.read().catch(() => {}) }
export const ModelMenu = (p: ModelMenuProps) => <Suspense fallback={null}><Models {...p} /></Suspense>

/// Speaking a message. Only read when somebody presses the microphone.
const SpeakBar = part(() => import('./dictationbar').then((m) => m.SpeakBar)), SpeakCard = part(() => import('./dictationbar').then((m) => m.SpeakCard))

/// The lists behind `@`, `/` and the plus come in a file of their own, after the first screen.
let lists: typeof import('./prompt') | null = null
export const readLists = () => Promise.all([Promise.all([import('./prompt'), loadSchedule()]).then(([m]) => { lists = m }), modeMenu.read(), modelMenu.read()])

const chips = () => import('./chips')

type Props = {
  /// Whose files `@` finds, and in which copy.
  project?: string; task?: string
  /** Keep a missing project's id with the draft without asking it for files. */
  draftProject?: string; draftWorks?: WorksIn; unavailable?: boolean
  /// The agent or its account isn't ready, but Send works all the same: the message becomes a chat that waits for it.
  unready?: boolean
  id: string; label: string; hint: string; run: boolean; /** Stop is there, also when it doesn't work, such as while a question waits. */ halts?: boolean; value: Choice; fixed: boolean; set: (c: Partial<Choice>) => void
  /// Gives true when the text was taken. Otherwise it stays in the box. `late`: it's a message of its own, never the answer to the open question.
  /// `hold`: it waits for a time or for a limit. 'unsure': a new task got no answer, because Savrion restarted; it may have started.
  send: (text: string, files: string[], when: When, late: boolean, hold?: Hold | null, helper?: string, send?: string) => Promise<boolean | 'unsure'>
  accounts?: PickAccount; also?: Two
  stop?: () => void; context?: Context | null; above?: ReactNode; down?: boolean
  /// One quiet line under the box: `lead` is the folder to work in, `under` what else belongs there (the branch, the usage).
  lead?: ReactNode; under?: ReactNode
  /// The part of the question that is open now. `free`: words can be its answer.
  asks?: { key: string; free: boolean; /** What you type is the answer to it. */ takes: boolean } | null
  /// What the agent thinks you say next: grey in the empty box, and yours with Tab or a click. `drop`: you typed something else.
  offer?: { text: string; drop: () => void } | null
  /// Enter in an empty box, for the answer that is selected.
  empty?: () => void; arrows?: (d: 1 | -1) => boolean; /** What you sent before, the newest is 1. */ last?: (n: number) => string | undefined
}

/// What isn't sent yet. `born`: the question that was open when you began, because only then it can be the answer to it.
export type Draft = { damaged?: ReturnType<typeof draftFiles>['damaged']; helper?: Helper; text: string; files: string[]; texts: Record<string, string>; born: string | null }
// In this page the box shows only the next draft. After a restart both are editable, never sent automatically.
// `send`: the ID of a new task's send. The engine keeps it on the task, and a recovery copy of it has it as its `id`.
type Pending = { first: Draft; next: Draft; scheduled?: string; starting?: boolean; origin?: Destination; at?: string; send?: string; separate?: boolean; atRisk?: () => boolean }
const pending = new Map<string, Pending>()
// The reply still blocks a second send, but a different draft owns its own box.
function composing(id: string) {
  const request = pending.get(id)
  return request?.scheduled && (request.separate || request.scheduled !== scheduledVersion()) ? undefined : request
}
// A paste may finish after switching chats. A restart check covers the entire window.
// A chat can close as an edit comes back. Keep failed writes in this window until a save succeeds.
const savingFiles = new Map<Promise<void | false>, string>(), unsaved = new Map<string, Draft | null>()
// A page capture can keep saving after its tab or composer closes. Only its own chat needs to wait.
const pageNotes = new Map<string, Promise<boolean>>()
// A second paste or page capture can fail and leave its wait list before a slower one finishes.
const moves = new Set<{ id: string; failed: boolean }>()
function failedSave(id: string) {
  for (const move of moves) if (move.id === id) move.failed = true
  return false as const
}
export function savePageNotes(id: string, add: () => Promise<boolean>) {
  if (pageNotes.has(id)) { say('Still saving the previous page notes'); return }
  pageNotes.set(id, add().catch(() => { say('Couldn’t add the page notes', { bad: true }); return false })
    .then(ok => ok || failedSave(id)).finally(() => pageNotes.delete(id)))
}
// A returning window owns the latest draft. Its saved copy includes any unconfirmed text.
export function takeBackDraft(id: string, fallback?: Record<string, string>) {
  pending.delete(id)
  if (!fallback) { unsaved.delete(id); return true }
  try {
    const read = (suffix: string, empty: string) => JSON.parse(fallback['draft:' + id + suffix] ?? empty)
    const text = read('', fallback['draft:' + id + ':follow'] ?? '""'), files = read(':files', '[]'), texts = read(':texts', '{}'), born = read(':born', 'null')
    if (typeof text !== 'string' || !Array.isArray(files) || files.some(f => typeof f !== 'string') ||
      !texts || typeof texts !== 'object' || Array.isArray(texts) || Object.values(texts).some(t => typeof t !== 'string') ||
      born !== null && typeof born !== 'string') return false
    unsaved.set(id, { text, files, texts, born })
    return true
  } catch { return false }
}
const draft = (id: string): Draft => { const k = 'draft:' + id; return composing(id)?.next ?? unsaved.get(id) ?? (id === 'new' ? readSchedule()?.draft : null) ?? { text: keep.get(k, '') || keep.get(k + ':follow', ''), ...draftFiles(k), texts: keep.get(k + ':texts', {}), born: keep.get(k + ':born', null) } }
// A returning new-task draft has its own destination. The last choice for a fresh task can be different.
type Destination = Pick<Choice, 'agent' | 'model' | 'effort'> & { setting?: Setting; account: string; fake: boolean; project: string; works?: WorksIn }
let unsavedDestination: Destination | null = null
// The previous message may still be on disk after a failed split. Its time
// belongs to that message, even if the reply arrives before our next retry.
let replacingSchedule: string | undefined
export function draftDestination() {
  // Switching screens can come before the delayed save or even the old box's unmount.
  // Send briefly clears the box even when a missing destination will put the draft right back.
  const sending = composing('new')
  const d = (!sending?.separate ? sending?.first : null) ?? boxes.get('new')?.current() ?? draft('new')
  return d.text.trim() || d.files.length ? unsavedDestination ?? keep.get<Destination | null>(destinationKey, null) : null
}
const together = (a: Draft, b: Draft): Draft => ({ text: b.text ? joined(a.text, b.text) : a.text, files: [...new Set([...a.files, ...b.files])], texts: { ...a.texts, ...b.texts }, born: a.born, helper: a.helper })
// Only one New task draft can still be the last durable copy of an accepted follow-up.
let retained: { id: string; changed: () => boolean } | undefined
function store(id: string, d: Draft, change?: Hold | null, durable = false, where?: Destination) {
  const sending = composing(id), previous = sending?.next
  if (sending?.scheduled) {
    // Clearing the editor for review must leave the approved snapshot alone.
    if (!d.text && !d.files.length && change === undefined) return true
    // Keep an unacknowledged message recoverable without mixing its time,
    // account or helper into the next request.
    sending.separate = true
    separate(sending.first, sending.send, sending.origin, sending.at)
    change ??= null
  }
  if (sending) {
    sending.next = d
    if (sending.starting && !sending.separate && (d.text || d.files.length)) {
      sending.separate = true
      separate(sending.first, sending.send, sending.origin, sending.at)
    }
    if (!sending.separate) {
      // An empty editor may already be showing a different account.
      if (sending.origin) where = sending.origin
      d = together(sending.first, d)
    }
  }
  const k = 'draft:' + id, texts = Object.fromEntries(Object.entries(d.texts).filter(([p]) => d.files.includes(p)))
  if (id === 'new') {
    // Keep an older draft paired with its account if either write fails.
    const target = where ?? unsavedDestination, some = d.text.trim() || d.files.length
    let saved = readSchedule()
    // A scheduled draft this version can't read would refuse every save. Keep its words as a copy and start clean.
    if (saved && !saved.draft && setAsideSchedule(keepDamaged)) saved = readSchedule()
    const timed = saved || change || scheduledVersion() !== null
    const old = keep.get<Destination | null>(destinationKey, null)
    const changed = target && some && JSON.stringify(target) !== JSON.stringify(old)
    if (replacingSchedule) change ??= null
    let ok = (!replacingSchedule || replacingSchedule === scheduledVersion()) &&
      copiesSaved() && (!changed || keep.set(destinationKey, target))
    if (ok) {
      ok = timed ? writeSchedule({ ...d, texts }, change === undefined ? saved?.hold ?? null : change) : writeDraft(k, d, texts, durable || !!changed)
      if (!ok && changed) keep.set(destinationKey, old)
    }
    if (ok) { retained = undefined; replacingSchedule = undefined }
    else if (sending?.scheduled) replacingSchedule = sending.scheduled
    unsavedDestination = ok ? null : target
    if (ok) unsaved.delete(id); else unsaved.set(id, d)
    if (ok && !some) keep.set(destinationKey, null)
    return ok
  }
  const ok = writeDraft(k, d, texts, durable)
  if (ok) retire(id)
  // Durable returns are retried by their sender. Retaining those here would duplicate the text.
  if (!ok && durable && sending && previous) sending.next = previous
  if (ok) unsaved.delete(id); else unsaved.set(id, durable ? unsaved.get(id) ?? null : d)
  return ok
}
function writeDraft(k: string, d: Draft, texts: Draft['texts'], rollback: boolean) {
  const prior = rollback ? [k, k + ':files', k + ':born', k + ':texts'].map(key => [key, keep.get(key, null)] as const) : []
  // Saving the destination on mount must not discard unreadable attachment entries.
  const unchanged = d.damaged?.files === d.files
  const files = d.damaged && !unchanged ? [...d.files, ...d.damaged.bad] : d.files
  const kept = keep.set(k, d.text) && (unchanged || keep.set(k + ':files', files.length ? files : null)) && keep.set(k + ':born', d.born)
  // Pasted text is already in its file. Keep a second copy for editing only if it fits.
  // A stale recovery copy could reappear when an empty draft is reopened.
  const ok = kept && (keep.set(k + ':texts', Object.keys(texts).length ? texts : null) || keep.set(k + ':texts', null))
    && (k === 'draft:new' || keep.set(k + ':follow', null))
  if (!ok) for (const [key, value] of prior) keep.set(key, value)
  return ok
}
const sameDraft = (a: Draft, b: Draft) => a.text === b.text && a.born === b.born && JSON.stringify(a.files) === JSON.stringify(b.files)
const joined = (a: string, b: string) => (a.trim() ? `${a.trimEnd()}\n${b}` : b)

function retire(id: string) {
  if (retained?.id !== id) return
  const { changed } = retained
  retained = undefined
  if (!changed() && !boxes.has('new') && !pending.has('new') && !unsaved.has('new')) {
    for (const suffix of ['', ':files', ':texts', ':born', ':destination']) keep.set('draft:new' + suffix, null)
  }
}
let follow: typeof import('./follow-start') | undefined
export function followStart() { return follow!.followStart() }

/// Puts text back in the box of the chat that is open, for editing a message that waits.
export const putText: { f: ((text: string, files: string[]) => void) | null } = { f: null }
/// The box of every chat on the screen.
const boxes = new Map<string, {
  current: () => Draft
  where: { current?: Destination }
  destination: { current: number }
  failedFiles: { current: number }
  give: (text: string, files: string[], durable?: boolean, message?: boolean) => boolean
  clear: () => void
  finish: (back?: Draft, waits?: Hold | null) => void
  attach: (path: string, asText?: string) => void
  flush: () => void
}>()
// A folder picker can return after editing the draft or changing accounts.
export function attachmentDestination() {
  const box = boxes.get('new')
  return box?.current().files.length ? box.where.current : undefined
}
// Search starts a separate message. Do not mix its text with an earlier account,
// attachment, unfinished paste or scheduled draft, even if the box looks empty.
export function fromSearch(text: string, active: boolean) {
  const box = boxes.get('new'), d = box?.current()
  if (pending.has('new') || unsaved.has('new') || d?.text || d?.files.length ||
    [...savingFiles.values()].includes('new') || pageNotes.has('new')) return 'busy'
  try {
    if (scheduledVersion() !== null || ['', ':files', ':texts', ':born', ':destination', ':hold'].some(s => localStorage.getItem('draft:new' + s) !== null)) return 'busy'
  } catch { return 'failed' }
  if (active) {
    if (!box?.where.current) return 'busy'
    if (box.give(text, [], true)) return 'ok'
    // The failed insertion left the editor empty and Search still owns these words.
    unsaved.delete('new')
    unsavedDestination = null
    return 'failed'
  }
  // An empty Overview box can still have a delayed save on unmount.
  box?.flush()
  return !unsaved.has('new') && keep.set('draft:new', text) ? 'ok' : 'failed'
}
export function savingDraft() {
  for (const box of boxes.values()) box.flush()
  return savingFiles.size > 0 || pageNotes.size > 0 || unsaved.size > 0 || !copiesSaved() || !!pending.get('new')?.atRisk?.()
}
// A paste can start while a page note is being saved, and vice versa. The box can also be remounted.
export async function saveBeforeMove(id: string) {
  const move = { id, failed: false }
  moves.add(move)
  try { return await flushBeforeMove(id) && !move.failed }
  finally { moves.delete(move) }
}
async function flushBeforeMove(id: string) {
  for (;;) {
    boxes.get(id)?.flush()
    const note = pageNotes.get(id), files = [...savingFiles].filter(([, task]) => task === id).map(([file]) => file)
    if (!note && !files.length) {
      if (unsaved.has(id)) say('Couldn’t save the draft in this chat', { bad: true })
      return !unsaved.has(id)
    }
    const saved = await Promise.allSettled([note, ...files])
    if (saved.some((r) => r.status === 'rejected' || r.value === false)) return false
  }
}
/// Puts text in the box of any task, also when another chat is open. `message`: it was a message, so it's never the answer to the
/// question that is open now.
export function giveBack(id: string, text: string, files: string[], durable = false, message = false) {
  const b = boxes.get(id); if (b) return b.give(text, files, durable, message)
  const d = draft(id); return store(id, { ...d, text: joined(d.text, text), files: [...new Set([...d.files, ...files])], born: message ? null : d.born }, undefined, durable)
}
// Every window hears it, and only the one with the chat puts it back.
onMoment.unsent = (task, text, files) => {
  if (elsewhere(task)) return false
  const saved = giveBack(task, text, files, true, true)
  say(saved ? 'Your message wasn’t read. It’s back in the box' : 'Your message wasn’t read. Savrion couldn’t save it in the box', { bad: true })
  return saved
}

/// These stop an agent that works. Only alone, with a few words that change nothing about them: "cancel button broken" and "wait for
/// the tests" are messages. `first`: a clear stop such as "Stop! Never touch the refund flow", which stops and is sent at once.
const STOP = /^\s*(?:please\s+)?(?:(?:stop|cancel|pause|halt)(?:\s+(?:stop|it|that|this|now|right now))*|(?:wait|hold on)(?:\s+(?:now|a (?:moment|second|sec|minute)))?)(?:,?\s+please)?\s*(?:[.!…]*\s*$|(?:!+|\.)\s+)/iu
/// "Stop deleting my files" and "wait, not that one" can't wait either. Taken wrongly it costs little: the message still goes, only sooner.
const NOW = /^\s*(?:(?:no|please),?\s+)?(?:(?:stop|halt|wait|hold on)\s*(?:,|[-–—]+\s)|stop\s+\p{L}+ing(?![\p{L}\p{N}_-]))/iu
export const stops = (text: string): 'alone' | 'first' | null => { const m = STOP.exec(text); return m ? (m[0].length === text.length ? 'alone' : 'first') : NOW.test(text) ? 'first' : null }
/// Longer pasted texts become a chip, in lines or in signs: one line of a few MB would stop the window.
const LONG = 40, SIGNS = 20_000

export function Composer(p: Props) {
  const d = useRef<Draft>(null!), { on } = useCol(); d.current ??= draft(p.id)
  const [, again] = useReducer((n: number) => n + 1, 0), { text, files, texts, born } = d.current
  // Quotes at the top of the draft stand as cards above the box; the box itself holds only your own words.
  const { quotes, head, rest } = quotesOf(text)
  // A letter can stand in the box before we hear of it, and a file that was just read can draw the box again right then. The older words would
  // write over it, and nobody would ever hear of that letter. So when our words are still the ones drawn last, and the box holds something we
  // haven't heard of, it stays. A pasted quote was heard of: it becomes a card and leaves the box.
  const el = useRef<HTMLTextAreaElement>(null), drawn = useRef(rest), heard = useRef<string | undefined>(undefined)
  const inBox = el.current && rest === drawn.current && el.current.value !== heard.current ? el.current.value : rest
  useLayoutEffect(() => { drawn.current = rest; if (inBox === rest) heard.current = el.current?.value })
  const [open, setOpen] = useState<'mode' | 'model' | Sheet | null>(null), [over, setOver] = useState(false), [full, setFull] = useState(false), [coming, setComing] = useState(0)
  const timer = useRef(0), sending = useRef(false), stopped = useRef(0), adding = useRef(new Set<Promise<unknown>>()), toEnd = useRef(true), reads = useRef(new Set<Promise<unknown>>()), gone = useRef(false)
  const [menu, setMenu] = useState<Typed | null>(null), keys = useRef<((e: React.KeyboardEvent) => boolean) | null>(null), plus = useRef<number | null>(null), away = useRef(-1), warm = useRef(0), woke = useRef(0)
  const newTask = p.id === 'new', holdKey = `draft:${p.id}:hold`
  const where = useRef<Destination | undefined>(undefined)
  // A review can outlive a change made by another window. Keep that window’s copy intact.
  const [saved] = useState(() => ({ version: newTask ? scheduledVersion() : null, draft: d.current }))
  const stale = () => newTask && saved.version !== scheduledVersion()
  const persist = (change?: Hold | null, leaving = false) => {
    if (stale()) {
      // The failed save may be the only copy of these edits. Release its
      // account together with the text, never onto the other window's draft.
      const dirty = unsaved.get(p.id) || replacingSchedule || !sameDraft(saved.draft, d.current)
      if (leaving || gone.current) {
        if (dirty) keepConflict(d.current)
        saved.draft = d.current
        unsaved.delete(p.id)
        unsavedDestination = null
        replacingSchedule = undefined
      } else {
        unsaved.set(p.id, dirty ? d.current : null)
        say('Another window changed this draft. Copy your words before leaving', { bad: true })
      }
      return false
    }
    const ok = store(p.id, d.current, change, false, where.current)
    if (ok) saved.draft = d.current
    if (newTask) saved.version = scheduledVersion()
    return ok
  }
  const [helper, setHelper] = useState<Helper | null>(() => newTask ? d.current.helper ?? null : null)
  const latestHelper = useRef(helper), destination = useRef(0), failedFiles = useRef(0)
  useLayoutEffect(() => { latestHelper.current = helper }, [helper])
  if (helper && world.ready && !validHelper(helper, p.value.agent, p.accounts?.of(p.value.agent) ?? '')) setHelper(null)
  const [hold, putHold] = useState<Hold | null>(() => composing(p.id) || (newTask && replacingSchedule) ? null : newTask ? readSchedule()?.hold ?? null : keep.get(holdKey, null))
  const setHold = (h: Hold | null) => {
    if (h && d.current.damaged) { say('Check your attachments first', { bad: true }); return }
    if (newTask ? !persist(h) : !keep.set(holdKey, h)) { say('Couldn’t save this time. Try again', { bad: true }); return }
    putHold(h)
  }
  useEffect(() => { if ((menu || open || hold) && !lists) void readLists().then(again, () => {}) }, [menu, open, hold])
  // Read before the first Enter. Read at Enter, the box was emptied only after it, and a letter typed in between could bring the old words back and lose the new ones.
  useEffect(() => { if (newTask && !follow) void import('./follow-start').then((m) => { follow = m }, () => {}) }, [])
  const save = () => { clearTimeout(timer.current); timer.current = 0; return persist() }
  /// `typed`: the browser can undo it. `undone`: it is an undo itself.
  const put = (c: Partial<Draft>, how?: 'typed' | 'undone') => {
    const was = d.current, had = was.text.trim() !== '' || was.files.length > 0
    d.current = { ...was, ...c, born: c.born !== undefined ? c.born : had ? was.born : p.asks?.key ?? null }
    if (c.text !== undefined && how !== 'undone') wrote(p.id, was.text, c.text, how === 'typed')
    // Also while you go on typing, so that a crash of the page takes less than a word.
    timer.current ||= window.setTimeout(save, 400); again()
  }
  useEffect(() => {
    gone.current = false; settle(p.id); readAll(d.current.files)
    const flush = () => {
      if (!timer.current && !unsaved.has(p.id)) return
      clearTimeout(timer.current); timer.current = 0; persist(undefined, true)
    }
    addEventListener('pagehide', flush)
    return () => { gone.current = true; removeEventListener('pagehide', flush); flush(); if (mic.at === p.id) mic.leave?.() }
  }, [])
  const some = text.trim() !== '' || files.length > 0, early = some && !!p.asks && born !== p.asks.key

  /// Looks what a file is, and takes what an agent can use of it instead (chips.tsx). Enter waits for it.
  const read = (f: string, password?: string) => {
    const x = chips().then((m) => m.look(f, password).then((l) => { if (l && !gone.current && d.current.files.includes(f) && (l.give !== f || l.from !== f)) put({ files: m.put(d.current.files, f, l) }) })).catch(() => {}).finally(() => reads.current.delete(x))
    reads.current.add(x)
  }
  const readAll = (l: string[]) => { for (const f of l) if (!d.current.texts[f]) read(f) }
  const add = (more: string[]) => { if (!more.length) return; put({ files: [...new Set([...d.current.files, ...more])] }); readAll(more) }
  // Picking up the same draft after navigation also means waiting for its unfinished pastes.
  useLayoutEffect(() => {
    for (const [file, id] of savingFiles) if (id === p.id) {
      adding.current.add(file)
      setComing(adding.current.size)
      void file.then(done, done)
      function done() { adding.current.delete(file); setComing(adding.current.size) }
    }
  }, [])
  // Reading a paste or picking a file can finish after a switch to another chat and back.
  const attach = (path: string, asText?: string) => {
    if (gone.current) {
      const box = boxes.get(p.id)
      if (box) return box.attach(path, asText)
      const d = draft(p.id)
      if (asText) d.texts = { ...d.texts, [path]: asText }
      store(p.id, { ...d, files: [...new Set([...d.files, path])] }, undefined, false, newTask ? draftDestination() ?? where.current : undefined)
      return
    }
    if (asText) put({ texts: { ...d.current.texts, [path]: asText } })
    add([path])
  }
  /// Enter waits for this box. A restart also waits for files in other boxes.
  const later = (f: Promise<string | null>, asText?: string) => {
    const origin = where.current
    const x = f.catch(() => { say('Couldn’t read this file. Try adding it again', { bad: true }); return null }).then((path) => {
      // Enter can be waiting in a remounted box, or on an earlier, slower paste.
      // Remember failures even after the failed promise leaves the wait list.
      if (!path && !asText) {
        const box = boxes.get(p.id)
        if (box) box.failedFiles.current++
        return failedSave(p.id)
      }
      // Enter can come after the folder/account switch but before the file arrives.
      // The late file still belongs to the destination selected when it was pasted.
      if (newTask && (path || asText)) {
        const box = boxes.get(p.id), target = box ? box.where.current : draftDestination() ?? where.current
        if (!origin || !target || origin.project !== target.project || origin.account !== target.account || origin.agent !== target.agent || origin.fake !== target.fake) {
          if (box) box.destination.current++
          const project = origin?.project ? world.projects.get(origin.project)?.name : 'No folder'
          const account = world.agents.find(a => a.kind === origin?.agent)?.accounts?.find(a => a.id === origin?.account)?.name
          keepFollowUp(asText ?? '', path, origin ? [project, agentName(origin.agent), account].filter(Boolean).join(' · ') : 'Earlier draft')
          return
        }
      }
      if (path) attach(path, asText)
      else if (asText && gone.current) giveBack(p.id, asText, [])
      else if (asText) { toEnd.current = true; put({ text: joined(d.current.text, asText) }) }
    }).finally(() => { savingFiles.delete(x); adding.current.delete(x); setComing(adding.current.size) })
    savingFiles.set(x, p.id); adding.current.add(x); setComing(adding.current.size)
  }
  const bring = (b: Blob, name: string, asText?: string) => later(chips().then(m => m.keepFile(b, name)), asText)

  // A file can finish saving before the next render replaces its progress chip.
  const hasInput = () => adding.current.size || d.current.files.length || d.current.text.trim()
  const send = async (when: When, answer = false) => {
    if (d.current.damaged) { say('Check your attachments first', { bad: true }); return }
    if (sending.current || pending.has(p.id) || !hasInput()) return
    // Nothing can go there now. The screen says why at once, and the draft stays as it is: no send waits in between
    // that would swallow the next Enter or close a menu opened to choose again.
    if (p.unavailable) { void p.send(d.current.text.trim(), d.current.files, when, false, hold, helper?.id); return }
    const target = destination.current, failures = failedFiles.current
    const word = d.current.files.length || adding.current.size || hold ? null : stops(d.current.text)
    if (word && p.stop && (p.run || p.asks)) {
      if (word === 'alone') { put({ text: '' }); p.stop(); return }
      when = 'now'
    } else if (word === 'alone') { put({ text: '' }); say('Nothing is running'); return }
    sending.current = true
    const late = (newTask && !follow) || adding.current.size + reads.current.size > 0
    if (newTask && !follow) {
      try { follow = await import('./follow-start') }
      catch { sending.current = false; say('Couldn’t open the message editor. Try again', { bad: true }); return }
      // A file that arrives meanwhile changes the draft. Enter still sends what stands there then, as it does after waiting for files below.
      if (gone.current) { sending.current = false; return }
    }
    if (adding.current.size + reads.current.size) {
      while (adding.current.size + reads.current.size) await Promise.all([...adding.current, ...reads.current])
      // It turned out to have a password, or it can't be read. You see that before it goes.
      if ((await chips()).needsYou(d.current.files)) { sending.current = false; return }
    }
    const was = d.current, waits = hold
    if (gone.current || !hasInput()) { sending.current = false; return }
    if (failures !== failedFiles.current) {
      sending.current = false; say('A file couldn’t be added. Check your message before sending again', { bad: true }); return
    }
    if (helper !== latestHelper.current || (helper && !validHelper(helper, p.value.agent, p.accounts?.of(p.value.agent) ?? ''))) {
      sending.current = false; say('Check the subagent model before sending', { bad: true }); return
    }
    if (target !== destination.current) {
      sending.current = false; say('Check the destination and settings before sending', { bad: true }); return
    }
    if (waits && !waits.limit && !(Date.parse(waits.until ?? '') > Date.now())) { sending.current = false; say('Choose a new time or select Don’t wait'); return }
    if (newTask && readSchedule()?.hold?.until !== waits?.until) { sending.current = false; say('The time changed in another window. Check your draft', { bad: true }); return }
    if (!save()) { sending.current = false; say('Savrion couldn’t save this draft. Copy it somewhere safe before closing', { bad: true }); return }
    // The box is empty at once. If the engine says no, your words come back.
    let request!: Pending, answered!: ReturnType<typeof p.send>
    const go = () => {
      put({ text: '', files: [], texts: {}, damaged: undefined }); sent(p.id); setFull(false); setOpen(null); setMenu(null); if (waits) putHold(null)
      // Overview and New task share this draft, even while the first send is pending.
      request = { first: was, next: d.current, scheduled: saved.version ?? undefined,
        starting: newTask && saved.version === null, origin: newTask ? where.current : undefined, at: new Date().toISOString(), send: newTask ? crypto.randomUUID() : undefined }
      pending.set(p.id, request)
      answered = p.send(was.text.trim(), was.files, waits ? 'when_done' : when, word === 'first' || (early && !answer) || !!waits, waits, helper?.id, request.send)
    }
    // After a wait the empty box and the screen that follows are drawn at once, as at a press: a letter typed in between would stay behind as
    // another draft, and the words after it would get lost.
    if (late) flushSync(go); else go()
    const got = await answered.catch(() => false)
    const ok = got === true, heard = got !== 'unsure'
    sending.current = false
    // A reply from before a window handoff can't clear its edits or settle a newer send.
    if (pending.get(p.id) !== request) return
    pending.delete(p.id)
    if (request.separate) { settled(ok, heard); return }
    if (!heard) {
      // No answer, because Savrion restarted: the task may have started. Kept aside as after a crash, so that it can't start twice.
      separate(request.first, request.send, request.origin, request.at); settled(false, false)
      // Its words are in the copy now. The box keeps only what was typed since, also when it isn't on screen.
      const box = boxes.get(p.id)
      if (box) box.finish(undefined, waits)
      else if (!stale() && !elsewhere(p.id) && sameDraft(draft(p.id), together(request.first, request.next))) store(p.id, request.next, null)
      return
    }
    // A remount may already have read the replacement and its new account.
    if (request.scheduled && request.scheduled !== scheduledVersion()) {
      // Restore only the editor that asked for approval. Its stale save guard protects the newer disk copy.
      if (!ok && boxes.get(p.id)?.where === where && !hasInput() &&
          JSON.stringify(request.origin) === JSON.stringify(where.current)) {
        put(request.first)
        putHold(waits)
        save()
      } else if (!ok && !sameDraft(draft(p.id), request.first)) { separate(request.first, request.send, request.origin, request.at); settled(false) }
      return
    }
    const box = boxes.get(p.id)
    if (box && !ok && request.starting && !request.scheduled &&
        JSON.stringify(request.origin) !== JSON.stringify(box.where.current)) {
      // The destination changed before a second draft was typed or saved.
      separate(request.first, request.send, request.origin, request.at)
      settled(false)
      if (sameDraft(draft(p.id), request.first)) box.finish()
      return
    }
    if (box) box.finish(ok ? undefined : request.first, waits)
    else if (ok && !stale() && !elsewhere(p.id) && sameDraft(draft(p.id), together(request.first, request.next))) {
      // Another window might have taken over the draft while this one waited.
      store(p.id, request.next, null)
      if (waits && !newTask) keep.set(holdKey, null)
    }
  }
  /// When a message goes that you send while the agent works, as you chose in Settings. Only an answer to its question never
  /// waits: not what you began before it asked.
  const lined = (swap = false): When => ((!(p.asks?.takes && !early) && settings.enter === 'done') !== swap ? 'when_done' : 'after_step')
  const halts = p.run || !!p.halts
  const stop = () => { if (!p.stop || performance.now() - stopped.current < 600) return; stopped.current = performance.now(); p.stop() }

  const write = (t: string) => { toEnd.current = true; put({ text: t }); el.current?.focus() }
  /// As if you typed it, so that Ctrl Z takes it back.
  const swap = (a: number, b: number, t: string) => { const e = el.current; if (!e || (a === b && !t)) return; e.focus({ preventScroll: true }); e.setSelectionRange(a, b); if (!document.execCommand(t ? 'insertText' : 'delete', false, t)) write(quotesOf(d.current.text).head + e.value.slice(0, a) + t + e.value.slice(b)) }
  // What was spoken comes where the cursor is now, and Ctrl Z takes it back. After you left this chat it goes to its draft.
  useSignal(mic.s)
  const spoken = useRef((_: string) => {}), spoke = mic.at === p.id ? mic.is : null
  spoken.current = (t) => {
    const e = el.current
    if (gone.current || !e) { giveBack(p.id, t, []); say('Your words are in the message box of the chat you left'); return }
    const { value: v, selectionStart: a, selectionEnd: b } = e, words = fitted(v.slice(0, a), t, v.slice(b)), now = document.activeElement
    // You type somewhere else by now: the words still come here, and the cursor stays there.
    if (now && now !== document.body && now !== e && !now.closest('.dct')) { e.setRangeText(words, a, b, 'end'); return put({ text: quotesOf(d.current.text).head + e.value }) }
    swap(a, b, words)
  }
  const listen = (key?: boolean) => mic.press?.(p.id, (t) => spoken.current(t), key)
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
  const host: Host = { newTask, project: p.project ?? null, task: p.task ?? null, value: p.value, run: p.run || !!p.asks, context: p.context, down: p.down, big: full, el, text: rest, files, add, swap: (a, b, t) => { plus.current = null; setMenu(null); el.current?.focus({ preventScroll: true }); swap(a, b, t) }, set: p.set, open: setOpen, pick, hold, setHold, later, tell: (t) => void p.send(t, [], p.run || p.asks ? 'when_done' : 'now', true) }
  useLayoutEffect(() => {
    // Kept at once: going back in the chat puts another box here, which reads what is kept.
    const give = (t: string, f: string[], durable = false, message = false) => {
      const text = joined(d.current.text, t)
      if (durable && !store(p.id, { ...d.current, ...(message && { born: null }), text, files: [...new Set([...d.current.files, ...f])] }, undefined, true, where.current)) return false
      add(f); write(text); if (message) put({ born: null }); return durable || save()
    }
    const finish = (back?: Draft, waits?: Hold | null) => {
      if (back) { toEnd.current = true; put(together(back, d.current)) }
      if (newTask && (waits || readSchedule())) {
        setHold(back ? waits ?? null : null)
        if (!back && !d.current.text && !d.current.files.length) { d.current = draft(p.id); again() }
      } else if (waits && !hold) setHold(back ? waits : null)
      save()
    }
    const box = { current: () => d.current, where, destination, failedFiles, give, clear: () => { put({ text: '', files: [], born: null }); save() }, finish, attach, flush: () => { if (timer.current || unsaved.has(p.id)) save() } }
    boxes.set(p.id, box); return () => { if (boxes.get(p.id) === box) boxes.delete(p.id) }
  })
  useLayoutEffect(() => {
    if (toEnd.current && el.current) { toEnd.current = false; const e = el.current; e.setSelectionRange(e.value.length, e.value.length); e.scrollTop = e.scrollHeight }
    if (!on) return
    act.files = pick
    act.save = async () => { while (adding.current.size) await Promise.all(adding.current); save() }
    act.stop = halts ? stop : undefined
    act.mode = () => setOpen((o) => (o === 'mode' ? null : 'mode'))
    act.speak = mic.can ? () => listen(true) : undefined
    act.focus = () => el.current?.focus()
    act.send = () => void send('now')
    // Above your own words, and several after each other, each with its own remark.
    act.quote = (t) => { const q = quotesOf(d.current.text); write(q.head + quoted(t) + q.rest) }
    act.attach = (t, name) => { void bring(new Blob([t], { type: 'text/plain' }), name, t); el.current?.focus() }
    putText.f = boxes.get(p.id)!.give
    return () => { act.files = act.save = act.stop = act.mode = act.speak = act.focus = act.send = act.quote = act.attach = undefined; putText.f = null }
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
  /// How far back you are in what you sent, and what stood there. Once you change it, it's a draft like any other.
  const past = useRef({ n: 0, text: '' }).current
  const undo = (back: boolean) => {
    undid.current = false
    setTimeout(() => { if (undid.current || !el.current) return; const t = other(p.id, d.current.text, back); if (t !== null) { toEnd.current = true; put({ text: t }, 'undone') } })
  }
  const offer = p.offer && !text && !files.length && !coming && !hold && !over && !menu ? p.offer : null
  const take = () => { if (offer) { offer.drop(); write(offer.text) } }
  const typed = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing) return
    if (offer && e.key === 'Tab' && !e.shiftKey && !e.ctrlKey && !e.altKey) { e.preventDefault(); take(); return }
    const k = e.key.toLowerCase(); if (e.ctrlKey && !e.altKey && (k === 'z' || k === 'y')) { undo(k === 'z' && !e.shiftKey); return }
    if (menu && keys.current?.(e)) return
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault()
      // While it listens, Enter is Stop. The words come first, and then you decide to send them.
      if (spoke === 'busy') { if (!e.repeat) listen(); return }
      if (!hasInput()) { if (!e.ctrlKey && !e.altKey && !e.repeat) p.empty?.(); return }
      void send(!p.run && !p.asks ? 'now' : e.ctrlKey ? 'now' : lined(e.altKey))
    } else if ((e.key === 'ArrowUp' || e.key === 'ArrowDown') && !e.altKey && !e.ctrlKey && !e.shiftKey) {
      const d = e.key === 'ArrowUp' ? 1 : -1, { value: v, selectionStart: at } = e.currentTarget
      if (text !== past.text) past.n = 0
      // With words of your own, or the cursor inside older ones, the arrows only move the cursor.
      if (text && (!past.n || at % v.length)) return
      const n = past.n + d, l = n > 0 ? p.last?.(n) : ''
      if (!past.n && p.arrows?.(d < 0 ? 1 : -1)) e.preventDefault()
      else if (n >= 0 && l !== undefined) { e.preventDefault(); past.n = n; write(past.text = l); if (l) put({ born: null }) }
    }
  }
  const pasted = (e: React.ClipboardEvent) => {
    const t = e.clipboardData.getData('text'), f = [...e.clipboardData.files]
    if (f.length && !t) { e.preventDefault(); for (const x of f) bring(x, x.name || 'picture.png') }
    else if (t.length > SIGNS || t.split('\n').length > LONG) { e.preventDefault(); bring(new Blob([t], { type: 'text/plain' }), 'pasted-text.txt', t) }
  }
  const back = (f: string) => { const t = d.current.texts[f]; put({ files: d.current.files.filter((x) => x !== f) }); write(joined(d.current.text, t)) }
  /// Takes one quote away. Your own words stay as they are.
  const unquote = (i: number) => { const q = quotesOf(d.current.text); put({ text: q.quotes.filter((_, n) => n !== i).map(quoted).join('') + q.rest }); el.current?.focus() }
  const long = text.length > 1500 || text.split('\n').length > 12
  const account = p.accounts?.of(p.value.agent), agent = account ? world.agents.find((a) => a.kind === p.value.agent) : undefined
  // File reads can outlive the choice that was on screen when Enter was pressed.
  useLayoutEffect(() => { destination.current++ }, [p.id, p.value.agent, p.value.model, p.value.effort, p.value.setting, account, p.project, p.draftProject, p.draftWorks, p.unavailable, hold])
  // Signed out while a file was still being added: the send that waits for it was meant for an account that worked, so it stops.
  // Not the other way round: a message sent before the sign-in goes once both are there.
  useLayoutEffect(() => { if (p.unready) destination.current++ }, [p.unready])
  useLayoutEffect(() => {
    if (p.id !== 'new' || !world.agents.length || stale()) return
    const { agent, model, effort, setting } = p.value
    where.current = { agent, model, effort, setting, account: account ?? '', project: p.draftProject ?? p.project ?? '', works: p.draftWorks, fake: world.agents.some((a) => a.kind === 'fake') }
    // Keep the choice in the same scheduled record as the words and time.
    d.current = { ...d.current, helper: helper ?? undefined }
    if ((some || (hold && !pending.has(p.id))) && !save()) say('Couldn’t save this draft. Copy it somewhere safe before closing', { bad: true })
  }, [p.id, some, helper, p.value.agent, p.value.model, p.value.effort, p.value.setting, account, p.project, p.draftProject, p.draftWorks, world.agents.length])
  const seen = agent && asAccount(agent, account), model = modelLabel(p.value.agent, p.value.model, p.value.effort, seen) || agentName(p.value.agent)
  // In the box: the agent's logo, then "Opus 5.5 · High" in plain words. That it's the default is something for the menu.
  const two = p.also?.[0], one = modelShort(p.value.agent, p.value.model, null, seen)
  const shown = two ? `${one} + ${modelShort(two.agent, two.model, null)}` : one + (p.value.effort ? ' · ' + effortName[p.value.effort] : '')
  const menuOn = open === 'model' || open === 'mode', mode = p.value.setting, who = p.value.agent === 'fake' ? 'the agent' : agentName(p.value.agent)
  const box = (
    <div className={cx('box', over && 'over')} onPointerDown={(e) => { if (e.target === e.currentTarget || (e.target as Element).classList.contains('box-f')) { e.preventDefault(); el.current?.focus() } }}>
      {/* The files go with the message in a strip of their own above the field. */}
      <Chips confirmFiles={d.current.damaged ? () => put({ damaged: undefined }) : undefined} files={files} texts={texts} coming={coming} remove={(f) => { put({ files: d.current.files.filter((x) => x !== f) }); el.current?.focus() }} back={back} open={read} />
      <div className="box-f">
      {quotes.length > 0 && <QuoteCards quotes={quotes} out={unquote} el={el} />}
      {early && <div className="box-n"><span>You began this before the question. Enter sends it after.</span>{p.asks!.free && <B k="gho" h={26} onClick={() => void send('after_step', true)}>Send it as the answer</B>}</div>}
      {hold && lists && <lists.Waits hold={hold} clear={() => { setHold(null); el.current?.focus() }} />}
      <textarea ref={el} data-first rows={1} dir="auto" value={inBox} aria-label={p.label} aria-description={offer ? `Suggested: ${offer.text}. Tab puts it in the box` : undefined} placeholder={offer ? '' : over ? 'Let go to add the file' : quotes.length ? 'What do you want to know?' : p.hint} spellCheck={text.length < 5000} onChange={(e) => {
        const t = heard.current = e.target.value, by = (e.nativeEvent as InputEvent).inputType?.startsWith('history'); if (by) undid.current = true; if (t) p.offer?.drop(); put({ text: head + t }, by ? 'undone' : 'typed'); if (open) setOpen(null); look(t, e.target.selectionStart)
        if (p.project && Date.now() - warm.current > 300_000) { warm.current = Date.now(); void readLists().then(() => lists!.warm(p.project!, p.task ?? null), () => {}) }
        // Its agent starts while you type, so that it's ready at Send. Said again now and then, so that it doesn't close meanwhile.
        if (p.task && !p.run && t.trim() && Date.now() - woke.current > 20_000) { woke.current = Date.now(); void ask({ cmd: 'task.warm', args: { task: p.task } }).catch(() => {}) }
      }} onSelect={(e) => { if (menu && e.currentTarget.selectionStart === e.currentTarget.selectionEnd) look(e.currentTarget.value, e.currentTarget.selectionStart) }} onKeyDown={typed} onPaste={pasted} />
      {/* Over the empty field, only as wide as its words: a click beside them still just goes to the box. */}
      {offer && <button type="button" className="offer" tabIndex={-1} title={offer.text} aria-label={`Use the suggestion: ${offer.text}`} onMouseDown={(e) => e.preventDefault()} onClick={take}><span>{offer.text}</span><kbd aria-hidden>Tab</kbd></button>}
      {menu && lists && <lists.PromptMenu key={menu.kind} at={menu} host={host} keys={keys} shut={shutMenu} />}
      {spoke === 'busy' || spoke === 'trouble' ? <Suspense fallback={<div className="box-r" />}><SpeakBar /></Suspense> : <div className="box-r">
        <span className={cx('drop', p.down && 'down')}>
          <B k="gho" icon="plus" lab="Files, commands and more" data-plus aria-haspopup="listbox" aria-expanded={menu?.kind === '/'} data-opens={open === 'hold' ? 'on' : undefined} onMouseDown={(e) => e.preventDefault()} onClick={plusMenu} />
          {open === 'hold' && lists && <lists.HoldMenu host={host} close={() => setOpen(null)} />}
        </span>
        <span className="gap" />
        {(long || full) && <B k="gho" icon="square-pen" lab={full ? 'Back to the small box, Esc' : 'Write in a larger box'} onClick={() => { shut.current.at = el.current?.selectionStart ?? rest.length; setFull(!full) }} />}
        {halts && some && <button type="button" className="esc" title="Stop, Esc" onClick={stop}>Esc stops</button>}
        {/* One menu for model, effort and how much the agent may decide. Its shortcut opens it at that last part. */}
        <span className={cx('drop pk', p.down && 'down')}>
          {/* One button: the agent's logo, model and effort, then how much it may decide (its shield, amber only for Full access). All of it is chosen in the menu. */}
          <Pick data-shot="pick" className={cx(mode === 'on_its_own' && 'full')} lead={<AgentLogo a={p.value.agent} />}
            aria-haspopup="dialog" aria-expanded={menuOn} data-opens={menuOn ? 'on' : undefined} aria-label={`Model: ${two ? shown : model}. Setting: ${settingName[mode]}`}
            title={`${settingName[mode]}. How much ${who} may decide`} onPointerEnter={warmMenu} onFocus={warmMenu} onClick={() => setOpen(menuOn ? null : 'model')}>{shown}<i className="perm" aria-hidden><Icon n={icons[mode]} z={14} /></i></Pick>
          {/* It stays open for the effort, but typing and Enter already work in the box again. */}
          {menuOn && <ModelMenu also={p.also} helpers={newTask ? [helper, setHelper] : undefined} value={p.value} fixed={p.fixed} accounts={p.accounts} mode={{ agent: who, task: p.task, page: open === 'mode' ? 'mode' : 'models' }} set={(c) => { p.set(c); if (c.model || c.setting) el.current?.focus() }} close={() => setOpen(null)} />}
        </span>
        {/* The memory of the chat: a quiet ring that opens its card, with its number once it matters. Also in / and +. */}
        {p.context && <span className="drop"><Fullness c={p.context} open={open === 'memory'} press={() => setOpen(open === 'memory' ? null : 'memory')} />{open === 'memory' && lists && <lists.MemoryCard host={host} close={() => setOpen(null)} />}</span>}
        {mic.can && <span className={cx('drop mic', p.down && 'down')}><B k="gho" icon="mic" lab={`Speak your message, ${keyOf('speak')}`} aria-haspopup={spoke ? 'dialog' : undefined} aria-expanded={spoke ? true : undefined} data-opens={spoke ? 'on' : undefined} onMouseDown={(e) => e.preventDefault()} onClick={() => listen()} />
          {spoke === 'card' && <Suspense fallback={null}><SpeakCard /></Suspense>}</span>}
        <SendButton run={p.run} halts={halts} full={some} quiet={!!p.asks} onClick={() => { if (some) void send(p.run || p.asks ? lined() : 'now'); else if (halts) stop(); else el.current?.focus() }} />
      </div>}
      </div>
    </div>
  )
  return <>{p.above}{full ? <Dialog close={() => { shut.current.at = el.current?.selectionStart ?? 0; setFull(false) }} label={p.label} className="write">{box}</Dialog> : box}{(p.lead || p.under) && <div className="box-u">{p.lead}{p.under}</div>}{open === 'saved' && lists && <lists.SavedPrompts close={() => setOpen(null)} />}</>
}
const fullOf = (c: Context) => Math.min(100, Math.round((c.used / Math.max(1, c.max)) * 100))
/// How full the memory of the chat is, with its number once it starts to matter.
const Fullness = ({ c, open, press }: { c: Context; open: boolean; press: () => void }) => {
  const n = fullOf(c)
  const t = `${n}% of the chat’s memory is used. When it’s full, older messages are summed up`
  return <button type="button" className={cx('mem', n >= 70 && 'shows')} aria-haspopup="dialog" aria-expanded={open} data-opens={open ? 'on' : undefined} aria-label={t} title={t} onClick={press}><Meter p={n} z={15} tone={n >= 85 ? 'soon' : ''} />{n >= 70 && <b>{n}%</b>}</button>
}
export const escStops = () => { if (!justClosed()) act.stop?.() }

export const draftState = {
  pending, unsaved, boxes, retire, joined, sameDraft, draft, store,
  retain(id: string, changed: () => boolean) { retained = { id, changed } },
}
