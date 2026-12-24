import './overview.css'
import { memo, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { useLeft } from './ask'
import { ConnectHost, connect } from './ghconnect'
import { Find, GhIcon, GhLogo, Loading, Nothing, Open, PullMark, Risk, Segs, Troubles, useGate, Views, visit, Who } from './ghkit'
import { agentNow, begin, BeginHost, solvePull } from './ghstart'
import { canMerge, canWait, hubs, listOf, merge, person, type Row, sHub, shownProjects, taskOf, undoPull, unread, useFresh, wayName, wayOf } from './github'
import { TitleBar } from './frame'
import { ago, B, clock, count, cx, Icon, Mark, Menu, type MenuItem } from './kit/kit'
import { Pm, Ring } from './kit/more'
import { useOnline } from './firstrun'
import { copy } from './md'
import { openSearch, ovOnly } from './nav'
import { useGlide } from './overview'
import { exactPull } from './pull-guard'
import { shownText } from './shown'
import { agentName, sAny, Signal, useSignal, useWorld, world } from './store'
import { keyOf, listTime, useSettings } from './theme'
import type { AgentKind, Ci, GitHub, Pull } from './types'
import { go, layerOpen, narrow, openTask, useUi } from './ui'

/// The list of pull requests: first what waits for you, then what waits for others. The open row says what it is about and has the
/// next step as a button. Nothing here reaches GitHub without such a click.

const mem = { open: null as string | null, merged: false, find: '', more: 0, top: 0 }, sMem = new Signal()
const put = (m: Partial<typeof mem>) => { Object.assign(mem, m); sMem.fire() }
const PAGE = 50, key = (r: Row) => `${r.g.project} ${r.p.number}`, finder: { f?: () => void } = {}
const openPull = (g: GitHub, p: Pull) => go({ at: 'pull', project: g.project, number: p.number })

// ---------- what you can do with one

/// Opens the window in which you start an agent on it.
export function onTask(g: GitHub, p: Pull) {
  begin({ project: g.project, number: p.number, pull: true, title: p.title, head: `A task on #${p.number}`, line: `${agentNow()} gets its own copy of the branch “${p.branch}”. Nothing is pushed before you do it.`,
    text: '', part: { is: 'pull', number: p.number } })
}
export function onCheck(g: GitHub, p: Pull, c: Ci) {
  if (c.id) begin({ project: g.project, number: p.number, pull: true, title: `${c.name} fails in #${p.number}`, head: `Why does “${c.name}” fail?`, line: `${agentNow()} gets its own copy of the branch. Nothing is pushed before you do it.`, text: 'Find out why this check fails in CI and fix the cause. Run the same check here before you say it’s done.', part: { is: 'check', number: p.number, id: c.id } })
  else onTask(g, p)
}
export function pullItems(g: GitHub, p: Pull): MenuItem[] {
  const t = taskOf(g.project, p.number), link = exactPull(g, p)
  return [
    { t: 'Open', icon: 'eye', r: 'Enter', do: () => openPull(g, p) },
    t ? { t: 'Go to its task', icon: 'message-square', do: () => openTask(t) } : p.state === 'merged' || p.state === 'closed' ? null : { t: 'Open as a task', icon: 'square-pen', do: () => onTask(g, p) },
    null, link ? { t: 'Open on GitHub', icon: 'external-link', do: () => visit(p.url) } : null, link ? { t: 'Copy the link', icon: 'copy', do: () => copy(p.url) } : null, { t: 'Copy the name of the branch', icon: 'git-branch', do: () => copy(p.branch) },
  ].filter((x, i, l) => x !== null || (i > 0 && l[i - 1] !== null)) as MenuItem[]
}

type Show = (r: Row, x: number, y: number) => void
const right = (r: Row, menu: Show) => (e: React.MouseEvent) => { e.preventDefault(); const b = e.currentTarget.getBoundingClientRect(); menu(r, e.clientX || b.left + 40, e.clientY || b.bottom) }
const Dots = ({ r, menu }: { r: Row; menu: Show }) => <B k="gho" h={26} icon="ellipsis" className="ov-dots" lab={`More for ${shownText(r.p.title)}`} aria-haspopup="menu" onClick={(e) => { const b = e.currentTarget.getBoundingClientRect(); menu(r, b.left, b.bottom + 4) }} />
/// The project you used last goes by its number only. The others say their name too.
const Name = ({ r, home }: { r: Row; home: boolean }) => { const t = shownText(r.p.title), p = shownText(world.projects.get(r.g.project)?.name ?? ''); return <><span className="ov-t" dir="auto" title={t}>{t}</span><small className="ov-p gh-no" title={`${p} #${r.p.number}`}>{home ? `#${r.p.number}` : `${p} #${r.p.number}`}</small></> }
const Time = ({ at }: { at: string }) => useSettings() && <span className="ov-time" title={clock(at)}>{listTime(at)}</span>

type Keys = { current: (() => void)[] }
/// The buttons of the open row, the first one bright. They have the numbers 1 to 3.
function actsOf({ g, p, s }: Row): { t: string; icon?: 'eye' | 'git-merge' | 'message-square'; do: () => void }[] {
  const t = taskOf(g.project, p.number), who = agentNow(), files = unread(p).length, see = { t: files ? `Read ${count(files, 'file')}` : 'Read it', icon: 'eye' as const, do: () => openPull(g, p) }
  const task = t ? { t: 'Go to its task', icon: 'message-square' as const, do: () => openTask(t) } : { t: 'Open as a task', do: () => onTask(g, p) }
  if (s.mark === 'fail') return [s.check?.id ? { t: `Let ${t ? agentOf(t.agent) : who} find out why`, do: () => onCheck(g, p, s.check!) } : { t: 'See what failed', icon: 'eye' as const, do: () => openPull(g, p) }, ...(s.check?.id ? [{ t: 'See what failed', do: () => openPull(g, p) }] : []), task]
  if (p.fits === 'clash') return [{ t: `Let ${t ? agentOf(t.agent) : who} solve it`, do: () => void solvePull(g.project, p) }, see]
  if (s.mark === 'ask' && p.mine) return [{ t: p.open_talks ? 'Read the comments' : 'Open it', icon: 'eye', do: () => openPull(g, p) }, task]
  if (s.mark === 'ask') return [see, task]
  if (canMerge(g, p)) return [{ t: `Merge into ${p.into}`, icon: 'git-merge', do: () => void merge(g, p, false) }, see]
  return [see, task]
}
const agentOf = (k: AgentKind) => (k === 'fake' ? 'the agent' : agentName(k))

const Need = memo(({ r, home, open, pick, step, first, last, menu, keys }: { r: Row; home: boolean; open: boolean; pick: (k: string) => void; step: (d: 1 | -1) => void; first: boolean; last: boolean; menu: Show; keys: Keys }) => {
  const { g, p, s } = r, k = key(r), acts = actsOf(r), merges = acts[0]?.icon === 'git-merge'
  useLayoutEffect(() => { if (open) keys.current = acts.map((a) => a.do) })
  if (!open) return <div className="ov-need" data-row={k} onContextMenu={right(r, menu)}>
    <button type="button" className="ov-line" aria-expanded={false} aria-label={`${shownText(p.title)}, #${p.number}: ${s.line}`} onClick={() => pick(k)}><PullMark s={s.mark} p={p} /><span className="ov-n" data-n><Name r={r} home={home} /></span><span className="ov-q" title={s.line}><span data-q><span>{s.line}</span></span></span><Time at={p.updated} /></button></div>
  return <section className="ov-need open" data-row={k} data-open tabIndex={-1} aria-label={`${shownText(p.title)}, #${p.number}: ${s.head}`} onContextMenu={right(r, menu)}>
    <i className="ov-hl" /><PullMark s={s.mark} p={p} />
    <div className="ov-who"><button type="button" className="ov-n" data-n onClick={() => openPull(g, p)}><Name r={r} home={home} /></button>
      <div data-by><span className="gh-by"><Who who={p.author} /><span title={p.author}>{p.mine ? 'You' : person(p.author)}</span><Risk p={p} /></span><span className="gh-pm"><Pm a={p.lines.added} d={p.lines.removed} /><Segs ci={p.ci} /></span></div></div>
    <div className="ov-b"><h3 data-q dir="auto">{s.head}</h3><div data-d><div className="ov-det"><p>{s.more ?? (p.ci.length ? `${count(p.lines.files, 'file')} changed.` : `${count(p.lines.files, 'file')} changed. There is no CI here.`)}{merges && ` ${wayName[wayOf(g)]}, with 10 seconds to undo it.`}</p></div>
      <div className="ov-acts">{acts.map((a, i) => <B key={a.t} k={i ? 'def' : 'pri'} h={30} icon={a.icon} keys={String(i + 1)} onClick={a.do}>{a.t}</B>)}<Dots r={r} menu={menu} /></div></div></div>
    <div className="ov-go"><Time at={p.updated} /><span data-go>{!first && <B k="gho" keys="K" onClick={() => step(-1)}>Back</B>}{!last && <B k="gho" keys="J" onClick={() => step(1)}>Next</B>}</span></div>
  </section>
})
/// A merge that you clicked: it counts down, or it waits for CI. Until it begins you can take it back.
export function MergeSays({ g, p }: { g: GitHub; p: Pull }) {
  const m = p.merging!, left = useLeft(m.until ?? undefined), s = Math.ceil(left / 1000), runs = m.started || (!!m.until && s <= 0), text = runs ? `Merging into ${p.into}…` : m.until ? `Merges into ${p.into} in ${s} ${s === 1 ? 'second' : 'seconds'}` : m.says ? `Merges into ${p.into} when CI passes. ${shownText(m.says)}` : `Merges into ${p.into} when CI passes. New commits stop it`
  return <><span className="ov-mark">{runs ? <Mark s="work" /> : m.until ? <span className="ov-ion"><Ring p={left / 100} /></span> : <PullMark s="merging" p={p} />}</span><span className="ov-s strong" title={text}>{text}</span>
    {!runs && <span className="ov-more stay"><B h={26} keys={m.until ? 'Z' : undefined} onClick={() => void undoPull(g.project, p.number)}>{m.until ? 'Undo' : 'Don’t merge'}</B></span>}</>
}
const Quiet = memo(({ r, home, menu }: { r: Row; home: boolean; menu: Show }) => {
  const { g, p, s } = r, done = p.state === 'merged', t = taskOf(g.project, p.number)
  return <div className={cx('ov-run', done && 'ov-merged')} data-row={key(r)} onContextMenu={right(r, menu)}>
    <button type="button" className="ov-n" data-n onClick={() => openPull(g, p)}><Name r={r} home={home} />{p.fits === 'clash' && !done && <span className="gh-clash" title={`Clashes with ${p.into}`}><GhIcon n="clash" z={14} /></span>}</button>
    {p.merging ? <MergeSays g={g} p={p} /> : <>
      <span className="ov-mark">{done ? <Mark s="merged" /> : <PullMark s={s.mark} p={p} />}</span><span className="ov-s" title={done ? undefined : s.line}>{done ? <>{p.merged_by ? `Merged by ${p.merged_by === g.me ? 'you' : person(p.merged_by)}` : 'Merged'}<Pm a={p.lines.added} d={p.lines.removed} /></> : s.line}</span>
      {!done && <span className="ov-more"><Risk p={p} /><span className="gh-by"><Who who={p.author} /><span>{p.mine ? 'You' : person(p.author)}</span></span><Pm a={p.lines.added} d={p.lines.removed} /><Segs ci={p.ci} />
        <B h={26} onClick={() => (canWait(g, p) && p.mine ? void merge(g, p, true) : t ? openTask(t) : onTask(g, p))}>{canWait(g, p) && p.mine ? 'Merge when CI passes' : t ? 'Go to its task' : 'Open as a task'}</B><Dots r={r} menu={menu} /></span>}</>}
    <Time at={done ? p.merged ?? p.updated : p.opened} />
  </div>
})
const Head = ({ title, n, end, k }: { title: string; n: number; end?: string; k: string }) => <h2 className="ov-h" data-row={k}><span data-n>{title}</span><em key={n}>{n}</em>{end && <small>{end}</small>}</h2>

export function PullsBar() {
  useSignal(sMem); useSignal(sHub); useUi()
  // A search field comes with the first pull request.
  const small = narrow(), all = listOf(shownProjects()), some = !!mem.find || all.you.length + all.others.length + all.merged.length > 0
  return <TitleBar right={<>{small && <B k="gho" icon="square-pen" lab={`New task, ${keyOf('new')}`} onClick={() => go({ at: 'new' })} />}{!small && some && <Find value={mem.find} set={(find) => put({ find, more: 0 })} hint="Find a pull request" of={finder} />}{small && <B k="gho" icon="search" lab={`Search, ${keyOf('search')}`} onClick={openSearch} />}</>}><Views on="pulls" /></TitleBar>
}
export function Pulls() {
  const w = useWorld(); useSignal(sAny); useSignal(sMem); useUi(); const { busy, again } = useFresh('pulls')
  const box = useRef<HTMLDivElement>(null), at = useRef(0), mine = useRef(false), keys = useRef<(() => void)[]>([]), [menu, setMenu] = useState<{ r: Row; x: number; y: number } | null>(null), [, tick] = useState(0)
  useEffect(() => { const i = setInterval(() => tick((n) => n + 1), 30_000); return () => clearInterval(i) }, [])
  useLayoutEffect(() => { const b = box.current!; b.scrollTop = mem.top; return () => { mem.top = b.scrollTop } }, [])
  const only = shownProjects(), all = listOf(only, mem.find), { you, others, merged } = all, home = only.length === 1 ? only[0] : [...w.projects.values()].filter((p) => hubs.get(p.id)?.repo).sort((a, b) => b.used.localeCompare(a.used))[0]?.id
  const gate = useGate(busy, (id) => !!hubs.get(id)?.pulls_at), when = only.map((id) => hubs.get(id)?.pulls_at).filter((x): x is string => !!x).sort()[0] ?? null
  const found = you.findIndex((r) => key(r) === mem.open), i = found < 0 ? Math.min(at.current, you.length - 1) : found, cur = you[i]
  useLayoutEffect(() => { at.current = Math.max(0, i); mem.open = cur ? key(cur) : null; if (!cur) keys.current = [] })
  useGlide(box, mine)
  const pick = useRef((k: string) => { mine.current = true; put({ open: k }); requestAnimationFrame(() => { const b = box.current, r = b?.querySelector<HTMLElement>('[data-open]'); if (!b || !r) return; r.focus({ preventScroll: true }); if (b.querySelector('[data-part=needs] > *') === r) b.scrollTop = 0; else r.scrollIntoView({ block: 'nearest' }) }) }).current
  const by = useRef<(d: 1 | -1) => void>(() => {}), step = useRef((d: 1 | -1) => by.current(d)).current, show = useRef<Show>((r, x, y) => setMenu({ r, x, y })).current
  by.current = (d) => { const n = you[i + d]; if (!n) return; if (i + d >= PAGE + mem.more) mem.more += PAGE; pick(key(n)) }
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      if (layerOpen() || e.ctrlKey || e.metaKey || e.altKey || (e.target as Element).closest?.('input,textarea,[contenteditable]')) return
      const k = e.key.toLowerCase(), n = /^[1-9]$/.test(k) ? keys.current[+k - 1] : undefined
      const merges = k === 'z' ? listOf(shownProjects()).others.filter((r) => r.p.merging?.until && !r.p.merging.started) : []
      if (k === 'j' || k === 'k') step(k === 'j' ? 1 : -1)
      else if (n) { if (!e.repeat) n() }
      else if (k === 'enter' && mem.open && !(e.target as Element).closest?.('button')) { const [project, number] = mem.open.split(' '); go({ at: 'pull', project, number: +number }) }
      else if (merges.length) { if (!e.repeat) void undoPull(merges[0].g.project, merges[0].p.number) }
      else if (k === '/' && finder.f) finder.f()
      else if (k === 'escape' && mem.find) put({ find: '' })
      else if (k === 'escape' && ovOnly.id) ovOnly.set(null)
      else return
      e.preventDefault(); e.stopPropagation()
    }
    addEventListener('keydown', on, true); return () => removeEventListener('keydown', on, true)
  }, [])
  const day = new Date().toDateString(), today = merged.filter((r) => r.p.merged && new Date(r.p.merged).toDateString() === day), done = today.length ? today : merged, name = only.length === 1 ? shownText(w.projects.get(only[0])?.name ?? '') : ''
  const none = !you.length && !others.length
  return <div className="ov gh" ref={box} data-part="chat"><div className="ov-in">
    {gate !== 'missing' && gate !== 'connect' && gate !== 'offline' && <Troubles again={again} at={when} />}
    {gate ? <Gate gate={gate} what="pull requests" again={again} /> : none && !mem.find ? <Nothing icon={<GhIcon n="pull" z={26} className="grn" />} title={`No open pull requests${name ? ` in ${name}` : ''}`} text={`When a task is ready, you can open one from its changes. What others open for you comes here too.`}>{name && hubs.get(only[0])?.url && <Open url={hubs.get(only[0])!.url! + '/pulls'} />}</Nothing>
      : none ? <div className="ov-none" data-row=":find"><span>Nothing found for “{mem.find}”.</span><B k="gho" h={30} keys="Esc" onClick={() => put({ find: '' })}>Show all</B></div> : <>
        {you.length ? <Head title="Waits for you" n={you.length} end="waiting" k=":you" /> : <div className="ov-none" data-row=":calm"><Mark s="ready" /><span>No pull request waits for you.</span></div>}
        <div data-part="needs">{you.slice(0, PAGE + mem.more).map((r, n) => <Need key={key(r)} r={r} home={r.g.project === home} open={n === i} pick={pick} step={step} first={n === 0} last={n === you.length - 1} menu={show} keys={keys} />)}</div>
        {you.length > PAGE + mem.more && <B k="gho" h={30} className="ov-all" onClick={() => put({ more: mem.more + PAGE })}>Show more, {you.length - PAGE - mem.more} are left</B>}
        {others.length > 0 && <Head title="Waits for others" n={others.length} end="opened" k=":others" />}
        <div data-part="prog">{others.slice(0, PAGE + mem.more).map((r) => <Quiet key={key(r)} r={r} home={r.g.project === home} menu={show} />)}</div>
        {others.length > PAGE + mem.more && <B k="gho" h={30} className="ov-all" onClick={() => put({ more: mem.more + PAGE })}>Show more, {others.length - PAGE - mem.more} are left</B>}</>}
    {!gate && done.length > 0 && <>
      <button type="button" className="ov-fold" data-row=":merged" aria-expanded={mem.merged} onClick={() => put({ merged: !mem.merged })}><Icon n="chevron-right" z={14} className="tw" /><b data-n>{today.length ? 'Merged today' : 'Merged before'}<em>{done.length}</em></b><span className="ov-q">{count(done.reduce((n, r) => n + r.p.lines.files, 0), 'file')} changed</span><span className="ov-time">last {today.length ? `at ${clock(done[0].p.merged!)}` : `${ago(done[0].p.merged!)} ago`}</span></button>
      <div data-part="merged">{mem.merged && (today.length ? today : merged.slice(0, PAGE)).map((r) => <Quiet key={key(r)} r={r} home={r.g.project === home} menu={show} />)}</div></>}
  </div>
    {menu && <Menu className="at" label={`More for ${shownText(menu.r.p.title)}`} style={{ left: menu.x, top: menu.y }} items={pullItems(menu.r.g, menu.r.p)} close={() => setMenu(null)} />}
    <ConnectHost /><BeginHost /></div>
}
/// Nothing was ever read. Without internet it comes by itself; when only GitHub doesn't answer, you can ask again.
function Unreached({ what, again }: { what: string; again: () => void }) {
  const on = useOnline(), was = useRef(on)
  useEffect(() => { if (on && !was.current) again(); was.current = on }, [on])
  return on ? <Nothing icon={<GhIcon n="off" z={26} />} title="GitHub can’t be reached" text={`Your ${what} were never read here before. Your tasks go on.`}><B h={34} onClick={again}>Try now</B></Nothing>
    : <Nothing icon={<Icon n="globe" z={26} />} title="You’re offline" text={`Your ${what} show here once you’re back.`} />
}
/// The page when there is nothing to show and something you can do about it.
export function Gate({ gate, what, again }: { gate: NonNullable<ReturnType<typeof useGate>>; what: string; again: () => void }): ReactNode {
  if (gate === 'load') return <Loading />
  if (gate === 'missing' || gate === 'connect') return <Nothing icon={<GhLogo z={28} />} title={`Connect GitHub to see your ${what}`} text="Lists, checks and comments then stand here, next to your tasks. Nothing is posted without your click."><B k="pri" h={34} onClick={connect}>Connect GitHub</B></Nothing>
  if (gate === 'offline') return <Unreached what={what} again={again} />
  return <Nothing icon={<GhIcon n={what === 'issues' ? 'issue' : 'pull'} z={26} />} title={ovOnly.id ? 'This project isn’t on GitHub' : 'None of your projects is on GitHub'} text={`A project with a remote on github.com shows its ${what} here. Tasks and merging work without it.`} />
}
