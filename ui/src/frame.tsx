import { type ReactNode, useEffect, useState } from 'react'
import { undoMerge } from './ask'
import { AgentLogo, B, cx } from './kit/kit'
import { Logo } from './logo'
import { mine, sAny, shell, useSignal, withShell, world } from './store'
import { keyOf, useSettings } from './theme'
import { timeOf } from './times'
import { part, piece, tryAgain } from './part'
import { canBack, canForward, go, narrow, say, sToast, step, told, toggleSide, ui, unsay, useCol, useUi, useView, waitingTasks } from './ui'
import './mac.css'

// ---------- the title bar

// Windows shows its snap menu over the maximise button. The window finds it by `data-snap`, and says hover and press with `data-snap-state`.
// Only the one you can see has it: with the sidebar on the right and over the chat, that one stands in the sidebar.
const win = (l: string, p: string, f: () => void, close = false, snap = false) => <button type="button" className={cx('win', close && 'close')} aria-label={l} tabIndex={-1} data-snap={snap || undefined} onClick={f}><svg aria-hidden width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor"><path d={p} /></svg></button>
/// A Mac draws its own three buttons over the top left corner (mac_window.rs). There the page only keeps that corner free, whichever bar has it.
const MAC = /^Mac/i.test(globalThis.navigator?.platform ?? '')
const WindowButtons = ({ snap }: { snap: boolean }) => MAC ? null : <div className="wins">{win('Minimise', 'M0 5h10', () => shell()?.window.minimise())}{win('Maximise', 'M.5 .5h9v9h-9z', () => shell()?.window.maximise(), false, snap)}{win('Close', 'M.5 .5l9 9M9.5 .5l-9 9', () => shell()?.window.close(), true)}</div>

/// How wide the corner is that the Mac buttons need, in points of the window: they don't grow with the zoom or the text.
const LIGHTS = 78
/// In full screen the Mac takes them away, so then the room is for the bar.
function useLights(): boolean {
  const [full, setFull] = useState(false)
  useEffect(() => {
    if (!MAC) return
    let off: (() => void) | undefined, gone = false
    withShell((l) => { if (!gone) off = l.window.onFullScreen(setFull) })
    return () => { gone = true; off?.() }
  }, [])
  return MAC && !full
}
const Lights = () => { useUi(); return <div className="lights" data-tauri-drag-region style={{ width: LIGHTS / ui.zoom }} /> }

export const Arrows = () => { useView(); return <><B k="gho" h={26} icon="arrow-left" lab={`Back, ${keyOf('back')}`} off={!canBack()} onClick={() => step(-1)} /><B k="gho" h={26} icon="arrow-right" lab={`Forward, ${keyOf('forward')}`} off={!canForward()} onClick={() => step(1)} /></> }
/// The top of a sidebar. On the right it holds the window buttons, because Windows wants them in the corner. Back and Forward then
/// stand at the start of the title bar, and the button that hides the sidebar on the side of the work.
export function SideTop() {
  const right = useSettings().sidebar === 'right', lights = useLights() && !right, hide = <B k="gho" h={26} icon={right ? 'panel-right' : 'panel-left'} lab={`Hide the sidebar, ${keyOf('side')}`} onClick={toggleSide} />
  return <div className={cx('side-t', lights && 'lit')} data-tauri-drag-region>{lights && <Lights />}{right && hide}<Logo /><b data-tauri-drag-region>Savrion</b>{right ? <WindowButtons snap /> : <><Arrows />{hide}</>}</div>
}

/// Full screen hides the clock of Windows, so there it stands in the title bar, if you want it. The window says when it
/// is full screen: a maximised window with a hidden taskbar isn't.
function Clock() {
  const { clock } = useSettings(), [, tick] = useState(0), [full, setFull] = useState(false), on = clock === 'always' || (clock === 'full' && full)
  useEffect(() => {
    if (clock === 'off') return
    // The window may connect after the clock is drawn. It answers once at once, and again after each change.
    let off: (() => void) | undefined, gone = false
    const t = setInterval(() => tick((n) => n + 1), 10_000)
    if (clock === 'full') withShell((l) => { if (!gone) off = l.window.onFullScreen(setFull) })
    return () => { gone = true; clearInterval(t); off?.() }
  }, [clock])
  return on ? <time className="clock" data-tauri-drag-region>{timeOf(new Date())}</time> : null
}
/// The three dots of a window with one chat, and what a side by side chat has in its title.
export const OwnMenu = part(() => import('./windows').then((m) => m.OwnMenu)), ColActs = part(() => import('./split').then((m) => m.ColActs))
export function TitleBar({ children, right, bare }: { children?: ReactNode; right?: ReactNode; bare?: boolean }) {
  const u = useUi(), mirrored = useSettings().sidebar === 'right'; useSignal(sAny)
  const n = waitingTasks().length, hidden = narrow() || !u.side, small = narrow(), col = useCol()
  // Next to each other, the first one has the sidebar's side and the last one the corner.
  bare ||= !!mine
  const show = !bare && hidden && (mirrored ? col.last : col.first) && <B k="gho" icon={mirrored ? 'panel-right' : 'panel-left'} lab={`Show the sidebar, ${keyOf('side')}. ${n} ${n === 1 ? 'needs' : 'need'} you`} className="show-side" onClick={toggleSide}>{n || null}</B>
  const fresh = hidden && <B k="gho" icon="square-pen" lab={`New task, ${keyOf('new')}`} onClick={() => go({ at: 'new' })} />
  // On the right the sidebar has the corner, and with it the window buttons. Over the chat it lies on top of these.
  const corner = bare || !mirrored || hidden, lead = !bare && col.first && (mirrored ? !small : hidden)
  const lights = useLights() && col.first && (bare || mirrored || hidden)
  return (
    <header className={cx('title', lead && 'lead', lights && 'lit')} data-tauri-drag-region>
      {lights && <Lights />}
      {!bare && col.first && (mirrored ? !small && <><Arrows />{fresh}</> : show && <>{show}{!small && <><Arrows />{fresh}</>}</>)}
      <div className="title-l" data-tauri-drag-region>{children}</div>
      <div className="title-r">{right}</div>
      {mirrored && show}
      {col.last && <Clock />}
      {corner && col.last && <WindowButtons snap={!(mirrored && small && u.over === 'side')} />}
    </header>
  )
}
/// Takes hold of a chat, to put it next to another one or in a window of its own.
export function dragChat(e: React.PointerEvent, id: string) {
  if (e.button || e.ctrlKey || e.shiftKey) return
  const n = e.nativeEvent, el = e.currentTarget as HTMLElement; void import('./dragchat').then((m) => m.begin(n, el, id))
}
export const TaskTitle = piece<{ id: string }>(() => import('./task-title').then(m => m.TaskTitle), ({ id }) => { const t = world.tasks.get(id); return <TitleBar>{t && <><AgentLogo a={t.agent} z={15} /><h1 dir="auto">{t.title}</h1></>}</TitleBar> })

// ---------- small words at the bottom, and what a screen reader hears

export const merging = () => [...world.tasks.values()].filter((t) => t.state === 'merging' && !t.deleted && (!mine || t.id === mine))
/// The last thing that can still be undone, for Ctrl Z.
export function undoLast(): boolean {
  const t = merging().filter((t) => t.merge && !t.merge.started).sort((a, b) => b.since.localeCompare(a.since))[0], s = told.findLast((x) => x.undo)
  if (s && !(t && Date.parse(t.since) > s.at)) { unsay(s.id); s.undo!() } else if (t) undoMerge(t)
  return !!(s || t)
}
/// All small words stand together in this one place, also the work Savrion waits for. It moves to where it is seen best.
let made: HTMLDivElement | null = null
export const toastPlace = () => made ??= (() => {
  const a = document.createElement('div'); a.className = 'toast-a'; a.setAttribute('role', 'status'); new ResizeObserver(fit).observe(a); return a
})()
/// In a chat that place is right above the message box, in line with it: the chat gets shorter instead of being covered.
export const slots = new Set<HTMLElement>()
const slot = (el: HTMLElement | null) => { if (!el) return; slots.add(el); sToast.fire(); return () => { slots.delete(el); el.style.height = ''; sToast.fire() } }
export const ToastSlot = () => <div className="toast-in" ref={slot} />
/// The slot grows and shrinks with what stands in it, smoothly, so the chat above makes room instead of jumping.
export const fit = () => { const a = toastPlace(), s = a.parentElement; if (s?.matches('.toast-in')) s.style.height = `${a.childElementCount ? a.offsetHeight : 0}px` }
/// The small words themselves and a merge that counts down come in a file of their own (toasts.tsx), right after the first
/// drawing, so that the first script stays small.
export const Toast = piece(() => import('./toasts').then((m) => m.Toast))
/// What a screen reader hears (speak.tsx), also in a file of its own.
export const Speak = piece(() => import('./speak').then((m) => m.Speak))

export const keysOpen: { f?: (on: boolean | null) => void; /** Asked for before the list was there, and when. */ wanted?: number } = {}
/// The list of shortcuts comes a moment after the start. When its file couldn't be read, this reads it again.
export function openKeys(on: boolean | null) {
  if (keysOpen.f) return keysOpen.f(on)
  keysOpen.wanted = performance.now()
  // On Linux the page keeps a file that it couldn't read for broken until the window is loaded again.
  void import('./shortcuts').then(tryAgain, () => say('The list of shortcuts didn’t open', { bad: true, act: { t: 'Load the window again', do: () => location.reload() } }))
}
