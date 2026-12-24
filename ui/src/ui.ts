import { createContext, type PointerEvent as Press, useContext, useLayoutEffect, useRef } from 'react'
import type { IconName } from './kit/icons'
import type { Sign } from './kit/kit'
import { tryAgain } from './part'
import type { Id, Task } from './types'
import { busy, chatOf, elsewhere, isEarly, keep, mine, needsYou, sAny, seen, shell, Signal, sTask, sWorld, useSignal, wins, world } from './store'

/// What is on the screen: which view, and how the window is set up. Nothing here knows the engine.

export type SetPage = 'general' | 'look' | 'layout' | 'keys' | 'agents' | 'computers' | 'models' | 'allowed' | 'rules' | 'usage' | 'resources' | 'privacy' | 'old' | 'plugins' | 'support' | 'project'
export type View = { at: 'new'; project?: Id } | { at: 'overview' } | { at: 'autos' } | { at: 'plugins'; /** One of them, by the key of its row. */ item?: string } | { at: 'auto'; /** None: a new one. */ id?: Id } | { at: 'chat'; task: Id } | { at: 'review'; task: Id; file?: string } | { at: 'pulls' } | { at: 'issues' } | { at: 'pull'; project: Id; number: number } | { at: 'send'; task: Id } | { at: 'settings'; page: SetPage; project?: Id; /** On the page Plugins: one of them. */ item?: string }
export const sView = new Signal()

let past: View[] = [{ at: 'new' }]
let at = 0
/// How you left each task: which screen, and since when it had its state then. Also for the next start.
type Left = { at: 'chat' | 'review'; since: string }
const tidy = <T,>(all: Record<Id, T>) => (world.ready ? Object.fromEntries(Object.entries(all).filter(([id]) => world.tasks.has(id))) : all)
function note() {
  const v = view(), t = 'task' in v ? world.tasks.get(v.task) : undefined
  if (t) keep.set('left', { ...tidy(keep.get<Record<Id, Left>>('left', {})), [t.id]: { at: v.at === 'chat' ? 'chat' : 'review', since: t.since } })
  if (v.at !== 'settings' && !mine) keep.set('view', v)
}
addEventListener('pagehide', note)
/// After a restart you are back where you were. Call it when the last known list is there.
export function reopen() { if (mine) { past = [{ at: 'chat', task: mine }]; return } const v = keep.get<View | null>('view', null); if (v && !gone(v)) past = [v.at === 'review' ? { at: 'review', task: v.task } : v]; seat() }
export const view = () => past[at]
export const useView = () => { useSignal(sView); return view() }
const same = (a: View, b: View) => JSON.stringify(a) === JSON.stringify(b)

/// The screens that come in files of their own. main.tsx says how to wait for one that isn't read yet, so that the old screen
/// stays until the new one can be drawn, instead of an empty window. Only the last switch you asked for happens.
export const screens: { wait?: (v: View) => Promise<unknown> | null } = {}
// A file that couldn't be read is switched to anyway: its screen then says so.
let asked = 0, anyway = false
/// The screen that is asked for and not read yet. The sidebar marks its row at once, so that a slow computer shows that it heard you.
let coming: View | null = null
const sComing = new Signal()
const comes = (v: View | null) => { if (v !== coming) { coming = v; sComing.fire() } }
export const useMarked = () => { useSignal(sComing); const v = useView(); return coming ?? v }
/// You stay where you are after all.
const stay = () => { if (coming) { asked++; comes(null) } }
// Starting a task must not take over a later navigation that is still loading.
export const navigationRequest = () => asked
/// Longer than this after the press a chat says that it is loading. Quicker than this nothing but the chat itself shows.
export const SOON = 200
const later = (v: View, f: () => void) => {
  // What was said is asked for at the click, beside the files of the screen, so that a chat is mostly drawn once and whole.
  if (v.at === 'chat' && !isEarly(v.task)) { const t = world.tasks.get(v.task); if (t) void chatOf(t).load() }
  const n = ++asked, w = anyway ? null : screens.wait?.(v)
  comes(w ? v : null)
  if (!w) return false
  const there = () => { comes(null); f() }
  const show = () => { if (n === asked) { anyway = true; there(); anyway = false } }
  // A chat that takes longer opens with grey lines where its words will be, or the old chat would stay as if nothing was pressed.
  if (v.at === 'chat' || v.at === 'review') setTimeout(show, SOON)
  void w.then(() => { if (n === asked) there() }, show)
  return true
}
/// What another window shows is opened there. A window with one chat has nothing else.
const away = (v: View) => {
  const id = 'task' in v ? v.task : null, w = shell()?.windows
  if (!w || (mine ? id === mine : !id || !elsewhere(id))) return false
  void w({ do: 'go', task: id, go: { view: v } }); return true
}
/// While a first message is being sent, New task gives an empty box, and that message no longer takes you to its chat. See start.tsx.
export const another: { f?: () => void } = {}
export function go(v: View) {
  if (v.at === 'new' && another.f) { asked++; another.f() }
  if (same(v, view())) return stay()
  if (away(v)) return
  if (v.at === 'chat' && cols().includes(v.task)) return turnTo(v.task)
  if (later(v, () => go(v))) return
  note()
  past.splice(at + 1, past.length, v)
  if (past.length > 60) past.shift()
  at = past.length - 1
  ui.over = null; seat(); note()
  sView.fire(); sUi.fire()
}
const gone = (v: View) => (v.at === 'pull' && !world.projects.has(v.project)) || ('task' in v && (world.tasks.get(v.task)?.deleted ?? (!world.tasks.has(v.task) || elsewhere(v.task))))
// A task that was deleted, here or somewhere else, has no screen anymore.
sWorld.sub(() => { if (!mine && world.ready && gone(view())) { past[at] = { at: 'new' }; sView.fire(); sUi.fire() } })
/// Where Back goes.
export const before = (): View | undefined => past[at - 1]
export const canBack = () => past.slice(0, at).some((v) => !gone(v))
export const canForward = () => past.slice(at + 1).some((v) => !gone(v))
export function step(by: -1 | 1) {
  let i = at + by
  while (past[i] && gone(past[i])) i += by
  if (past[i] && later(past[i], () => step(by))) return
  if (past[i]) { note(); at = i; ui.over = null; seat(); note(); sView.fire(); sUi.fire() }
}
/// A click on a task opens it where you left it. Two things come before that: the first time after it became ready it opens
/// in Review, unless you saw it become ready, and something new that it asks or that went wrong stands in the chat.
export function openTask(t: Task) {
  const v = view()
  if ('task' in v && v.task === t.id) return stay()
  const was = keep.get<Record<Id, Left>>('left', {})[t.id], first = t.state === 'ready' && !t.solve && keep.get<Record<Id, string>>('looked', {})[t.id] !== t.since
  const news = (t.state === 'question' || t.state === 'failed') && was?.since !== t.since
  if (first) looked(t)
  go({ at: first || (!news && was?.at === 'review' && t.lines.files > 0) ? 'review' : 'chat', task: t.id })
}
export const looked = (t: Task) => keep.set('looked', { ...tidy(keep.get<Record<Id, string>>('looked', {})), [t.id]: t.since })
export function lastTask() {
  const here = view(), id = 'task' in here ? here.task : null
  // With more windows it's the last one in any of them.
  if (mine || wins.all.length) { const t = keep.get<{ id: Id }[]>('recent', []).map((x) => world.tasks.get(x.id)).find((x) => x && x.id !== id && !x.deleted); if (t) openTask(t); return }
  const v = past.slice(0, at).findLast((x) => 'task' in x && x.task !== id && !gone(x))
  if (v) go(v)
}
/// From the settings back to the work.
export const leave = () => go(past.slice(0, at).findLast((v) => v.at !== 'settings' && !gone(v)) ?? { at: 'new' })
/// Questions first, then failed, then ready. The one that waits longest comes first.
export function waitingTasks(): Task[] {
  const rank = { question: 0, failed: 1, ready: 2, answered: 3, done: 3 } as Record<string, number>
  return [...world.tasks.values()].filter((t) => !t.deleted && needsYou(t)).sort((a, b) => rank[a.state] - rank[b.state] || a.since.localeCompare(b.since))
}
export function nextTask() {
  const all = waitingTasks(), v = view(), i = 'task' in v ? all.findIndex((t) => t.id === v.task) : -1
  const t = all[(i + 1) % all.length]
  if (t && !('task' in v && t.id === v.task)) openTask(t)
}

// ---------- chats next to each other

/// In the order of the screen. `on`: the one you worked in last. `view()` is always that one.
export const row = { ids: keep.get<Id[]>('row', []), on: null as Id | null, set(ids: Id[]) { this.ids = ids; keep.set('row', ids.length > 1 ? ids : null); shape(); sView.fire(); sUi.fire() } }
/// How many fit: each at least 480 wide.
export const fits = () => Math.max(1, Math.floor((wide() - (ui.side && !narrow() ? sideWidth() : 0)) / 480))
/// The ones on the screen now. Empty: one chat, or another screen.
export function cols(): Id[] {
  const v = view(); if (v.at !== 'chat' || row.ids.length < 2) return []
  const ids = row.ids.filter((id) => id === v.task || !gone({ at: 'chat', task: id })), i = ids.indexOf(v.task), n = fits(), from = Math.max(0, i - n + 1)
  return i < 0 || n < 2 || ids.length < 2 ? [] : ids.slice(from, from + n)
}
/// A chat that wasn't there takes the place of the one you worked in.
function seat() { const v = view(); if (v.at !== 'chat') return; if (row.ids.length > 1 && !row.ids.includes(v.task)) { const i = Math.max(0, row.ids.indexOf(row.on!)); row.ids = row.ids.map((x, j) => (j === i ? v.task : x)); keep.set('row', row.ids) } row.on = v.task; queueMicrotask(shape) }
/// Goes on in another one of them. That is no step that Back goes through.
export function turnTo(id: Id) { stay(); if (id === row.on && same(view(), { at: 'chat', task: id })) return; note(); past[at] = { at: 'chat', task: id }; ui.over = null; seat(); note(); sView.fire(); sUi.fire() }
/// A waiting chat became a real task: every place that showed it shows that task, also behind Back.
export function became(from: Id, to: Id) { past = past.map((v) => ('task' in v && v.task === from ? { ...v, task: to } : v)); row.ids = row.ids.map((x) => (x === from ? to : x)); keep.set('row', row.ids.length > 1 ? row.ids : null); seat(); note(); sView.fire(); sUi.fire() }
/// This chat went to another window: back to what you saw before it.
export function vacate() { const l = cols().filter((id) => !gone({ at: 'chat', task: id })), to = l[0] ? { at: 'chat' as const, task: l[0] } : past.slice(0, at).findLast((v) => !gone(v)) ?? { at: 'new' as const }; past[at] = to; ui.over = null; seat(); note(); sView.fire(); sUi.fire() }
/// Where a chat stands. Only the one you work in (`on`) hears the keys and takes what is dropped.
export const OnCol = createContext({ on: true, first: true, last: true, many: false })
export const useCol = () => useContext(OnCol)

// ---------- the window

export const themes = ['system', 'dark', 'light', 'black', 'nebula', 'fjord', 'moss', 'paper'] as const
export type Theme = (typeof themes)[number]
export type Skin = Exclude<Theme, 'system'>
export type Detail = 'short' | 'steps' | 'all'
export const ui = {
  theme: keep.get<Theme>('theme', 'system'),
  side: !mine && keep.get('side', true), panel: keep.get('panel', true),
  /// Null: as wide as fits best.
  panelW: keep.get<number | null>('panelW', null),
  sideW: keep.get<number | null>('sideW', null),
  zoom: keep.get('zoom', 1), detail: keep.get<Detail>('detail', 'short'),
  /// In a small window these lie over the chat, and only one at a time.
  over: null as null | 'side' | 'panel',
}
export const sUi = new Signal()
export function set<K extends keyof typeof ui>(k: K, v: (typeof ui)[K]) { ui[k] = v; if (k !== 'over' && !dragging.on) keep.set(k, v); if (k === 'side' || k === 'sideW') shape(); sUi.fire() }
/// Drags the edge between two parts. Drawn at most once per frame, and only kept when you let go.
const dragging = { on: false }
export function dragEdge(e: Press, k: 'panelW' | 'sideW', to: (moved: number) => number) {
  if (e.button) return
  const x = e.clientX, t = e.currentTarget as HTMLElement; let last = x, frame = 0
  const draw = () => { frame = 0; set(k, Math.round(to(last - x))) }
  const mv = (m: PointerEvent) => { last = m.clientX; dragging.on = true; frame ||= requestAnimationFrame(draw) }
  e.preventDefault(); t.setPointerCapture(e.pointerId); t.addEventListener('pointermove', mv)
  t.addEventListener('lostpointercapture', () => { t.removeEventListener('pointermove', mv); if (frame) { cancelAnimationFrame(frame); draw() } dragging.on = false; keep.set(k, ui[k]) }, { once: true })
}
export const useUi = () => { useSignal(sUi); return ui }
/// How many panels really stand on the screen. Until something changed there is none, although it isn't hidden either (panelview.tsx).
export const panels = { n: 0, s: new Signal() }

/// All text and everything that holds text is measured in rem, and 1 rem is 1 px at the normal text size.
/// With text at 200% the window therefore counts as half as wide, and changes its layout by itself.
/// Read from the body, because the browser never says that a font is smaller than 6 px.
export const scale = () => parseFloat(getComputedStyle(document.body).fontSize) / 13 || 1
const wide = () => innerWidth / scale()
export const narrow = () => wide() < 800
/// Then the panel lies over the chat. Next to another chat there is never room for it.
export const medium = () => wide() < (mine ? 960 : 1100) || cols().length > 1
const CHAT = 740, PANEL = 404, SIDE = 296
/// In rem. In a small window the sidebar gives way before the chat does: below about 1100 it narrows with the window, to 244 at 900,
/// unless you chose a width yourself.
export const sideWidth = () => Math.round(Math.max(220, Math.min(ui.sideW ?? Math.min(SIDE, Math.max(236, wide() * 0.27)), wide() - 500)))
/// Little room next to the sidebar, so that words there make place for signs. Below about 1000 wide the screens put things under each other.
const beside = () => wide() - (ui.side ? sideWidth() : 0)
export const tight = () => narrow() || beside() < 720
/// The chat keeps a width that reads well. On a wide screen the rest goes to the changes, up to a line of code that is still easy to read.
/// `least`: a file or a terminal needs more room than a list, unless you chose a width.
export function panelWidth(least = PANEL) {
  const k = scale(), room = wide() - (ui.side ? sideWidth() : 0), most = room - 380
  return k * Math.round(ui.panelW === null ? Math.min(1080, Math.max(Math.min(least, Math.max(PANEL, room - 460)), PANEL + (room - CHAT - PANEL) * 0.7)) : Math.min(most, Math.max(300, ui.panelW / k)))
}
/// The width of the sidebar is the same sum as sideWidth(), worked out by the browser itself. The browser draws a new window size
/// before it says so, and a sidebar of the old size then pushed the rest away for a moment, also from under the pointer.
const sideCss = () => `round(max(220rem, min(${ui.sideW === null ? 'min(296rem, max(236rem, 27vw))' : `${ui.sideW}rem`}, 100vw - 500rem)), 1rem)`
// Only what changed is written: writing the same width again still makes the window look at every element (speedD).
const shape = () => {
  const r = document.documentElement, put = (k: string, v: unknown) => { v += ''; if (r.style.getPropertyValue(k) !== v) r.style.setProperty(k, v as string) }, w = narrow() ? 'narrow' : medium() ? 'medium' : 'wide'
  put('--k', scale()); put('--side', sideCss()); put('--side-k', sideWidth() / SIDE)
  if (r.dataset.w != w) r.dataset.w = w
  r.toggleAttribute('data-tight', narrow() || beside() < 750) /* a little earlier than tight(): at 1000 the title goes before the folder and the branch */; r.toggleAttribute('data-low', innerHeight / scale() < 340); r.toggleAttribute('data-short', innerHeight / scale() < 480)
}
shape()
addEventListener('resize', () => { shape(); if (!medium()) ui.over = null; sUi.fire() })
export function toggleSide() { if (mine) return; if (narrow()) set('over', ui.over === 'side' ? null : 'side'); else set('side', !ui.side) }
export function togglePanel() {
  const v = view()
  if (medium()) set('over', ui.over === 'panel' ? null : 'panel')
  // Nothing changed yet, so there is no panel to hide: then the button shows the files.
  else if (ui.panel && v.at === 'chat' && !document.querySelector('.panel')) openTab('files')
  else {
    set('panel', !ui.panel)
    // The same right after it was hidden in another chat: once this is drawn and there is still nothing, one press is enough.
    if (ui.panel && v.at === 'chat') requestAnimationFrame(() => setTimeout(() => { const n = view(); if (ui.panel && n.at === 'chat' && n.task === v.task && !document.querySelector('.panel')) openTab('files') }))
  }
}
/// The panel has three parts, and a fourth for a website of the project. Which one each task shows; not there: its changes, and only when there are any.
/// `focus`: what should have the keyboard as soon as it's drawn.
export type Tab = 'changes' | 'files' | 'term' | 'web'
export const tabs = { of: new Map<Id, Tab>(), focus: null as Tab | 'file' | 'text' | null, file: new Map<Id, { path: string; line?: number; n: number }>(), big: false }
/// The open file, and whether the panel covers the chat.
export function showFile(task: Id, path: string | null, line?: number) { if (path === null) { tabs.file.delete(task); tabs.big = false } else tabs.file.set(task, { path, line, n: performance.now() }); sUi.fire() }
export function bigPanel(on: boolean) { tabs.big = on; sUi.fire() }
export function openTab(tab: Tab, focus = true) {
  const v = view()
  if (!('task' in v)) return
  if (v.at !== 'chat') go({ at: 'chat', task: v.task })
  tabs.of.set(v.task, tab); if (focus) tabs.focus = tab
  if (medium()) set('over', 'panel'); else set('panel', true)
}
export function zoom(by: number) {
  const z = by === 0 ? 1 : Math.round(Math.min(2, Math.max(0.6, ui.zoom + by)) * 10) / 10
  set('zoom', z); shell()?.window.zoom(z); say(`${Math.round(z * 100)}%`, { as: 'zoom' })
}
const light = matchMedia('(prefers-color-scheme: light)')
export const isLight = () => ui.theme === 'light' || ui.theme === 'paper' || (ui.theme === 'system' && light.matches)
/// Black, Nebula, Fjord and Moss are dark themes with their own grounds, and Paper is a light one.
export const skinOf = (): Skin => (ui.theme === 'system' ? (light.matches ? 'light' : 'dark') : ui.theme)
const paint = () => { const r = document.documentElement, k = skinOf(); r.dataset.theme = isLight() ? 'light' : 'dark'; if (k === 'dark' || k === 'light') delete r.dataset.skin; else r.dataset.skin = k; sUi.fire() }
export function setTheme(t: Theme) { set('theme', t); paint() }
light.addEventListener('change', paint)
paint()

// ---------- what lies on top: Esc closes the top one

const layers: { close: () => void; soft: boolean }[] = []
let closedAt = -1000
export const layerOpen = () => layers.some((l) => !l.soft)
export function closeTop() { const l = layers.at(-1); if (!l) return false; closedAt = performance.now(); l.close(); return true }
/// Right after something closed, Esc doesn't stop an agent.
export const justClosed = () => performance.now() - closedAt < 600
/// A `soft` one closes with Esc too, but the other keys go on working next to it.
export function useLayer(close: () => void, on = true, soft = false) {
  const f = useRef(close)
  f.current = close
  useLayoutEffect(() => {
    if (!on) return
    const x = { close: () => f.current(), soft }
    layers.push(x)
    return () => { layers.splice(layers.indexOf(x), 1) }
  }, [on])
}

/// The part of the window you work in: where the cursor is. When what had it went away, the part it was in.
let last = ''
const partOf = (e: Event) => { last = (e.target as Element).closest?.<HTMLElement>('[data-part]')?.dataset.part ?? '' }
addEventListener('focusin', partOf); addEventListener('pointerdown', partOf, true)
export const part = () => { const a = document.activeElement; return a && a !== document.body ? a.closest<HTMLElement>('[data-part]')?.dataset.part ?? '' : last }

/// What the open chat or review can do. The keys and the menus use these.
export const act: {
  /// Keeps what stands in the message box, also what is still being added.
  save?: () => Promise<void>
  /// Sends what stands in the box of a new task, as Enter does.
  send?: () => void
  answer?: (n: number) => void; stop?: () => void; mode?: () => void; rename?: () => void; focus?: () => void; merge?: () => void
  /// Puts selected text above the message you are writing.
  quote?: (text: string) => void
  /// Opens the bar that finds text in what is open.
  find?: () => void
  /// Opens a comment on these lines of a changed file.
  comment?: (file: string, a: number, b: number) => void
  /// Opens what the task changed in this file.
  change?: (path: string) => void
  /// Opens the list of changed files, each in your own editor.
  editor?: () => void
  /// Asks for files of this computer, to go with your message.
  files?: () => void
  /// Starts to listen to your message, or stops. Only when this computer has a microphone.
  speak?: () => void
  /// Puts text in a chip with your message, under this name.
  attach?: (text: string, name: string) => void
} = {}

/// Small words at the bottom. `undo` puts a button next to them, `act` another one such as Try again, and then they stay longer.
/// A new one with the same `as` takes the place of the last.
/// `bad`: something didn't work. It stays longer, and only 10 seconds, its own button or other errors take it away.
/// `mark`: a sign in front. `mute`: a screen reader hears it another way.
export type Told = { id: number; at: number; text: string; undo?: () => void; act?: { t: string; icon?: IconName; do: () => void }; as?: string; bad?: boolean; mark?: Sign; mute?: boolean }
export const sToast = new Signal()
export let told: Told[] = []
let tolds = 0
export function say(text: string, o: Omit<Told, 'id' | 'at' | 'text'> = {}) {
  // An error of the page itself has no words for you. It's never silent: without this the message about it would fail too.
  if (typeof text !== 'string' || !text) [text, o] = ['That didn’t work. Try again', { ...o, bad: true }]
  // Only an error and what still has a button stay next to something new. The same error twice is one.
  told = [...told.filter((t) => (t.undo || t.act || t.bad) && (!o.as || t.as !== o.as) && !(t.bad && t.text === text)), { id: ++tolds, at: Date.now(), text, ...o }]
  // Three at most, but only another error pushes out an error.
  if (told.length > 3) { const out = told.slice(0, -1).find((t) => !t.bad) ?? (o.bad && told[0]); told = told.filter((t) => t !== out) }
  sToast.fire()
  if (!sToast.heard) void messages().catch(() => {})
}
/// The part that shows the messages and asks before deleting, once more when it couldn't be read. It fails when it still can't be.
export const messages = () => import('./toasts').then(tryAgain)
/// To the line that says that messages can't be shown.
export const point = () => document.querySelector<HTMLElement>('.lost .b')?.focus()
/// For what throws something away without asking: only with a place for its Undo.
export function withUndo(f: () => unknown) { if (sToast.heard) f(); else messages().then(f, point) }
export function unsay(id: number) { if (told.some((t) => t.id === id)) { told = told.filter((t) => t.id !== id); sToast.fire() } }
export function unsayAs(as: string) { if (told.some((t) => t.as === as)) { told = told.filter((t) => t.as !== as); sToast.fire() } }
/// Read out by a screen reader, never shown.
export const sSpeak = new Signal()
export let spoken = ''
// The same words twice in a row are read again: a screen reader only reads a change.
export function speak(text: string) { spoken = spoken === text ? text + '\u00a0' : text; sSpeak.fire() }

export const readTo = (t: Task) => seen.set(t.id, t.seq)
/// Something new that you didn't see yet. While an agent works there is always something new, so then it doesn't count.
/// A chat from another program was read over there.
export const unread = (t: Task) => !busy(t) && t.state !== 'merging' && !seen.has(t.id, t.seq) && (seen.all[t.id] !== undefined || !t.put?.from || t.put.from.on)
export function markUnread(t: Task) { seen.all[t.id] = -1; keep.set('seen', seen.all); sTask(t.id).fire(); sAny.fire() }
export const calm = () => !!document.documentElement.dataset.motion || matchMedia('(prefers-reduced-motion: reduce)').matches
export const EASE = 'cubic-bezier(.2,.8,.2,1)'
/// The three durations of all movement, the same as --dur-1, 2 and 3 in tokens.css: quick for hover, press, menus and what closes,
/// base for panels, pages, tabs and what comes in, slow for what settles or is done.
export const DUR = { quick: 120, base: 200, slow: 320 } as const
/// Taken off once it is done, for the memory of the page on Linux (motion.ts, `run`).
export function move(el: Element | null | undefined, f: Keyframe[], duration: number, o: KeyframeAnimationOptions = {}) {
  if (!el || calm()) return
  const a = el.animate(f, { duration, easing: EASE, ...o })
  if (o.fill !== 'forwards') a.addEventListener('finish', () => { if (a.playState === 'finished') a.cancel() })
  return a
}
