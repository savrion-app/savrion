import { type CSSProperties, type MouseEvent as Click, type ReactNode, useCallback, useEffect, useRef, useState } from 'react'
import { tell } from './ask'
import './autos.css'
import { Edit, Fresh } from './autoedit'
import { Cause, Comments, sSaid } from './autogithub'
import { allowedWords, lateWords, leftWords, listed, nextWords, state, used, whole, whyWords } from './autowords'
import { TitleBar } from './frame'
import { GhLogo } from './ghkit'
import { AgentLogo, B, count, cx, Icon, Mark, Menu, type MenuItem, took } from './kit/kit'
import { Switch } from './setkit'
import { shown, shownName } from './shown'
import { icons as modeIcons } from './mode'
import { agentName, autos, modelLabel, sAutos, sWorld, useSignal, world } from './store'
import { OfferStartup, offerStartup } from './startup'
import type { Automation, AutoRun, Id, Starts } from './types'
import { go, openTask, say, speak, view } from './ui'

/// Automations: work that starts by itself. The list with the latest runs is here, one automation is in autoedit.tsx.

/// Words of an agent on one line.
export const line = (s: string) => shownName(s.replace(/\s+/g, ' ').trim())
const signs = { time: 'clock', files: 'file-code', task: 'list-checks', hand: 'hand' } as const
export const StartsIcon = ({ s, z = 15 }: { s: Starts; z?: number }) => (s.on === 'github' ? <GhLogo z={z} /> : <Icon n={signs[s.on]} z={z} />)
export const byUse = () => [...world.projects.values()].sort((a, b) => b.used.localeCompare(a.used))
/// The time moves on by itself: "in 5 minutes" and "tomorrow" follow it.
export const useTick = () => { const [, tick] = useState(0); useEffect(() => { const i = setInterval(() => tick((n) => n + 1), 30_000); return () => clearInterval(i) }, []) }

// ---------- what you can do with one, the same from the list, its own screen and a right click

export const setOn = (a: Automation, on: boolean) => void tell({ cmd: 'auto.on', args: { id: a.id, on } }).then((r) => { if (!r) return; speak(`${a.plan.name} is ${on ? 'on' : 'off'}`); if (on) void offerStartup(a.plan.starts) })
export const runNow = (a: Automation) => tell({ cmd: 'auto.run', args: { id: a.id } })
export function itemsOf(a: Automation, here = false): MenuItem[] {
  const t = a.running?.task ? world.tasks.get(a.running.task) : undefined
  return [
    a.running ? { t: 'Stop this run', icon: 'x', do: () => void tell({ cmd: 'auto.stop', args: { id: a.id } }) } : { t: 'Run now', icon: 'play', do: () => void runNow(a) },
    ...(t ? [{ t: 'Open its task', icon: 'message-square', do: () => openTask(t) } as const] : []),
    ...(here ? [] : [{ t: 'Change', icon: 'pencil', do: () => go({ at: 'auto', id: a.id }) } as const]),
    { t: 'Duplicate', icon: 'copy', do: () => void tell({ cmd: 'auto.copy', args: { id: a.id } }).then((r) => { if (r?.is === 'auto') { autos.set(r.auto.id, r.auto); go({ at: 'auto', id: r.auto.id }); say('This copy is off until you switch it on') } }) },
    ...(here ? [] : [{ t: a.on ? 'Switch off' : 'Switch on', icon: a.on ? 'pause' : 'zap', do: () => setOn(a, !a.on) } as const]),
    null,
    { t: 'Delete', icon: 'trash', red: true, do: () => void remove(a) },
  ]
}
async function remove(a: Automation) {
  if (!await tell({ cmd: 'auto.delete', args: { id: a.id } })) return
  const v = view(); if (v.at === 'auto' && v.id === a.id) go({ at: 'autos' })
  say(`“${a.plan.name}” is deleted${a.running ? '. What it does now still ends' : ''}`, { undo: () => void tell({ cmd: 'auto.bring_back', args: { id: a.id } }) })
}

// ---------- the list

const did = { failed: 'bad', done: 'did', stopped: 'half', nothing: 'nil' } as Partial<Record<AutoRun['state'], string>>
/// The last seven, the newest on the right and the brightest. Each kind has its own shape, so that it reads without colour too:
/// a tall bar did something, a low one had nothing to do, a cross failed. Free places are dots, a run that goes on now breathes.
function Bars({ a }: { a: Automation }) {
  const n = (s: AutoRun['state']) => a.runs.filter((r) => r.state === s).length, words = [[n('done'), 'did something'], [n('nothing'), 'had nothing to do'], [n('failed'), 'failed'], [n('stopped'), 'stopped']] as const
  const label = a.runs.length ? `Last ${count(a.runs.length, 'run')}: ${words.filter(([k]) => k).map(([k, w]) => `${k} ${w}`).join(', ')}` : 'No runs yet'
  const l = a.runs.slice(a.running ? -6 : -7), free = 7 - l.length - (a.running ? 1 : 0)
  return <span className="au-bars c-bars" role="img" aria-label={label} title={label}>
    {Array.from({ length: free }, (_, i) => <i key={'f' + i} className="free" />)}
    {l.map((r, i) => <i key={r.id} className={did[r.state]} style={{ '--k': i - l.length + 1, animationDelay: `${(free + i) * 28}ms` } as CSSProperties} />)}
    {a.running && <i className="live" />}
  </span>
}
/// What the shapes of the bars mean. Under the list, next to the bars.
const Key = () => <div className="au-g au-keyrow" aria-hidden><span className="au-key"><i><u className="did" />did something</i><i><u className="nil" />nothing to do</i><i><u className="bad" />failed</i></span></div>
function Row({ a, menu, held }: { a: Automation; menu: (e: Click, a: Automation) => void; held: boolean }) {
  const p = a.plan, s = state(a), project = shownName(world.projects.get(p.project)?.name ?? 'Its project is gone'), t = a.running?.state === 'waiting' && a.running.task ? world.tasks.get(a.running.task) : null
  const left = !a.running && !a.paused ? leftWords(a.runs.at(-1)) : ''
  const start = whole(p.starts), next = nextWords(a), open = () => go({ at: 'auto', id: a.id }), text = line(s.text), [may, mayWhy] = allowedWords[p.setting]
  // When it comes next stands under when it starts. An event or a start by hand has no time to show, so its words may take two lines.
  const soon = next.text === 'on change' || next.text === 'by hand' ? '' : next.text === 'off' || next.text === 'runs now' ? next.text : next.text && `next ${next.text}`
  const who = [agentName(p.agent), p.model && modelLabel(p.agent, p.model, p.effort)].filter(Boolean).join(', ')
  return <li className={cx('au-g au-row', !a.on && !a.running && !a.paused && 'au-off', held && 'au-held')} data-auto={a.id} onContextMenu={(e) => menu(e, a)} onClick={(e) => { if (!(e.target as Element).closest('button')) open() }}>
    <button type="button" className="au-name" title={p.name} dir="auto" onClick={open}>{shownName(p.name)}</button>
    <span className="c-ag" title={who}><AgentLogo a={p.agent} z={16} /></span>
    <span className="au-st c-st" title={start + (p.first ? ', if a command finds work' : '') + (soon ? `\n${next.title}` : '')}><StartsIcon s={p.starts} /><span className={cx('au-rs', !soon && 'two')}><span>{start}</span>{soon && <small className="c-next">{soon}</small>}</span></span>
    <span className="au-st c-may" title={mayWhy}><Icon n={modeIcons[p.setting]} z={14} /><span>{may}</span></span><span className="c-pro" title={project}>{project}</span>
    <Bars a={a} />
    <span className="au-st c-res" title={text}>{s.sign && <Mark s={s.sign} />}<span className="au-rs">{s.sign === 'fail' || s.sign === 'ask' ? <b>{text}</b> : <span>{text}</span>}{(s.at || left || a.waiting > 0) && <small>{s.at && <span>{listed(s.at)}</span>}{left && <span className="au-left">{left}</span>}{a.waiting > 0 && <span>{a.waiting === 1 ? 'one more waits' : `${a.waiting} more wait`}</span>}</small>}</span>{t && <B h={26} k="pri" onClick={() => openTask(t)}>Answer</B>}</span>
    {(() => { const meta = [next.text && (next.text === 'on change' || next.text === 'off' || next.text === 'by hand' || next.text === 'runs now' ? next.text : `next ${next.text}`), may, project].filter(Boolean).join(' · '); return <span className="c-meta" title={meta}>{meta}</span> })()}
    <B k="gho" h={26} icon="ellipsis" className="au-dots" lab={`More for ${p.name}`} aria-haspopup="menu" onClick={(e) => menu(e, a)} />
    <Switch label={`${p.name}: on`} on={a.on} set={(on) => setOn(a, on)} />
  </li>
}

/// What an agent wrote between backticks is something to type, so it looks like that.
const code = (s: string): ReactNode[] => s.split(/`([^`]+)`/).map((x, i) => (i % 2 ? <code key={i}>{shown(x)}</code> : shown(x)))
/// Why it started, why it was late, what it used and the raw words, for whoever wants to know.
export function Details({ r }: { r: AutoRun }) {
  const t = r.task ? world.tasks.get(r.task) : undefined, there = t && !t.deleted, a = autos.get(r.auto)
  const more = [whyWords(r) + '.', r.late && `It was ${lateWords(r)}. It was planned for ${listed(r.late.planned)}.`, r.skipped > 0 && `Its time came ${r.skipped === 1 ? 'once' : `${r.skipped} times`} more while it still ran, and ${r.skipped === 1 ? 'that one' : 'those'} didn’t start.`,
    r.decided > 0 && `It made ${r.decided === 1 ? 'one choice' : `${r.decided} choices`} itself, because you weren’t there.`,
    r.used !== null && `It used about ${used(r)} of the plan${r.used_of ? ` (${r.used_of.toLowerCase()})` : ''}.`, r.tokens > 0 && `It used ${r.tokens.toLocaleString('en')} tokens.`, r.lines.files > 0 && `${count(r.lines.files, 'file')} changed.`].filter(Boolean)
  return <div className="au-det">
    {/\n|.{90}/.test(r.text) && <p dir="auto">{shown(r.text)}</p>}
    {r.left.length > 0 && <div className="au-lf"><b>Left for you</b><ul>{r.left.map((l, i) => <li key={i} dir="auto">{code(l)}</li>)}</ul></div>}<Comments r={r} /><p>{more.join(' ')}</p><Cause r={r} />
    {r.detail && <pre tabIndex={0}>{shown(r.detail)}</pre>}
    {(r.task || (r.state === 'failed' && a && !a.running)) && <div className="acts">{there ? <B icon="message-square" onClick={() => openTask(t)}>Open the task</B> : r.task && <small className="dim">Its task is deleted.</small>}
      {r.state === 'failed' && a && !a.running && <B k={there ? 'gho' : 'def'} icon="play" onClick={() => void runNow(a)}>Run it again</B>}</div>}
  </div>
}
export const runSign = (r: AutoRun): ReactNode => (r.state === 'failed' ? <Mark s="fail" /> : r.state === 'stopped' ? <Mark s="pause" /> : r.state === 'nothing' ? <span className="au-bars none-b" role="img" aria-label="Nothing to do"><i /></span> : <Mark s="ready" />)

/// The runs of one automation, or of all of them, newest first. Read again as soon as one ends.
export function useRuns(id: Id | null, size: number) {
  const [l, set] = useState<{ runs: AutoRun[]; more: boolean } | null>(null), [bad, setBad] = useState(false), shown = useRef(size)
  const ended = useSignal(sSaid) + [...autos.values()].filter((a) => !id || a.id === id).map((a) => a.id + (a.runs.at(-1)?.id ?? '') + a.runs.flatMap((r) => r.comments.map((c) => c.state))).sort().join()
  const read = useCallback(async () => {
    if (id === '') return
    const r = await tell({ cmd: 'auto.runs', args: { id, before: null, limit: shown.current } })
    if (r?.is === 'auto_runs') { set({ runs: r.runs, more: r.more }); setBad(false) } else setBad(true)
  }, [id])
  useEffect(() => { void read() }, [read, ended])
  return { runs: l?.runs, more: !!l?.more, bad, read, next: () => { shown.current += 25; void read() } }
}
function Latest() {
  const { runs, more, bad, next, read } = useRuns(null, 8), [open, setOpen] = useState<Id | null>(null)
  if (bad && !runs) return <section className="au-late"><h2>Latest runs</h2><p className="au-none">The runs couldn’t be read. <B k="gho" onClick={() => void read()}>Try again</B></p></section>
  if (!runs?.length) return null
  return <section className="au-late" aria-label="Latest runs"><h2>Latest runs</h2>
    <div className="au-r au-r-head" aria-hidden><span /><span>Automation</span><span>Result</span><span className="num-c c-took">Took</span><span className="num-c c-used">Used</span><span className="num-c">Time</span></div>
    {runs.map((r) => { const name = shownName(autos.get(r.auto)?.plan.name ?? ''), on = open === r.id, text = line(r.text); return <div key={r.id} className="au-run">
      <button type="button" className="au-r" aria-expanded={on} onClick={() => setOpen(on ? null : r.id)}><Icon n="chevron-right" z={13} /><b title={name}>{name}</b>
        <span className="au-st c-res" title={text}>{(r.state === 'failed' || r.state === 'stopped') && runSign(r)}{r.state === 'failed' ? <b>{text}</b> : <span>{text}</span>}{r.late && <small>late</small>}{leftWords(r) && <small className="au-left">{leftWords(r)}</small>}</span>
        <span className="num-c c-took">{r.ms ? took(r.ms) : ''}</span><span className="num-c c-used">{used(r)}</span><span className="num-c">{listed(r.ended ?? r.began)}</span></button>
      {on && <Details r={r} />}</div> })}
    {more && <B k="gho" className="au-more" onClick={next}>Show more</B>}
  </section>
}

function List() {
  useTick()
  const [menu, setMenu] = useState<{ id: Id; x: number; y: number } | null>(null), m = menu && autos.get(menu.id)
  // By name, so that a row doesn't jump away when you switch it. What went wrong stands in the sidebar, the overview and its own row.
  const all = [...autos.values()].sort((a, b) => a.plan.name.localeCompare(b.plan.name) || a.id.localeCompare(b.id))
  const open = (e: Click, a: Automation) => {
    e.preventDefault(); e.stopPropagation()
    const b = e.type === 'click' && (e.currentTarget as Element).getBoundingClientRect()
    setMenu(b ? { id: a.id, x: b.right - 232, y: b.bottom + 4 } : { id: a.id, x: e.clientX, y: e.clientY })
  }
  return <div className="au" data-part="autos"><div className="au-in">
    <div className="au-g au-head" aria-hidden><span>Name</span><span className="c-ag">Agent</span><span>Starts</span><span className="c-may">Allowed to</span><span className="c-pro">Project</span><span className="c-last">Last 7 runs</span><span /><span>On</span></div>
    <ul className="au-l0" aria-label="Automations">{all.map((a) => <Row key={a.id} a={a} menu={open} held={menu?.id === a.id} />)}</ul>
    <Key />
    <Latest />
    {menu && m && <Menu key={menu.id + menu.x} className="at" style={{ left: menu.x, top: menu.y }} label={m.plan.name} close={() => setMenu(null)} items={itemsOf(m)} />}
  </div></div>
}
const Bolt = () => <svg aria-hidden width="44rem" height="44rem" viewBox="0 0 24 24"><defs><linearGradient id="au-b" x1="0" y1="0" x2=".4" y2="1"><stop offset="0" stopColor="#D9CCFF" /><stop offset=".55" stopColor="#A58BFF" /><stop offset="1" stopColor="#6E4BF0" /></linearGradient></defs><path d="M13.6 2.6c.5-.7 1.6-.2 1.4.6L13.6 9h5.2c.9 0 1.4 1 .8 1.7l-9.3 10.8c-.5.7-1.6.2-1.4-.7L10.5 15H5.2c-.9 0-1.4-1-.8-1.7z" fill="url(#au-b)" /></svg>
/// Before the first one (autos' teaching empty state, kept over the short one of menus): what an automation is, in the three parts you choose, and what its runs will look like.
const None = () => <div className="au-empty"><div className="au-ein">
  <Bolt /><h2>Let work start by itself</h2>
  <p>An automation is a task that Savrion starts for you. You say once what to do, it runs on its own, and every run reports here.</p>
  <ol className="au-how" aria-label="How an automation works">
    <li><em>1</em><b>When it starts</b><span>At a time, when files change, when a task is done, or when something happens on GitHub.</span><span className="au-hi" aria-hidden><Icon n="clock" z={15} /><Icon n="file-code" z={15} /><Icon n="list-checks" z={15} /><GhLogo z={15} /></span></li>
    <li><em>2</em><b>What it does</b><span>Your own words, as you would write them to an agent: “Update the packages and run the tests.”</span><span className="au-hi" aria-hidden><AgentLogo a="claude" z={15} /><AgentLogo a="codex" z={15} /></span></li>
    <li><em>3</em><b>What it’s allowed to</b><span>From only reading and planning to doing anything. Nothing starts before you switch it on.</span><span className="au-hi" aria-hidden>{(['plan_first', 'ask_me', 'automatic', 'on_its_own'] as const).map((m) => <Icon key={m} n={modeIcons[m]} z={15} />)}</span></li>
  </ol>
  <div className="au-ekey"><span>Each run leaves a mark in the list:</span><span className="au-key"><i><u className="did" />did something</i><i><u className="nil" />nothing to do</i><i><u className="bad" />failed</i></span></div>
  <B icon="plus" k="pri" h={34} onClick={() => go({ at: 'auto' })}>New automation</B>
  <small className="au-eh">Ready-made examples are on the next screen.</small>
</div></div>

/// The offer stands around all three screens, because a new automation goes from one to the other.
export const Automations = (p: { id?: Id; one: boolean }) => <><Screen {...p} /><OfferStartup /></>
function Screen({ id, one }: { id?: Id; one: boolean }) {
  useSignal(sAutos); useSignal(sWorld)
  const a = id ? autos.get(id) : undefined
  // Deleted here or in another window.
  useEffect(() => { if (id && world.ready && !a) go({ at: 'autos' }) }, [id, !a])
  if (one) return id ? a ? <Edit key={id} a={a} /> : <TitleBar /> : <Fresh />
  return <><TitleBar right={autos.size > 0 && <B icon="plus" onClick={() => go({ at: 'auto' })}>New automation</B>}><h1 title="Automations">Automations</h1></TitleBar><div className="body">{autos.size ? <List /> : world.ready ? <None /> : null}</div></>
}
