import { type ReactNode, Suspense, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { tell, undoMerge, useLeft } from './ask'
import { AgentLogo, B, cx, Mark, Menu, Ring } from './kit/kit'
import { Logo } from './logo'
import { agentName, mine, sAny, shell, useSignal, useTask, useWorld, withShell, world, keep } from './store'
import { Deleting, intoOf, mergeNow, renames, taskItems } from './tasks'
import { keyOf, useSettings } from './theme'
import { part } from './part'
import type { Task } from './types'
import { Place } from './where'
import { act, canBack, canForward, go, narrow, nextTask, speak, sSpeak, say, sToast, spoken, step, type Told, told, toggleSide, togglePanel, unsay, useCol, useLayer, useUi, useView, view, waitingTasks } from './ui'

// ---------- the title bar

// Windows shows its snap menu over the maximise button. The window finds it by `data-snap`, and says hover and press with `data-snap-state`.
// Only the one you can see has it: with the sidebar on the right and over the chat, that one stands in the sidebar.
const win = (l: string, p: string, f: () => void, close = false, snap = false) => <button type="button" className={cx('win', close && 'close')} aria-label={l} tabIndex={-1} data-snap={snap || undefined} onClick={f}><svg aria-hidden width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor"><path d={p} /></svg></button>
const WindowButtons = ({ snap }: { snap: boolean }) => <div className="wins">{win('Minimise', 'M0 5h10', () => shell()?.window.minimise())}{win('Maximise', 'M.5 .5h9v9h-9z', () => shell()?.window.maximise(), false, snap)}{win('Close', 'M.5 .5l9 9M9.5 .5l-9 9', () => shell()?.window.close(), true)}</div>

export const Arrows = () => { useView(); return <><B k="gho" h={26} icon="arrow-left" lab={`Back, ${keyOf('back')}`} off={!canBack()} onClick={() => step(-1)} /><B k="gho" h={26} icon="arrow-right" lab={`Forward, ${keyOf('forward')}`} off={!canForward()} onClick={() => step(1)} /></> }
/// The top of a sidebar. On the right it holds the window buttons, because Windows wants them in the corner. Back and Forward then
/// stand at the start of the title bar, and the button that hides the sidebar on the side of the work.
export function SideTop() {
  const right = useSettings().sidebar === 'right', hide = <B k="gho" h={26} icon={right ? 'panel-right' : 'panel-left'} lab={`Hide the sidebar, ${keyOf('side')}`} onClick={toggleSide} />
  return <div className="side-t" data-tauri-drag-region>{right && hide}<Logo /><b data-tauri-drag-region>Savrion</b>{right ? <WindowButtons snap /> : <><Arrows />{hide}</>}</div>
}

const hm = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit' })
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
  return on ? <time className="clock" data-tauri-drag-region>{hm.format(new Date())}</time> : null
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
  return (
    <header className={cx('title', lead && 'lead')} data-tauri-drag-region>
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
export function TaskTitle({ id }: { id: string }) {
  useWorld()
  const t = useTask(id), u = useUi(), mirrored = useSettings().sidebar === 'right'; useSignal(sAny)
  const [edit, setEdit] = useState(() => renames.id === id), [menu, setMenu] = useState<false | 'window' | 'task'>(false), { on, many } = useCol()
  useLayoutEffect(() => { if (!on) return; act.rename = () => setEdit(true); return () => { act.rename = undefined } }, [on])
  useEffect(() => { renames.id = null }, [])
  if (!t) return <TitleBar />
  const others = waitingTasks().some((x) => x.id !== id), inChat = view().at === 'chat'
  return <>
    <TitleBar right={<>
      {others && !many && <B k="gho" icon="arrow-down" className="next" lab={`Next that needs you, ${keyOf('next')}`} keys={keyOf('next')} onClick={nextTask}><span>Next that needs you</span></B>}
      {inChat && <B k="gho" icon={mirrored ? 'panel-left' : 'panel-right'} lab={`${u.panel ? 'Hide' : 'Show'} the changes, ${keyOf('panel')}`} onClick={togglePanel} />}
      <span className="drop down"><B k="gho" icon="ellipsis" lab="More for this task" aria-haspopup="menu" aria-expanded={!!menu} data-opens={menu ? 'on' : undefined} onClick={() => setMenu(menu ? false : mine ? 'window' : 'task')} />{menu === 'window' && <Suspense fallback={null}><OwnMenu close={() => setMenu(false)} more={() => setMenu('task')} /></Suspense>}{menu === 'task' && <Menu className="end" label="This task" close={() => setMenu(false)} items={taskItems([t])} />}</span>{many && <Suspense fallback={null}><ColActs id={id} /></Suspense>}</>}>
      <AgentLogo a={t.agent} z={15} />
      {edit ? <Rename t={t} done={() => setEdit(false)} /> : <h1 title={t.title} dir="auto" data-tauri-drag-region={many ? undefined : true} onPointerDown={many ? (e) => dragChat(e, id) : undefined} onMouseDown={(e) => {
        // The second press would also maximise the window, because the title bar drags and does that too. So it stops here.
        if (e.button === 0 && e.detail === 2) { e.preventDefault(); e.stopPropagation(); setEdit(true) }
      }}>{t.title}</h1>}
      <Place task={t} />
    </TitleBar>
  </>
}
function Rename({ t, done }: { t: Task; done: () => void }) {
  const el = useRef<HTMLInputElement>(null), over = useRef(false)
  useLayer(done)
  useLayoutEffect(() => { el.current!.select() }, [])
  const save = () => { if (over.current) return; over.current = true; const v = el.current!.value.trim(); if (v && v !== t.title) void tell({ cmd: 'task.set', args: { task: t.id, title: v, setting: null, model: null, effort: null } }); done(); act.focus?.() }
  return <input ref={el} className="rename" dir="auto" aria-label="Name of the task" defaultValue={t.title} autoFocus onBlur={save} onKeyDown={(e) => { if (e.key === 'Enter') save() }} />
}

// ---------- small words at the bottom, and what a screen reader hears

/// One small text. It goes away by itself, but not while you point at it or stand on its button.
function Small({ t }: { t: Told }) {
  const [held, hold] = useState(false), gone = () => unsay(t.id)
  useEffect(() => { if (held) return; const i = setTimeout(gone, t.undo ? 10_000 : 2500 + t.text.length * 45); return () => clearTimeout(i) }, [held, t])
  return <div className="toast" onPointerEnter={() => hold(true)} onPointerLeave={() => hold(false)} onFocus={() => hold(true)} onBlur={() => hold(false)}><span dir="auto">{t.text}</span>
    {t.undo && <B h={26} icon="undo-2" keys="Ctrl Z" onClick={() => { gone(); t.undo!() }}>Undo</B>}<B k="gho" h={26} icon="x" lab="Close" onClick={gone} /></div>
}
/// A merge that counts down follows you to every screen, until a moment after it's done. Where its own line is in view it isn't said twice.
function Merge({ t, done }: { t: Task; done: boolean }) {
  const m = t.merge, s = Math.ceil(useLeft(m?.until) / 1000), runs = !m || m.started || s <= 0, into = intoOf(t)
  return <div className="toast"><span className="toast-m">{done ? <Mark s="merged" z={16} /> : runs ? <Mark s="work" z={16} /> : <Ring p={s * 10} z={16} />}</span><span title={t.title}><b dir="auto">{t.title}</b><i>{done ? `merged into ${into}` : runs ? mergeNow(t, into) : `merges into ${into} in ${s} ${s === 1 ? 'second' : 'seconds'}`}</i></span>
    {!done && !runs && <B k="pri" h={26} icon="undo-2" keys="Ctrl Z" onClick={() => undoMerge(t)}>Undo</B>}</div>
}
const merging = () => [...world.tasks.values()].filter((t) => t.state === 'merging' && !t.deleted && (!mine || t.id === mine))
/// The last thing that can still be undone, for Ctrl Z.
export function undoLast(): boolean {
  const t = merging().filter((t) => t.merge && !t.merge.started).sort((a, b) => b.since.localeCompare(a.since))[0], s = told.findLast((x) => x.undo)
  if (s && !(t && Date.parse(t.since) > s.at)) { unsay(s.id); s.undo!() } else if (t) undoMerge(t)
  return !!(s || t)
}
export function Toast() {
  useSignal(sToast); useSignal(sAny); useView(); useUi()
  const el = useRef<HTMLDivElement>(null), was = useRef(new Set<string>()), [done, setDone] = useState<string[]>([]), v = view(), now = merging()
  useEffect(() => {
    // A merge that didn't happen, for example because Savrion closed or a file changed during the check, says why.
    for (const id of was.current) { const t = world.tasks.get(id); if (t && t.state !== 'merging' && t.state !== 'merged' && t.problem) say(t.problem.text) }
    const ready = [...was.current].filter((id) => world.tasks.get(id)?.state === 'merged')
    // A new merge makes the news of the one you undid old.
    for (const x of told) if (x.as === 'merge' && [...world.tasks.values()].some((t) => (t.state === 'merging' || t.state === 'merged') && Date.parse(t.since) > x.at)) unsay(x.id)
    was.current = new Set(now.map((t) => t.id))
    if (!ready.length) return
    // What you marked as read was about what is merged now. Comments you didn't send stay.
    for (const id of ready) { const k = 'review:' + id, m = keep.get<{ comments: unknown[] } | null>(k, null); if (m) keep.set(k, m.comments.length ? { ...m, read: [] } : null) }
    for (const id of ready) speak(`${world.tasks.get(id)!.title} is merged`)
    setDone((d) => [...d, ...ready]); setTimeout(() => setDone((d) => d.filter((x) => !ready.includes(x))), 6000)
  })
  const [seen, setSeen] = useState('')
  // Always right above the message box or the bar at the bottom, so that it never lies over a button you need.
  useLayoutEffect(() => {
    const place = () => {
      const on = document.querySelector('.col.on'), m = (on ?? document.querySelector('.app > main, main.app, .set-page'))?.getBoundingClientRect(), low = (on ?? document).querySelector('.dock, .review > .bar, .start .first-m')?.getBoundingClientRect(), a = el.current!
      a.style.left = `${m?.left ?? 0}px`; a.style.bottom = `${Math.min(innerHeight - 160, low ? innerHeight - low.top + 10 : 24)}px`
      // In the overview the line can be scrolled away, or stand in a project that is hidden.
      setSeen([...document.querySelectorAll<HTMLElement>('[data-merge]')].filter((x) => { const r = x.getBoundingClientRect(); return r.top >= 40 && r.bottom <= innerHeight }).map((x) => x.dataset.merge).join(' '))
    }
    place()
    if (!now.length && !done.length && !told.length) return
    const i = setInterval(place, 150); return () => clearInterval(i)
  })
  const own = (t: Task) => ('task' in v && v.task === t.id) || seen.split(' ').includes(t.id)
  return <><div className="toast-a" ref={el} role="status">{now.filter((t) => !own(t)).map((t) => <Merge key={t.id} t={t} done={false} />)}
    {done.map((id) => world.tasks.get(id)).filter((t): t is Task => t?.state === 'merged' && !own(t)).map((t) => <Merge key={t.id} t={t} done />)}
    {told.map((t) => <Small key={t.id} t={t} />)}</div><Deleting /></>
}
export function Speak() {
  useSignal(sSpeak)
  useEffect(() => {
    // Only what you'd want to know while you are elsewhere: a question, a failure and something that is ready.
    const was = new Map<string, string>(); let first = true
    return sAny.sub(() => { for (const t of world.tasks.values()) { const s = was.get(t.id); if (!first && s !== t.state && (t.state === 'ready' || t.state === 'failed' || t.state === 'question')) sayTask(t); was.set(t.id, t.state) } first = false })
  }, [])
  return <div className="hidden" aria-live="polite">{spoken}</div>
}
const sayTask = (t: Task) => speak(t.state === 'ready' ? `${t.title} is ready` : t.state === 'failed' ? `${t.title} failed` : `${agentName(t.agent)} asks you something in ${t.title}`)

export const keysOpen: { f?: (on: boolean | null) => void } = {}
