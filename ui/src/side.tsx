import './side-shortcuts.css'
import { appShortcut, selectMore } from './command'
import { type KeyboardEvent as Key, memo, type MouseEvent as Click, Suspense, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { openChecks } from './checks-open'
import { openSetup } from './setup-open'
import { tell } from './ask'
import { dragChat, SideTop } from './frame'
import { B, count, cx, Dialog, Icon, Mark, Menu, type MenuItem, Meter } from './kit/kit'
import { Planet } from './kit/planet'
import { copy } from './md'
import { OverviewNav } from './nav'
import { shownName, shownText } from './shown'
import { agentName, elsewhere, keep, needsYou, onMoment, sAny, shell, shelved, Signal, useSignal, useTask, sWorld, useWorld, wins, world } from './store'
import { chosen, laterBox } from './putaway'
import { markOf, remove, rename, taskItems } from './tasks'
import { accountName, eachAccount, rateKey, type Seen } from './accounts'
import { planNow, usageTitle } from './usage'
import { part } from './part'
import { away, byTop, CHATS, earlierCutoff, getNew, groupOf } from './works'
import { keyOf, listTime, onRight, useSettings } from './theme'
import type { Id, Problem, Project, Task } from './types'
import { cols, dragEdge, go, isLight, move, narrow, openTask, readTo, say, set, sideWidth, unread, useLayer, useUi, useView, view } from './ui'

const UpdateLine = part(() => import('./update').then((m) => m.UpdateLine))
const PairNav = part(() => import('./clash').then((m) => m.PairNav))

/// Everything in the list is one line: the name of a project, a task, or the fold with what is from earlier. So only the lines
/// near the view have to be drawn, however many projects and tasks there are.
type Line = { k: 'head'; key: string; p: Project | null; folded: boolean } | { k: 'task'; key: Id; t: Id; of: string } | { k: 'none' | 'pins'; key: string } | { k: 'later'; key: string; n: number } | { k: 'fold'; key: string; n: number; folded: boolean }
// The name it's saved under is older than what it holds.
const EARLIER = ':merged', PINS = ':pins', LATER = ':later', AHEAD = 10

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
  let stamp = '', off = 0; const old = new Set<Id>(); for (const t of w.tasks.values()) if (t.deleted) stamp += 'x'; else if (shelved(t)) { off++; stamp += 'y' } else if (t.put.pinned) stamp += 'z'; else if (away(t, now, at, cutoff)) { old.add(t.id); stamp += t.id + ' ' }
  const groups = useMemo(() => {
    const all = new Map<Id, Task[]>([...w.projects.keys(), CHATS, EARLIER, PINS].map((id) => [id, []]))
    for (const t of w.tasks.values()) if (!t.deleted && !shelved(t)) all.get(t.put.pinned ? PINS : old.has(t.id) ? EARLIER : groupOf(t))?.push(t)
    for (const l of all.values()) l.sort(byTop)
    return all
  }, [w.projects, w.tasks, sWorld.v, w.tasks.size, stamp])
  // Switching between expanded groups only changes the highlight. Keep the rows and their height offsets.
  const active = now ? w.tasks.get(now) : null
  const reveal = active && !active.put.pinned && folds.all.has(old.has(active.id) ? EARLIER : groupOf(active)) ? active.id : null
  return useMemo(() => sidebarLines(w, groups, off, reveal), [groups, off, reveal, sFolds.v])
}
function sidebarLines(w: typeof world, groups: Map<Id, Task[]>, off: number, now: Id | null): Line[] {
  // A project with only tasks from earlier isn't empty, it's calm. Then it says nothing.
  const busyOnce = new Set([...groups.get(EARLIER)!, ...groups.get(PINS)!].map((t) => t.project))
  const out: Line[] = [], put = (of: string, folded: boolean) => { for (const t of groups.get(of) ?? []) if (!folded || t.id === now) out.push({ k: 'task', key: t.id, t: t.id, of }) }
  if (groups.get(PINS)!.length) { out.push({ k: 'pins', key: PINS }); put(PINS, false) }
  // Chats without a folder stand where the newest of them belongs between the projects, and are only there when there are any.
  const chats = groups.get(CHATS)!, used = chats[0]?.created ?? ''
  const own = () => { const folded = folds.all.has(CHATS); out.push({ k: 'head', key: CHATS, p: null, folded }); put(CHATS, folded) }
  let said = !chats.length
  for (const p of [...w.projects.values()].sort((a, b) => b.used.localeCompare(a.used))) {
    const folded = folds.all.has(p.id)
    if (!said && used > p.used) { said = true; own() }
    out.push({ k: 'head', key: p.id, p, folded }); put(p.id, folded)
    if (!folded && !groups.get(p.id)?.length && !busyOnce.has(p.id)) out.push({ k: 'none', key: 'none' + p.id })
  }
  if (!said) own()
  const n = groups.get(EARLIER)!.length, folded = folds.all.has(EARLIER)
  if (n) { out.push({ k: 'fold', key: EARLIER, n, folded }); put(EARLIER, folded) }
  if (off) out.push({ k: 'later', key: LATER, n: off })
  return out
}

type Do = { open: (e: Click, id: Id) => void; menu: (items: MenuItem[], e: Click, label?: string) => void; task: (id: Id, e: Click) => void; project: (p: Project, e: Click) => void }
/// What its agent started and that still runs, such as a website.
const goesOn = (t: Task) => { const on = t.programs?.filter((p) => p.state === 'running') ?? []; return on.length ? `Running: ${on.map((p) => p.name).join(', ')}` : '' }
const Item = memo(({ id, tab, sel, draft, it }: { id: Id; tab: boolean; sel: boolean; draft: boolean; tick: number; it: Do }) => {
  const t = useTask(id), v = useView(); useSignal(sAny); useSignal(wins.s)
  if (!t) return null
  const on = 'task' in v && v.task === id, you = needsYou(t), news = !on && unread(t)
  return <button type="button" data-key={id} tabIndex={tab ? 0 : -1} className={cx('nav task', on && 'on', !on && cols().includes(id) && 'by', you && 'you', sel && 'sel')} aria-current={on || undefined} aria-selected={sel || undefined} title={t.title} onPointerDown={(e) => dragChat(e, id)} onClick={(e) => it.open(e, id)} onContextMenu={(e) => it.task(id, e)}>
    <Mark s={markOf(t)} /><span dir="auto">{t.title}</span>{draft && !on && <Icon n="pencil" z={13} label="Text you didn’t send yet" />}{t.subagents > 0 && <small className="subs-c" title={`${count(t.subagents, 'subagent')} working`} aria-label={`${count(t.subagents, 'subagent')} working`}><Icon n="bot" z={13} />{t.subagents}</small>}{elsewhere(id) && <Icon n="external-link" z={13} label="In its own window" />}{goesOn(t) && <small className="subs-c" title={goesOn(t)}><Icon n="globe" z={13} label={goesOn(t)} /></small>}{news && <i className="new" role="img" aria-label="New" />}{you && <small>{listTime(t.since)}</small>}</button>
})
function Head({ l, tab, it }: { l: Line & { k: 'head' }; tab: boolean; it: Do }) {
  useSignal(sAny)
  const { p, folded } = l, name = p ? shownText(p.name) : 'Chats'
  let n = 0; if (folded) for (const t of world.tasks.values()) if (groupOf(t) === l.key && !t.deleted && needsYou(t)) n++
  return <h2 onContextMenu={p ? (e) => it.project(p, e) : undefined}>
    <button type="button" className="side-p" data-key={l.key} tabIndex={tab ? 0 : -1} aria-expanded={!folded} title={p ? shownName(p.folder) : 'Without a folder'} onClick={() => fold(l.key)}><span dir="auto">{name}</span><Icon n="chevron-right" z={12} className="tw" /></button>
    <B k="gho" h={26} tabIndex={-1} icon="plus" lab={p ? `New task in ${name}` : 'New chat without a folder'} onClick={() => go({ at: 'new', project: p?.id ?? '' })} />{p && <B k="gho" h={26} tabIndex={-1} icon="ellipsis" lab={`More for ${name}`} aria-haspopup="menu" onClick={(e) => it.project(p, e)} />}
    {n > 0 && <small aria-label={n === 1 ? '1 needs you' : `${n} need you`}><Mark s="ask" z={13} />{n}</small>}</h2>
}

function List({ it, cur, setCur }: { it: Do; cur: string; setCur: (key: string) => void }) {
  const v = useView(), u = useUi(), now = 'task' in v ? v.task : null, lines = useLines(now), sel = picks.all
  useSignal(sPicks); drawn.all = lines
  const el = useRef<HTMLElement>(null), [tall, setTall] = useState({ head: 42, task: 30, none: 28, fold: 32, pins: 32, later: 32 }), [r, setR] = useState({ from: 0, to: 60 }), [tick, setTick] = useState(0)
  const [text, setText] = useState(drafts)
  useEffect(() => { const i = setInterval(() => setTick((n) => n + 1), 30_000); return () => clearInterval(i) }, [])
  useEffect(() => setText(drafts()), [v])
  const n = lines.length, pos = useMemo(() => { const p = new Float64Array(n + 1); for (let i = 0; i < n; i++) p[i + 1] = p[i] + tall[lines[i].k]; return p }, [lines, tall])
  const find = (y: number) => { let a = 0, b = n; while (a < b) { const m = (a + b) >> 1; if (pos[m + 1] <= y) a = m + 1; else b = m } return a }
  const look = useRef(() => {}); look.current = () => {
    const b = el.current!
    for (const k of Object.keys(tall) as (keyof typeof tall)[]) {
      // The first line has no room above it, so it isn't the one to measure.
      const e = b.querySelector<HTMLElement>(`[data-line=${k}]:not([data-i="0"])`), h = e?.getBoundingClientRect().height
      if (h && Math.abs(h - tall[k]) > 0.3) { setTall({ ...tall, [k]: h }); return }
    }
    const step = (i: number) => Math.floor(i / AHEAD) * AHEAD, from = Math.max(0, step(find(b.scrollTop)) - AHEAD), to = Math.min(n, step(find(b.scrollTop + b.clientHeight)) + 2 * AHEAD)
    if (from !== r.from || to !== r.to) setR({ from, to })
  }
  useLayoutEffect(() => look.current())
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
    const id = l.k === 'task' ? l.of : l.key, can = (x: Line | undefined) => !!x && x.k !== 'none' && x.k !== 'pins'
    const step = (d: 1 | -1, far = 1) => { let j = i; for (let k = 0; k < far; k++) { let x = j + d; while (lines[x] && !can(lines[x])) x += d; if (!lines[x]) break; j = x } return j }
    const page = Math.max(1, Math.floor(el.current!.clientHeight / tall.task) - 2)
    const to = e.key === 'ArrowDown' ? step(1) : e.key === 'ArrowUp' ? step(-1) : e.key === 'PageDown' ? step(1, page) : e.key === 'PageUp' ? step(-1, page) : e.key === 'Home' ? 0 : e.key === 'End' ? lines.findLastIndex(can) : -1
    if (to >= 0) {
      if (e.shiftKey && lines[to].k === 'task') { if (!picks.all.size || !picks.from) picks.from = l.k === 'task' ? l.key : lines[to].key; range(lines[to].key) }
      focus(lines[to].key)
    } else if (e.key === 'ArrowLeft') { if (l.k === 'task') { if (id !== PINS) focus(id) } else if (l.k !== 'later') fold(id, true) }
    else if (e.key === 'ArrowRight' && (l.k === 'head' || l.k === 'fold')) fold(id, false)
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
      case 'task': return <Item id={l.t} tab={tab} sel={sel.has(l.t)} draft={text.has(l.t)} tick={tick} it={it} />
      case 'pins': return <h2><span className="side-p"><span>Pinned</span></span></h2>
      case 'later': return <button type="button" className="nav quiet" data-key={l.key} tabIndex={tab ? 0 : -1} aria-haspopup="dialog" title="Put away, or in the archive" onClick={() => laterBox.open([])}><Icon n="clock" /><span>Later</span><small>{l.n}</small></button>
      case 'none': return <p className="none">No tasks yet</p>
      case 'fold': return <button type="button" className="nav quiet" data-key={l.key} tabIndex={tab ? 0 : -1} aria-expanded={!l.folded} title="Finished on another day, and you looked at it. Write in one and it’s back on top" onClick={() => fold(EARLIER)}><Icon n="chevron-right" className="tw" /><span>Earlier</span><small>{l.n}</small></button>
    }
  }
  return (
    <nav ref={el} className="side-l" aria-label="Your tasks" tabIndex={-1} onKeyDown={key} onFocus={(e) => { const k = (e.target as HTMLElement).dataset.key; if (k && k !== cur) setCur(k) }}>
      <div style={{ paddingTop: pos[from], paddingBottom: pos[n] - pos[to] }}>{lines.slice(from, to).map((l, i) => <div key={l.key} data-line={l.k} data-i={from + i}>{row(l)}</div>)}</div>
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
/// How much of a plan is used, as a meter, and only what matters next to it: when it runs out, or that it's used up.
/// The number and the reset show on hover and focus. The words come from the same place as the Usage page.
function Usage({ a }: { a: Seen }) {
  const u = planNow(a)
  if (!u) return null
  const name = a.account || a.usual ? `${agentName(a.kind)}, ${accountName(a.kind, a.account)}` : agentName(a.kind)
  const details = usageTitle(a)
  return <button type="button" onClick={() => go({ at: 'settings', page: 'usage' })} aria-label={`${name}, ${u.line}. ${details}. Open usage`} className={cx('nav use', u.tone && 'tight')} title={details} data-hover={u.line}>
    <Meter p={u.pct} z={16} tone={u.tone} /><span title={name}>{name}</span>{u.short && <>{' '}<small className="use-say">{u.short}</small></>}</button>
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
  const w = useWorld(), v = useView(), over = narrow(); useUi(); useSignal(sPicks)
  const [menu, setMenu] = useState<{ items: MenuItem[]; label?: string; x: number; y: number } | null>(null), [gone, setGone] = useState<Project | null>(null), [cur, setCur] = useState('')
  const el = useRef<HTMLElement>(null), n = picked().length
  useSignal(sWorld)
  useLayer(() => set('over', null), over)
  useLayer(() => pick([]), n > 0, true)
  useEffect(() => () => pick([]), [])
  // It comes in from its own side, and its edge grows the other way on the right.
  const out = onRight() ? -1 : 1
  useLayoutEffect(() => { if (over) move(el.current, [{ transform: `translateX(${-40 * out}px)`, opacity: 0 }, {}], 220) }, [])
  const open = (items: MenuItem[], e: Click, label?: string) => {
    e.preventDefault(); const r = e.currentTarget.getBoundingClientRect(), key = e.type !== 'contextmenu' || (!e.clientX && !e.clientY)
    setMenu({ items, label, x: key ? r.left + (e.type === 'contextmenu' ? 40 : 0) : e.clientX, y: key ? r.bottom + 4 : e.clientY })
  }
  const it = useRef<Do>(null!); it.current ??= {
    menu: open,
    open: (e, id) => {
      const t = world.tasks.get(id)!
      if (selectMore(e)) { const s = new Set(picks.all); if (!s.delete(id)) s.add(id); picks.from = id; pick(s) }
      else if (e.shiftKey) { const v = view(); if (!picks.from && 'task' in v) picks.from = v.task; range(id) }
      else { pick([]); picks.from = id; openTask(t) }
    },
    task: (id, e) => { const all = picks.all.has(id) ? picked() : [world.tasks.get(id)!]; if (!picks.all.has(id)) pick([]); open(taskItems(all), e, all.length > 1 ? count(all.length, 'task') : undefined) },
    project: (p, e) => { const news = [...world.tasks.values()].filter((t) => t.project === p.id && !t.deleted && unread(t)); open([
      { t: 'New task here', icon: 'square-pen', do: () => go({ at: 'new', project: p.id }) }, { t: 'Open folder', icon: 'folder', do: () => void shell()?.showFolder({ project: p.id }).catch((e: Problem) => say(e?.text ?? 'Couldn’t open the folder')) }, { t: 'Copy path', icon: 'copy', do: () => copy(p.folder) }, ...(p.base ? [{ t: 'Get what’s new from GitHub', icon: 'arrow-down', do: () => getNew(p) } as const] : []), { t: 'Find the folder', icon: 'folder', r: 'if you moved it', do: () => void import('./computer').then((m) => m.findFolder(p)) }, { t: 'Getting copies ready', icon: 'package', do: () => openSetup(p.id) }, { t: 'Checks', icon: 'list-checks', r: 'yours to run', do: () => openChecks(p.id) },
      ...(news.length ? [{ t: 'Mark all as read', icon: 'check', do: () => news.forEach(readTo) } as const] : []), null, { t: 'Take it off the list', icon: 'x', r: 'your files stay', do: () => setGone(p) }], e) },
  }
  return <>
    {over && <div className="scrim side" onPointerDown={() => set('over', null)} />}
    <aside ref={el} className={cx('side', over && 'over')} aria-label="Tasks" data-part="side">
      {!over && <div className="grip right" role="separator" aria-orientation="vertical" aria-label="Width of the sidebar" aria-valuenow={Math.round(sideWidth())} aria-valuemin={220} aria-valuemax={520} tabIndex={0} onPointerDown={(e) => { const w = sideWidth(), k = e.currentTarget.parentElement!.offsetWidth / w; dragEdge(e, 'sideW', (d) => Math.min(520, Math.max(220, w + (out * d) / k))) }} onDoubleClick={() => set('sideW', null)}
        onKeyDown={(e) => { const d = (e.key === 'ArrowLeft' ? -24 : e.key === 'ArrowRight' ? 24 : 0) * out; if (d) { e.preventDefault(); set('sideW', Math.min(520, Math.max(220, sideWidth() + d))) } }} />}
      <SideTop />
      <button type="button" className={cx('nav', v.at === 'new' && 'on')} aria-current={v.at === 'new' || undefined} onClick={() => go({ at: 'new' })}><Icon n="square-pen" /><span>New task</span><small>{keyOf('new')}</small></button>
      <OverviewNav />{w.clashes.length > 0 && <Suspense fallback={null}><PairNav /></Suspense>}
      <button type="button" className={cx('nav side-plugins', v.at === 'plugins' && 'on')} aria-current={v.at === 'plugins' || undefined} onClick={() => go({ at: 'plugins' })}><Icon n="component" /><span>Plugins</span></button>
      <button type="button" className="nav side-more" aria-haspopup="menu" onClick={(e) => open([
        { t: 'Pull requests', icon: 'git-merge', do: () => go({ at: 'pulls' }) },
        { t: 'Issues', icon: 'circle-dot', do: () => go({ at: 'issues' }) },
        { t: 'Later', icon: 'clock', do: () => laterBox.open([]) },
        null,
        { t: 'Usage', icon: 'gauge', do: () => go({ at: 'settings', page: 'usage' }) },
        { t: 'Resources', icon: 'monitor', do: () => go({ at: 'settings', page: 'resources' }) },
        { t: 'Shortcuts', icon: 'keyboard', r: keyOf('keys'), do: () => go({ at: 'settings', page: 'keys' }) },
      ], e)}><Icon n="ellipsis" /><span>More</span></button>
      {v.at === 'overview' || v.at === 'pulls' || v.at === 'issues' ? <Projects /> : <List it={it.current} cur={cur} setCur={setCur} />}
      <div className="side-b">
        <Suspense fallback={null}><UpdateLine /></Suspense>
        {n > 0 && <div className="nav picks" role="status"><span>{n} selected</span><B k="gho" h={26} keys="Esc" onClick={() => pick([])}>Clear</B><B k="gho" h={26} icon="ellipsis" lab="What to do with them" aria-haspopup="menu" onClick={(e) => open(taskItems(picked()), e, count(n, 'task'))} /></div>}
        {w.agents.flatMap(eachAccount).map((a) => <Usage key={rateKey(a)} a={a} />)}<button type="button" className="nav" onClick={() => go({ at: 'settings', page: 'look' })}><Icon n="settings" /><span>Settings</span><small>{keyOf('settings')}</small></button></div>
    </aside>
    {menu && <Menu className="at" style={{ left: menu.x, top: menu.y }} label={menu.label ?? 'More'} head={menu.label && <div className="menu-h">{menu.label}</div>} items={menu.items} close={() => setMenu(null)} />}
    {gone && <Dialog label="Take this project off the list?" close={() => setGone(null)} className="ask"><h2>Take “{gone.name}” off the list?</h2><p>Your folder and its files stay. {gone.tasks > 0 && `Its ${count(gone.tasks, 'task')} also ${gone.tasks === 1 ? 'leaves' : 'leave'} the list.`}</p>
      <div className="acts"><B data-first h={34} onClick={() => setGone(null)}>Keep it</B><B h={34} onClick={() => { setGone(null); void tell({ cmd: 'project.remove', args: { project: gone.id } }) }}>Take it off</B></div></Dialog>}
  </>
}
