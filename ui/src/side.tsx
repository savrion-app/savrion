import './side-shortcuts.css'
import { appShortcut, selectMore } from './command'
import { type KeyboardEvent as Key, memo, type MouseEvent as Click, Suspense, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import { dragChat, SideTop } from './frame'
import { AgentLogo, B, count, cx, Icon, Mark, Menu, type MenuItem } from './kit/kit'
import { Gauge } from './kit/gauge'
import { Planet } from './kit/planet'
import { OverviewNav } from './nav'
import { shownName, shownText } from './shown'
import { agentName, early, elsewhere, keep, needsYou, onMoment, sAny, shelved, Signal, useSignal, useTask, sWorld, useWorld, wins, world } from './store'
import { chosen, laterBox } from './putaway'
import { markOf, remove, rename } from './tasks'
import { accountName, eachAccount, rateKey, type Seen } from './accounts'
import { fullest, limitNow, unknownWhy, usagePeek, usageTitle, useUsageNow } from './usage'
import { part } from './part'
import { away, byTop, CHATS, earlierCutoff, groupOf } from './works'
import { keyOf, listTime, onRight, useSettings } from './theme'
import { spotName } from './spots'
import type { Id, Project, Task, TaskClash } from './types'
import { cols, dragEdge, DUR, go, isLight, move, narrow, openTask, set, sideWidth, unread, useLayer, useMarked, useUi, useView, view } from './ui'

const UpdateLine = part(() => import('./update').then((m) => m.UpdateLine))
const PairNav = part(() => import('./clash').then((m) => m.PairNav)), ClashLine = part(() => import('./clash').then((m) => m.ClashLine))
/// The menus of a task, of a project and of More, and taking a project off the list, read after the first screen.
/// Once read, a right click opens its menu at once.
let menus: typeof import('./side-project') | null = null
export const projectMenu = () => import('./side-project').then((m) => (menus = m))
const later = <T,>(f: (m: typeof import('./side-project')) => T) => (menus ? f(menus) : () => projectMenu().then(f))
const Gone = part(() => projectMenu().then((m) => m.Gone))

/// Everything in the list is one line: the name of a project, a task, or the fold with what is from earlier. So only the lines
/// near the view have to be drawn, however many projects and tasks there are.
/// `sub`: it stands under a line above it, such as two tasks that change the same lines under their clash.
type Line = { k: 'head'; key: string; p: Project | null; folded: boolean } | { k: 'task'; key: Id; t: Id; of: string; sub?: boolean } | { k: 'none' | 'pins'; key: string } | { k: 'later'; key: string; n: number } | { k: 'fold' | 'older'; key: string; n: number; folded: boolean } | { k: 'clash'; key: string; c: TaskClash } | { k: 'less'; key: string; of: string }
// The name it's saved under is older than what it holds.
const EARLIER = ':merged', PINS = ':pins', LATER = ':later', AHEAD = 10
/// A project shows its newest tasks, and the rest stands under Older, which you open yourself. `older:` and the id in the folds
/// means it's open. Fewer than four aren't worth a fold. Six, so that the next projects are in view too, as in Codex and Claude.
const OLDER = 'older:', MOST = 6, FEWEST = 4
/// What needs your eyes now never goes under Older: a question, what failed, what works, and the task that is open.
const up = (t: Task) => t.state === 'question' || t.state === 'failed' || t.state === 'working' || t.state === 'starting'

/// What you folded stays folded. Earlier starts that way.
const folds = { all: new Set(keep.get<string[]>('folded', [EARLIER])) }, sFolds = new Signal()
const fold = (id: string, on = !folds.all.has(id)) => { if (on) folds.all.add(id); else folds.all.delete(id); keep.set('folded', [...folds.all]); sFolds.fire() }

/// The tasks you selected with Ctrl or Shift, and the one a Shift click counts from.
const picks = { all: new Set<Id>(), from: '' }, sPicks = new Signal()
const pick = (ids: Iterable<Id>) => { picks.all = new Set(ids); sPicks.fire() }
const picked = () => [...picks.all].map((id) => world.tasks.get(id)).filter((t): t is Task => !!t && !t.deleted)
chosen.all = picked

/// Text you wrote and didn't send, per task. It's read when you go to another screen, because only then it can have changed.
const drafts = () => { const s = new Set<string>(); for (let i = 0; i < localStorage.length; i++) { const k = localStorage.key(i)!; if (k.startsWith('draft:')) s.add(k.slice(6).replace(/:(files|follow)$/, '')) } return s }

/// The list as it stands now, for selecting from one task to another.
const drawn = { all: [] as Line[] }
function useLines(now: Id | null): Line[] {
  const w = useWorld(); useSignal(sAny); useSignal(sFolds)
  // What a task is called or does doesn't change the list. So it's only made again when one comes, goes, or moves to Earlier.
  const at = Date.now(), cutoff = earlierCutoff(at)
  // What starts to work or asks something comes out from under Older, so that list is made again then too.
  let stamp = '', off = 0, ups = ''; const old = new Set<Id>(); for (const t of w.tasks.values()) if (t.deleted) stamp += 'x'; else if (shelved(t)) { off++; stamp += 'y' } else if (t.put.pinned) stamp += 'z'; else if (away(t, now, at, cutoff)) { old.add(t.id); stamp += t.id + ' ' } else if (up(t)) ups += t.id + ' '
  const groups = useMemo(() => groupsOf(w, old), [w.projects, w.tasks, sWorld.v, w.tasks.size, stamp])
  // Switching between expanded groups only changes the highlight. Keep the rows and their height offsets.
  const active = now ? w.tasks.get(now) : null
  const reveal = revealed(active ?? null, groups, old)
  return useMemo(() => sidebarLines(w, groups, off, reveal), [groups, off, reveal, sFolds.v, ups])
}
/// The open chat, when it stands under something that is folded: then it's shown anyway. Null: it stands in its own place.
function revealed(active: Task | null, groups: Map<Id, Task[]>, old: Set<Id>): Id | null {
  const mine = active && !active.put.pinned && !old.has(active.id) ? groups.get(groupOf(active)) : undefined, deep = !!mine && mine.length >= MOST + FEWEST && !folds.all.has(OLDER + groupOf(active!)) && mine.indexOf(active!) >= MOST
  return active && !active.put.pinned && (deep || folds.all.has(old.has(active.id) ? EARLIER : groupOf(active))) ? active.id : null
}
function groupsOf(w: typeof world, old: Set<Id>) {
  const all = new Map<Id, Task[]>([...w.projects.keys(), CHATS, EARLIER, PINS].map((id) => [id, []]))
  for (const t of w.tasks.values()) if (!t.deleted && !shelved(t)) all.get(t.put.pinned ? PINS : old.has(t.id) ? EARLIER : groupOf(t))?.push(t)
  for (const l of all.values()) l.sort(byTop)
  return all
}
function sidebarLines(w: typeof world, groups: Map<Id, Task[]>, off: number, now: Id | null): Line[] {
  // A project with only tasks from earlier isn't empty, it's calm. Then it says nothing.
  const busyOnce = new Set([...groups.get(EARLIER)!, ...groups.get(PINS)!].map((t) => t.project))
  const out: Line[] = [], put = (of: string, folded: boolean) => { for (const t of groups.get(of) ?? []) if (!folded || t.id === now) out.push({ k: 'task', key: t.id, t: t.id, of }) }
  // Two tasks that change the same lines stand together under their clash, until you chose which goes first.
  const clashes = (w.clashes ?? []).filter((c) => !c.first)
  const project = (of: string, folded: boolean) => {
    const list = groups.get(of) ?? []
    if (folded || list.length < MOST + FEWEST) {
      if (folded || !clashes.length) return put(of, folded)
    }
    const pair = new Map<Id, TaskClash>(); for (const c of clashes) if (c.project === of) for (const x of c.tasks) pair.set(x, c)
    const long = list.length >= MOST + FEWEST, shown: Task[] = [], older: Task[] = []
    for (const t of list) (!long || shown.length < MOST || t.id === now || up(t) || pair.has(t.id) ? shown : older).push(t)
    const done = new Set<Id>(), one = (t: Task, sub = false) => { done.add(t.id); out.push(sub ? { k: 'task', key: t.id, t: t.id, of, sub } : { k: 'task', key: t.id, t: t.id, of }) }
    for (const t of shown) {
      if (done.has(t.id)) continue
      const c = pair.get(t.id), both = c ? list.filter((x) => c.tasks.includes(x.id)) : []
      // A task can clash with two others, and the engine keeps one clash per pair. It stands under the first of them only, so that
      // no task is in the list twice: the next clash shows the rest.
      const rest = both.filter((x) => !done.has(x.id))
      if (both.length > 1 && rest.length) { out.push({ k: 'clash', key: 'clash:' + c!.id, c: c! }); for (const x of rest) one(x, true) } else one(t)
    }
    if (older.length) { const open = folds.all.has(OLDER + of); out.push({ k: 'older', key: OLDER + of, n: older.length, folded: !open }); if (open) { for (const t of older) one(t); if (older.length > 8) out.push({ k: 'less', key: 'less:' + of, of }) } }
  }
  if (groups.get(PINS)!.length) { out.push({ k: 'pins', key: PINS }); put(PINS, false) }
  // Chats without a folder stand where the newest of them belongs between the projects, and are only there when there are any.
  const chats = groups.get(CHATS)!, used = chats[0]?.created ?? ''
  const own = () => { const folded = folds.all.has(CHATS); out.push({ k: 'head', key: CHATS, p: null, folded }); project(CHATS, folded) }
  let said = !chats.length
  for (const p of [...w.projects.values()].sort((a, b) => b.used.localeCompare(a.used))) {
    const folded = folds.all.has(p.id)
    if (!said && used > p.used) { said = true; own() }
    out.push({ k: 'head', key: p.id, p, folded }); project(p.id, folded)
    if (!folded && !groups.get(p.id)?.length && !busyOnce.has(p.id)) out.push({ k: 'none', key: 'none' + p.id })
  }
  if (!said) own()
  const n = groups.get(EARLIER)!.length, folded = folds.all.has(EARLIER)
  if (n) { out.push({ k: 'fold', key: EARLIER, n, folded }); put(EARLIER, folded) }
  if (off) out.push({ k: 'later', key: LATER, n: off })
  // Nothing at all yet: the list stays empty. A folder is chosen in the box, under it.
  return out
}

/// A clash stands in the list, above its tasks, when both are there in an open project. Otherwise it stays on top.
const nested = (c: TaskClash) => !folds.all.has(c.project) && c.tasks.filter((id) => { const t = world.tasks.get(id); return t && !t.deleted && !shelved(t) && !t.put.pinned && groupOf(t) === c.project }).length > 1

type Do = { open: (e: Click, id: Id) => void; menu: (items: MenuItem[] | (() => Promise<MenuItem[]>), e: Click, label?: string) => void; task: (id: Id, e: Click) => void; project: (p: Project, e: Click) => void }
/// The chats in the order of the list, also when the sidebar is hidden or shows the projects, so it's made when a key asks for it.
chosen.order = () => {
  const v = view(), now = 'task' in v ? v.task : null, at = Date.now(), cutoff = earlierCutoff(at), old = new Set<Id>()
  for (const t of world.tasks.values()) if (!t.deleted && !shelved(t) && !t.put.pinned && away(t, now, at, cutoff)) old.add(t.id)
  const groups = groupsOf(world, old)
  return sidebarLines(world, groups, 0, revealed((now && world.tasks.get(now)) || null, groups, old)).flatMap((l) => (l.k === 'task' ? [l.t] : []))
}

/// What its agent started and that still runs, such as a website.
const goesOn = (t: Task) => { const on = t.programs?.filter((p) => p.state === 'running') ?? []; return on.length ? `Running: ${on.map((p) => p.name).join(', ')}` : '' }
/// What a row says that can change by something else than its own task, such as the time. The same words mean nothing to draw again:
/// while agents work, every step of one of them comes by here.
const saysOf = (id: Id) => { const t = world.tasks.get(id), you = !!t && needsYou(t); return t ? `${you} ${unread(t)} ${you ? listTime(t.since) : ''}` : '' }
const Item = memo(({ id, tab, sel, draft, sub, it }: { id: Id; tab: boolean; sel: boolean; draft: boolean; sub?: boolean; tick: number; it: Do }) => {
  const t = useTask(id), v = useMarked(); useSyncExternalStore(sAny.sub, () => saysOf(id)); useSignal(wins.s); useSettings()
  if (!t) return null
  const on = 'task' in v && v.task === id, you = needsYou(t), news = !on && unread(t)
  return <button type="button" data-key={id} tabIndex={tab ? 0 : -1} className={cx('nav task', on && 'on', !on && cols().includes(id) && 'by', you && 'you', sel && 'sel', sub && 'sub')} aria-current={on || undefined} aria-selected={sel || undefined} title={t.title} onPointerDown={(e) => dragChat(e, id)} onClick={(e) => it.open(e, id)} onContextMenu={(e) => it.task(id, e)}>
    {/* The title is read first, then how it's doing; the mark still stands in front (style.css). */}
    <span dir="auto">{t.title}</span><i className="st">{' '}<Mark s={markOf(t)} /></i>{draft && !on && <Icon n="pencil" z={13} label="Text you didn’t send yet" />}{t.subagents > 0 && <small className="subs-c" title={`${count(t.subagents, 'subagent')} working`} aria-label={`${count(t.subagents, 'subagent')} working`}><Icon n="bot" z={13} />{t.subagents}</small>}{t.spot && <Icon n={t.spot.kind === 'cloud' ? 'globe' : 'monitor'} z={13} label={t.spot.kind === 'cloud' ? 'Runs in the cloud' : `Runs on ${spotName(t.spot)}`} />}{elsewhere(id) && <Icon n="external-link" z={13} label="In its own window" />}{goesOn(t) && <small className="subs-c" title={goesOn(t)}><Icon n="globe" z={13} label={goesOn(t)} /></small>}{news && <i className="new" role="img" aria-label="New" />}{you && <small>{listTime(t.since)}</small>}</button>
})
/// How many tasks of each project need you. Counted once for all of them after a change, not once for each folded project.
const needs = { v: -1, all: new Map<Id, number>() }
function needIn(group: Id) {
  const v = sAny.v + sWorld.v
  if (needs.v !== v) { needs.v = v; needs.all = new Map(); for (const t of world.tasks.values()) if (needsYou(t)) { const g = groupOf(t); needs.all.set(g, (needs.all.get(g) ?? 0) + 1) } }
  return needs.all.get(group) ?? 0
}
const Head = memo(({ l, tab, it }: { l: Line & { k: 'head' }; tab: boolean; it: Do }) => {
  const { p, folded } = l, name = p ? shownText(p.name) : 'Chats', n = useSyncExternalStore(sAny.sub, () => (folded ? needIn(l.key) : 0))
  return <h2 onContextMenu={p ? (e) => it.project(p, e) : undefined}>
    <button type="button" className="side-p" data-key={l.key} tabIndex={tab ? 0 : -1} aria-expanded={!folded} title={p ? shownName(p.folder) : 'Without a folder'} onClick={() => fold(l.key)}><Icon n={!p ? 'message-square' : folded ? 'folder' : 'folder-open'} z={18} className="lead" /><span dir="auto">{name}</span><Icon n="chevron-right" z={12} className="tw" /></button>
    <B k="gho" h={26} tabIndex={-1} icon="plus" lab={p ? `New task in ${name}` : 'New chat without a folder'} onClick={() => go({ at: 'new', project: p?.id ?? '' })} />{p && <B k="gho" h={26} tabIndex={-1} icon="ellipsis" lab={`More for ${name}`} aria-haspopup="menu" onClick={(e) => it.project(p, e)} />}
    {n > 0 && <small aria-label={n === 1 ? '1 needs you' : `${n} need you`}><Mark s="ask" z={13} />{n > 99 ? '99+' : n}</small>}</h2>
})

function List({ it, cur, setCur }: { it: Do; cur: string; setCur: (key: string) => void }) {
  const v = useView(), u = useUi(), now = 'task' in v ? v.task : null, lines = useLines(now), sel = picks.all
  useSignal(sPicks); drawn.all = lines
  const el = useRef<HTMLElement>(null), [tall, setTall] = useState({ head: 42, task: 30, none: 28, fold: 32, pins: 32, later: 32, older: 30, clash: 30, less: 30 }), [r, setR] = useState({ from: 0, to: 60 }), [tick, setTick] = useState(0)
  const [text, setText] = useState(drafts)
  useEffect(() => { const i = setInterval(() => setTick((n) => n + 1), 30_000); return () => clearInterval(i) }, [])
  useEffect(() => setText(drafts()), [v])
  // Lines that came since the last list, such as a new task or what a fold opens, rise into place. Only for a moment: a line that
  // scrolls into view later just stands there.
  const seen = useRef<{ keys: Set<string> | null; fresh: Set<string>; at: number }>({ keys: null, fresh: new Set(), at: 0 })
  useMemo(() => { const s = seen.current, keys = new Set(lines.map((l) => l.key)); s.fresh = s.keys ? new Set(lines.filter((l) => !s.keys!.has(l.key) && !early.was.has(l.key)).map((l) => l.key)) : new Set(); s.keys = keys; s.at = performance.now() }, [lines])
  const rise = performance.now() - seen.current.at < 400 ? seen.current.fresh : null
  const n = lines.length, pos = useMemo(() => { const p = new Float64Array(n + 1); for (let i = 0; i < n; i++) p[i + 1] = p[i] + tall[lines[i].k]; return p }, [lines, tall])
  const find = (y: number) => { let a = 0, b = n; while (a < b) { const m = (a + b) >> 1; if (pos[m + 1] <= y) a = m + 1; else b = m } return a }
  const look = useRef(() => {}); look.current = () => {
    const b = el.current!
    for (const k of Object.keys(tall) as (keyof typeof tall)[]) {
      // The first line has no room above it, so it isn't the one to measure.
      const e = b.querySelector<HTMLElement>(`[data-line=${k}]:not([data-i="0"])`), h = e?.getBoundingClientRect().height
      if (h && Math.abs(h - tall[k]) > 0.3) { setTall({ ...tall, [k]: h }); return }
    }
    // The edges fade only where there is more to scroll to.
    b.classList.toggle('less', b.scrollTop > 2); b.classList.toggle('more', b.scrollTop + b.clientHeight < b.scrollHeight - 2)
    const step = (i: number) => Math.floor(i / AHEAD) * AHEAD, from = Math.max(0, step(find(b.scrollTop)) - AHEAD), to = Math.min(n, step(find(b.scrollTop + b.clientHeight)) + 2 * AHEAD)
    if (from !== r.from || to !== r.to) setR({ from, to })
  }
  // Only when the lines or their range changed: measuring makes the browser lay out the whole window at once, and while an agent
  // writes the sidebar is drawn again often. A new size of the list (also of the text) and scrolling look by themselves.
  const looked = useRef<unknown[]>([])
  useLayoutEffect(() => { const k = [lines, tall, r]; if (k.some((x, i) => x !== looked.current[i])) { looked.current = k; look.current() } })
  useEffect(() => {
    const f = () => look.current(), b = el.current!, ro = new ResizeObserver(f)
    ro.observe(b); b.addEventListener('scroll', f, { passive: true })
    return () => { ro.disconnect(); b.removeEventListener('scroll', f) }
  }, [])
  const show = (key: string) => { const i = lines.findIndex((l) => l.key === key), b = el.current!; if (i < 0) return; const y = pos[i], h = pos[i + 1] - y, edge = tall.task; if (y - edge < b.scrollTop) b.scrollTop = Math.max(0, y - edge); else if (y + h + edge > b.scrollTop + b.clientHeight) b.scrollTop = y + h + edge - b.clientHeight }
  // The task that is open is always in view, also when it opened from somewhere else.
  const there = !!now && lines.some((l) => l.key === now)
  useLayoutEffect(() => { if (now && there) { show(now); setCur(now) } }, [now, there, u.side, tall])
  const wants = useRef(''), focus = (key: string) => { setCur(key); wants.current = key; show(key) }
  // Opening Older brings its first tasks into view, gliding, while Older itself stays on screen.
  const opened = useRef(''), older = (key: string, open: boolean) => { fold(key, open); if (open) opened.current = key }
  useLayoutEffect(() => {
    const i = opened.current ? lines.findIndex((l) => l.key === opened.current) : -1, b = el.current!
    if (i < 0 || lines[i].k !== 'older' || lines[i].folded) return
    opened.current = ''
    const end = pos[Math.min(n, i + 6)] + 44, top = Math.min(pos[i] - tall.task, end - b.clientHeight)
    if (end > b.scrollTop + b.clientHeight && top > b.scrollTop) b.scrollTo({ top, behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth' })
  })
  useLayoutEffect(() => {
    const b = el.current!
    if (wants.current) { const e = b.querySelector<HTMLElement>(`[data-key="${CSS.escape(wants.current)}"]`); if (e) { wants.current = ''; e.focus({ preventScroll: true }) } }
  })
  // When the line with the focus scrolls away, the list keeps it, so that the arrows still work.
  const had = useRef(false)
  useLayoutEffect(() => { if (had.current && document.activeElement === document.body) el.current!.focus({ preventScroll: true }); had.current = el.current!.contains(document.activeElement) })

  const key = (e: Key) => {
    if (!appShortcut(e.nativeEvent) || e.ctrlKey || e.altKey) return
    const i = Math.max(0, lines.findIndex((l) => l.key === cur)), l = lines[i]
    if (!l) return
    const id = l.k === 'task' ? l.of : l.k === 'clash' ? l.c.project : l.key, can = (x: Line | undefined) => !!x && x.k !== 'none' && x.k !== 'pins'
    const step = (d: 1 | -1, far = 1) => { let j = i; for (let k = 0; k < far; k++) { let x = j + d; while (lines[x] && !can(lines[x])) x += d; if (!lines[x]) break; j = x } return j }
    const page = Math.max(1, Math.floor(el.current!.clientHeight / tall.task) - 2)
    const to = e.key === 'ArrowDown' ? step(1) : e.key === 'ArrowUp' ? step(-1) : e.key === 'PageDown' ? step(1, page) : e.key === 'PageUp' ? step(-1, page) : e.key === 'Home' ? 0 : e.key === 'End' ? lines.findLastIndex(can) : -1
    if (to >= 0) {
      if (e.shiftKey && lines[to].k === 'task') { if (!picks.all.size || !picks.from) picks.from = l.k === 'task' ? l.key : lines[to].key; range(lines[to].key) }
      focus(lines[to].key)
    } else if (e.key === 'ArrowLeft') { if (l.k === 'task' || l.k === 'clash') { if (id !== PINS) focus(l.k === 'task' && l.sub ? lines.slice(0, i).findLast((x) => x.k === 'clash')!.key : id) } else if (l.k === 'older') older(id, false); else if (l.k === 'less') { older(OLDER + l.of, false); focus(OLDER + l.of) } else if (l.k !== 'later') fold(id, true) }
    else if (e.key === 'ArrowRight' && (l.k === 'head' || l.k === 'fold')) fold(id, false)
    else if (e.key === 'ArrowRight' && l.k === 'older') older(id, true)
    else if (e.key === 'Delete' && l.k === 'task') remove(picks.all.size > 1 && picks.all.has(l.key) ? picked() : [world.tasks.get(l.key)!])
    else if (e.key === 'F2' && l.k === 'task') rename(world.tasks.get(l.key)!)
    else if (e.key === 'Enter' && e.target === el.current) el.current!.querySelector<HTMLElement>(`[data-key="${CSS.escape(cur)}"]`)?.click()
    else return
    e.preventDefault(); e.stopPropagation()
  }
  const at = lines.some((l) => l.key === cur) ? cur : lines[0]?.key, from = Math.min(r.from, n), to = Math.min(r.to, n)
  const row = (l: Line) => {
    const tab = l.key === at
    switch (l.k) {
      case 'head': return <Head l={l} tab={tab} it={it} />
      case 'task': return <Item id={l.t} tab={tab} sel={sel.has(l.t)} draft={text.has(l.t)} sub={l.sub} tick={tick} it={it} />
      case 'clash': return <Suspense fallback={<div className="nav cl-nav cl-head"><i className="i" /><span>Both change the same lines</span></div>}><ClashLine c={l.c} tab={tab} sub /></Suspense>
      case 'older': return <button type="button" className="nav quiet older" data-key={l.key} tabIndex={tab ? 0 : -1} aria-expanded={!l.folded} title={l.folded ? `${count(l.n, 'more task')} of this project, from before` : 'Show only the newest'} onClick={() => older(l.key, l.folded)}><Icon n="chevron-right" className="tw" /><span>Older</span><small>{l.n.toLocaleString('en')}</small></button>
      case 'less': return <button type="button" className="nav quiet older less" data-key={l.key} tabIndex={tab ? 0 : -1} title="Fold the older tasks again" onClick={() => { older(OLDER + l.of, false); focus(OLDER + l.of) }}><Icon n="chevron-right" className="tw" /><span>Show only the newest</span></button>
      case 'pins': return <h2><span className="side-p"><span>Pinned</span></span></h2>
      case 'later': return <button type="button" className="nav quiet" data-key={l.key} tabIndex={tab ? 0 : -1} aria-haspopup="dialog" title="Put away, or in the archive" onClick={() => laterBox.open([])}><Icon n="clock" z={18} /><span>Later</span><small>{l.n}</small></button>
      case 'none': return <p className="none"><span>No tasks yet</span><B k="gho" h={24} icon="plus" tabIndex={-1} onClick={() => go({ at: 'new', project: l.key.slice(4) })}>New task</B></p>
      case 'fold': return <button type="button" className="nav quiet" data-key={l.key} tabIndex={tab ? 0 : -1} aria-expanded={!l.folded} title="Finished on another day, and you looked at it. Write in one and it’s back on top" onClick={() => fold(EARLIER)}><Icon n="chevron-right" className="tw" /><span>Earlier</span><small>{l.n}</small></button>
    }
  }
  return (
    <nav ref={el} className="side-l" aria-label="Your tasks" tabIndex={-1} onKeyDown={key} onFocus={(e) => { const k = (e.target as HTMLElement).dataset.key; if (k && k !== cur) setCur(k) }}>
      <div style={{ paddingTop: pos[from], paddingBottom: pos[n] - pos[to] }}>{lines.slice(from, to).map((l, i) => <div key={l.key} data-line={l.k} data-i={from + i} data-new={rise?.has(l.key) || undefined}>{row(l)}</div>)}</div>
      <Horizon />
    </nav>
  )
}
/// Selects everything between the one you started from and this one, as you see them.
function range(to: Id) {
  const ids = drawn.all.flatMap((l) => (l.k === 'task' ? [l.key] : [])), a = ids.indexOf(picks.from), b = ids.indexOf(to)
  pick(a < 0 ? [to] : ids.slice(Math.min(a, b), Math.max(a, b) + 1))
}
export const ProjectFilter = part(() => import('./project-filter').then((m) => m.ProjectFilter))
function Projects() {
  return <nav className="side-l" aria-label="Projects"><Suspense fallback={null}><ProjectFilter /></Suspense><Horizon /></nav>
}
/// How much of a plan is used, as a gauge, and only what matters next to it: when it runs out, or that it's used up. Pointing
/// at it shows the number and the time until it starts again. A plan without a number says so, instead of leaving the row out.
/// The words come from the same place as the Usage page. The name read out starts with the words you see (a11y.mjs).
function Usage({ a }: { a: Seen }) {
  useUsageNow()
  const l = fullest(a), why = l ? null : unknownWhy(a), [, look] = useState(0)
  const name = a.account || a.usual ? `${agentName(a.kind)}, ${accountName(a.kind, a.account)}` : agentName(a.kind)
  // Only what is connected. How to install one or sign in is on the New task page and in Settings, Agents and models.
  if (!a.found || a.signed_in === false) return null
  if (!l && !why) return null
  if (!l) return <button type="button" onClick={() => go({ at: 'settings', page: 'usage' })} aria-label={`${name}, usage not known. ${why}. Open usage`} className="nav use unknown" title={why!}>
    <i className="use-mark"><Gauge p={null} z={22} /><AgentLogo a={a.kind} z={12} /></i><span title={name}>{name}</span>{' '}<small>Not known</small></button>
  const u = limitNow(rateKey(a), l), details = usageTitle(a)
  return <button type="button" onClick={() => go({ at: 'settings', page: 'usage' })} onPointerEnter={() => look((x) => x + 1)} aria-label={`${name}, ${u.short || u.line}. ${details}. Open usage`} className={cx('nav use', u.tone && 'tight')} title={details}>
    <i className="use-mark"><Gauge p={u.pct} z={22} /><AgentLogo a={a.kind} z={12} /></i><span title={name}>{name}</span>{u.short && <>{' '}<small className="use-w">{u.short}</small></>}<small className="use-peek" aria-hidden>{usagePeek(l)}</small></button>
}
/// Turns a little after every finished step, and brightens once when something is ready.
function Horizon() {
  useUi()
  const el = useRef<HTMLDivElement>(null), at = useRef(-13), light = isLight()
  useEffect(() => {
    const turn = () => { const t = el.current?.querySelector<HTMLElement>('.turn'); if (t) t.style.transform = `rotate(${at.current}deg)` }
    turn()
    onMoment.step = () => { at.current = at.current >= 0 ? -13 : Math.min(0, at.current + 3.5); turn() }
    onMoment.ready = () => { at.current = 0; turn(); move(el.current, [{ filter: 'brightness(1)' }, { filter: 'brightness(1.6)' }, { filter: 'brightness(1)' }], 1600) }
    return () => { onMoment.step = onMoment.ready = undefined }
  }, [light])
  // The new task screen has a planet of its own. One is enough.
  const { planet } = useSettings(), v = useView(), own = planet !== 'both' || v.at === 'new'
  return <div ref={el} className="horizon" aria-hidden>{!own && <div><Planet id="hz" w={296} h={300} top={176} R={640} cx={130} sx={204} k={light ? 1.12 : 1} light={light} /></div>}</div>
}

export function Sidebar() {
  const w = useWorld(), v = useView(), over = narrow(), marked = useMarked().at, listed = !(v.at === 'overview' || v.at === 'pulls' || v.at === 'issues'); useUi(); useSignal(sPicks); useSignal(sFolds)
  const [menu, setMenu] = useState<{ items: MenuItem[]; label?: string; x: number; y: number } | null>(null), [gone, setGone] = useState<Project | null>(null), [cur, setCur] = useState('')
  const el = useRef<HTMLElement>(null), n = picked().length
  useSignal(sWorld)
  useLayer(() => set('over', null), over)
  useLayer(() => pick([]), n > 0, true)
  useEffect(() => () => pick([]), [])
  // It comes in from its own side, and its edge grows the other way on the right.
  const out = onRight() ? -1 : 1
  useLayoutEffect(() => { if (over) move(el.current, [{ transform: `translateX(${-40 * out}px)`, opacity: 0 }, {}], DUR.base) }, [])
  /// `items` can come a moment later, from a file of their own. The place is taken at once, from the click.
  const open = (items: MenuItem[] | (() => Promise<MenuItem[]>), e: Click, label?: string) => {
    e.preventDefault(); const r = e.currentTarget.getBoundingClientRect(), key = e.type !== 'contextmenu' || (!e.clientX && !e.clientY)
    const at = { label, x: key ? r.left + (e.type === 'contextmenu' ? 40 : 0) : e.clientX, y: key ? r.bottom + 4 : e.clientY }
    if (Array.isArray(items)) setMenu({ items, ...at }); else void items().then((l) => { if (l.length) setMenu({ items: l, ...at }) })
  }
  const it = useRef<Do>(null!); it.current ??= {
    menu: open,
    open: (e, id) => {
      const t = world.tasks.get(id)!
      if (selectMore(e)) { const s = new Set(picks.all); if (!s.delete(id)) s.add(id); picks.from = id; pick(s) }
      else if (e.shiftKey) { const v = view(); if (!picks.from && 'task' in v) picks.from = v.task; range(id) }
      else { pick([]); picks.from = id; openTask(t) }
    },
    task: (id, e) => { const all = picks.all.has(id) ? picked() : [world.tasks.get(id)!]; if (!picks.all.has(id)) pick([]); open(later((m) => m.taskItems(all)), e, all.length > 1 ? count(all.length, 'task') : undefined) },
    project: (p, e) => open(later((m) => m.projectItems(p, setGone)), e),
  }
  return <>
    {over && <div className="scrim side" onPointerDown={() => set('over', null)} />}
    <aside ref={el} className={cx('side', over && 'over')} aria-label="Tasks" data-part="side" onPointerEnter={menus ? undefined : () => void projectMenu()} onFocus={menus ? undefined : () => void projectMenu()}>
      {!over && <div className="grip right" role="separator" aria-orientation="vertical" aria-label="Width of the sidebar" aria-valuenow={Math.round(sideWidth())} aria-valuemin={220} aria-valuemax={520} tabIndex={0} onPointerDown={(e) => { const w = sideWidth(), k = e.currentTarget.parentElement!.offsetWidth / w; dragEdge(e, 'sideW', (d) => Math.min(520, Math.max(220, w + (out * d) / k))) }} onDoubleClick={() => set('sideW', null)}
        onKeyDown={(e) => { const d = (e.key === 'ArrowLeft' ? -24 : e.key === 'ArrowRight' ? 24 : 0) * out; if (d) { e.preventDefault(); set('sideW', Math.min(520, Math.max(220, sideWidth() + d))) } }} />}
      <SideTop />
      <button type="button" className={cx('nav', marked === 'new' && 'on')} aria-current={marked === 'new' || undefined} onClick={() => go({ at: 'new' })}><Icon n="square-pen" z={18} /><span>New task</span><small>{keyOf('new')}</small></button>
      <OverviewNav />{w.clashes.length > 0 && <Suspense fallback={null}><PairNav skip={listed ? nested : undefined} /></Suspense>}
      <button type="button" className={cx('nav side-plugins', marked === 'plugins' && 'on')} aria-current={marked === 'plugins' || undefined} onClick={() => go({ at: 'plugins' })}><Icon n="blocks" z={18} /><span>Plugins</span></button>
      <button type="button" className="nav side-more" aria-haspopup="menu" onClick={(e) => open(later((m) => m.moreItems()), e)}><Icon n="ellipsis" z={18} /><span>More</span></button>
      {listed ? <List it={it.current} cur={cur} setCur={setCur} /> : <Projects />}
      <div className="side-b">
        <Suspense fallback={null}><UpdateLine /></Suspense>
        {n > 0 && <div className="nav picks" role="status"><span>{n} selected</span><B k="gho" h={26} keys="Esc" onClick={() => pick([])}>Clear</B><B k="gho" h={26} icon="ellipsis" lab="What to do with them" aria-haspopup="menu" onClick={(e) => open(later((m) => m.taskItems(picked())), e, count(n, 'task'))} /></div>}
        {w.agents.flatMap(eachAccount).map((a) => <Usage key={rateKey(a)} a={a} />)}<button type="button" className={cx('nav', marked === 'settings' && 'on')} onClick={() => go({ at: 'settings', page: 'look' })}><Icon n="settings" z={18} /><span>Settings</span><small>{keyOf('settings')}</small></button></div>
    </aside>
    {menu && <Menu className="at" style={{ left: menu.x, top: menu.y }} label={menu.label ?? 'More'} head={menu.label && <div className="menu-h">{menu.label}</div>} items={menu.items} close={() => setMenu(null)} />}
    {gone && <Suspense fallback={null}><Gone p={gone} close={() => setGone(null)} /></Suspense>}
  </>
}
