import { Fragment, useMemo, useState } from 'react'
import { Seg, Select } from './setkit'
import './set-models.css'
import { AgentLogo, B, count, cx, Icon, Menu, took } from './kit/kit'
import { byAgent, likely, sums, tokens, useAsk } from './setdata'
import { type Last, lastPick, nextAgent, said, startOf } from './start-of'
import { own } from './starts'
import { agentName, agentPrefs, effortName, keep, modelOf, sAny, startEffort, useSignal, useWorld, world } from './store'
import type { AgentInfo, AgentKind, Effort, Id, Task } from './types'
import { go } from './ui'

/// Settings, Models: what new tasks start with, per agent, from the models each agent says it has. Below that, how each model
/// did in your own projects: only numbers that are yours, and never a winner out of chance.

const fullName = (k: AgentKind) => (k === 'claude' ? 'Claude Code' : k === 'codex' ? 'Codex' : agentName(k))
const usable = (a: AgentInfo) => a.version !== null && a.signed_in !== false
const isOff = (a: AgentInfo) => agentPrefs.off.includes(a.kind)

/// A choice here counts for the next new task with this agent, also when you chose another model in the box before.
function choose(k: AgentKind, c: { model?: string; effort?: Effort }) {
  agentPrefs.set({ ...(c.model && { model: { ...agentPrefs.model, [k]: c.model } }), ...(c.effort && { effort: { ...agentPrefs.effort, [k]: c.effort } }) })
  const l = keep.get<NonNullable<Last> | null>('choice', null); if (l?.agent === k) keep.set('choice', { ...l, model: null, effort: null })
}

export function Models() {
  const w = useWorld(); useSignal(agentPrefs.s); useSignal(own.s)
  // With an agent that is ready, one that isn't on this computer has nothing to set here. Settings, Agents says how to get it.
  const last = lastPick(), able = w.agents.some(usable), shown = w.agents.filter((a) => (!a.acp || a.acp.on !== false || a.version !== null) && (!able || a.version !== null || a.found)), next = nextAgent(shown, last)
  return <div className="set-in model-page">
    <Next a={next} last={last} />
    <section className="mod-agents" aria-label="Per agent">
      {shown.map((a, i) => <AgentModels key={a.kind} a={a} last={last} next={a.kind === next?.kind} i={i} />)}
      {!shown.length && <p className="nothing-s">No agent was found on this computer. <B k="gho" h={26} onClick={() => go({ at: 'settings', page: 'agents' })}>Open Agents</B></p>}
    </section>
    <Compare />
  </div>
}

/// What the next new task starts with, in one line, and the projects that start with something else.
function Next({ a, last }: { a: AgentInfo | undefined; last: Last }) {
  const w = useWorld(), s = a && startOf(a, last)
  const projects = Object.entries(own.all).flatMap(([id, o]) => { const p = w.projects.get(id), x = o.agent && w.agents.find((y) => y.kind === o.agent); if (!p || !o.agent) return []; const m = x ? modelOf(o.agent, o.model ?? null, x.models) ?? modelOf(o.agent, null, x.models) : undefined; return [{ id, name: p.name, kind: o.agent, line: said(m, o.effort ?? (x ? startEffort(o.agent, m) : null)) }] })
  return <section className="mod-next" aria-label="Used for new tasks">
    <div className="block-h"><span className="mod-h">New tasks start with</span></div>
    {a && s ? <>
      <div className="ln mod-next-l"><AgentLogo a={a.kind} z={20} /><span className="ln-t"><h2>{said(s.m, s.effort) || fullName(a.kind)}</h2>
          <span title="The box where you write can change it for one task">{fullName(a.kind)}{s.box ? ', as you picked it in the box last time' : ', the agent you used last'}</span></span></div>
      {projects.length > 0 && <ul className="mod-own" aria-label="Projects that start with something else">{projects.map((p) => <li key={p.id}><button type="button" className="ln to" onClick={() => go({ at: 'settings', page: 'project', project: p.id as Id })}><span className="ln-t"><b>{p.name}</b><span>{fullName(p.kind)}{p.line ? `, ${p.line}` : ''}, only in this project</span></span><Icon n="chevron-right" z={14} className="dim" /></button></li>)}</ul>}
    </> : <div className="ln mod-next-l"><span className="ln-t"><h2>No agent is ready</h2><span>Install Claude Code or Codex, or switch one on, and its models show here.</span></span>
      <B k="gho" after={<Icon n="chevron-right" z={12} className="dim" />} onClick={() => go({ at: 'settings', page: 'agents' })}>Open Agents</B></div>}
  </section>
}

const PILLS = 6
/// One agent: its models as you can pick them, the effort, and how long a turn of yours usually takes with it.
function AgentModels({ a, last, next }: { a: AgentInfo; last: Last; next: boolean; i: number }) {
  const [more, setMore] = useState(false), name = fullName(a.kind), off = isOff(a), ok = usable(a) && !off
  const s = startOf(a, last), cur = s.m, list = a.models
  const pills = list.length <= PILLS + 1 ? list : [...list.slice(0, PILLS).filter((m) => m.id !== cur?.id), ...(cur ? [cur] : [])].sort((x, y) => list.indexOf(x) - list.indexOf(y)).slice(0, PILLS)
  const est = a.estimates.find((e) => e.effort === s.effort), why = a.version === null ? (a.found ? 'Not answering yet' : 'Not on this computer') : a.signed_in === false ? 'Signed out' : off ? 'Off for new tasks' : null
  const def = list.find((m) => m.default)
  return <article className={cx('mod-a', !ok && 'mod-dim', next && 'mod-on')} aria-label={name}>
    <header className="block-h"><h2><AgentLogo a={a.kind} z={16} /><span>{name}</span>{a.version && <i>{a.version}</i>}</h2>
      {next && ok ? null : why ? <span className="mod-why">{why}<B k="gho" h={24} after={<Icon n="chevron-right" z={12} className="dim" />} onClick={() => go({ at: 'settings', page: 'agents' })}>Agents</B></span> : null}</header>
    {list.length > 0 ? <>
      <div className="ln"><span className="ln-t"><b>Model</b><span>{def ? `${name} picks ${def.name} by itself` : 'From the models it says it has now'}</span></span>
        <div className="mod-pick"><div className={pills.length > 1 ? 'seg mod-pills' : 'seg mod-pills one'} role="radiogroup" aria-label={`Model for new tasks with ${name}`}>{pills.map((m) => <button key={m.id} type="button" role="radio" aria-checked={m.id === cur?.id} disabled={!ok} title={m.default ? `${name} picks this one when nobody chooses` : undefined} onClick={() => choose(a.kind, { model: m.id })}>{m.name}</button>)}</div>
          {list.length > pills.length && <span className="drop down"><B k="gho" className="mod-more" off={!ok} aria-haspopup="menu" aria-expanded={more} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setMore(!more)}>{count(list.length - pills.length, 'more model')}</B>
            {more && <Menu className="end" label={`All models of ${name}`} close={() => setMore(false)} items={list.map((m) => ({ t: m.name, radio: true, on: m.id === cur?.id, do: () => choose(a.kind, { model: m.id }) }))} />}</span>}</div></div>
      <div className="ln"><span className="ln-t"><b>Effort</b><span className="mod-est">{cur && cur.efforts.length ? (est ? <>A turn usually takes <b>{took(est.ms)}</b>, from your last {count(est.turns, 'turn')}</> : a.estimates.length ? `No usual time yet at ${effortName[s.effort ?? cur.efforts[0]].toLowerCase()}` : 'The usual time of a turn shows after a few turns') : cur ? 'This model has no effort to choose' : 'Pick a model first'}</span></span>
        {cur && cur.efforts.length > 0 && <Seg label={`Effort for new tasks with ${name}`} value={s.effort ?? cur.efforts[0]} of={cur.efforts.map((e) => [e, effortName[e]])} set={(effort) => ok && choose(a.kind, { effort })} />}</div>
      {a.subagent_models?.length ? <div className="ln"><span className="ln-t"><b>Subagents</b><span>{a.subagent_models.map((id) => modelOf(a.kind, id, a.models)?.name ?? id).join(', ')}, chosen by {name}</span></span></div> : null}
    </> : <p className="mod-none">{why === 'Not on this computer' ? `Install ${name}, then its models show here.` : why === 'Signed out' ? `Sign in to ${name}, then its models show here.` : `${name} hasn’t said which models it has yet.`}</p>}
  </article>
}

// ---------- how each model did

const FEW = 10
type Did = { key: string; agent: AgentKind; name: string; n: number; merged: number; checked: number; passed: number; ms: number | null; size: number | null }
/// A task counts once you decided: you merged it, or you deleted it while it had changes.
const decided = (t: Task, since: number) => Date.parse(t.deleted ?? t.since) > since && (t.state === 'merged' || (!!t.deleted && t.lines.files > 0))
const middle = (x: number[]) => { const s = x.filter((n) => n > 0).sort((a, b) => a - b); return s.length ? s[Math.floor(s.length / 2)] : null }
const Share = ({ k, n, agent }: { k: number; n: number; agent: AgentKind }) => {
  if (n < FEW) return <span role="cell" className="dim-s">{n ? `${k} of ${n}` : 'None yet'}</span>
  const [a, b] = likely(k, n), p = Math.round((k / n) * 100)
  return <span role="cell" className={`band ${agent}`} title={`${k} of ${n}. Likely between ${Math.round(a * 100)}% and ${Math.round(b * 100)}%`}><i aria-hidden><u style={{ left: `${a * 100}%`, right: `${(1 - b) * 100}%` }} /><s style={{ left: `${(k / n) * 100}%` }} /></i><b>{p}%</b></span>
}
function Compare() {
  useSignal(sAny)
  const [period, setPeriod] = useState('30 days')
  const since = useMemo(() => Date.now() - parseInt(period, 10) * 864e5, [period])
  const { data, problem } = useAsk({ cmd: 'usage.read', args: { days: 30 } }, 'usage')
  // How long each task worked, and how many new tokens it used, from the same rows as Usage.
  const per = useMemo(() => {
    const rows = data?.rows.filter(r => r.hour >= Math.floor(since / 3.6e6)) ?? []
    return { ms: new Map(sums(rows, (r) => r.task, (r) => r.ms).map((g) => [g.key, g.n])), size: new Map(sums(rows, (r) => r.task, (r) => r.input + r.output).map((g) => [g.key, g.n])) }
  }, [data, since])
  // Before the first decision there is no period to choose.
  const ever = [...world.tasks.values()].some((t) => decided(t, Date.now() - 30 * 864e5))
  const name = (t: Task) => modelOf(t.agent, t.model)?.name ?? t.model ?? agentName(t.agent)
  const all: Did[] = sums([...world.tasks.values()].filter(t => decided(t, since)), (t) => `${t.agent} ${name(t)}`, () => 1).map((g) => {
    const checked = g.of.filter((t) => t.checks.length)
    return { key: g.key, agent: g.of[0].agent, name: name(g.of[0]), n: g.n, merged: g.of.filter((t) => t.state === 'merged').length, checked: checked.length, passed: checked.filter((t) => t.checks.every((c) => c.ok)).length,
      ms: middle(g.of.map((t) => per.ms.get(t.id) ?? 0)), size: middle(g.of.map((t) => per.size.get(t.id) ?? 0)) }
  }).sort((a, b) => b.n - a.n)
  const big = all.filter((m) => m.n >= FEW).sort((a, b) => b.merged / b.n - a.merged / a.n), [first, next] = big, clear = first && next && big.slice(1).every((m) => likely(first.merged, first.n)[0] > likely(m.merged, m.n)[1])
  const names = big.map((m) => m.name), verdict = !all.length ? null
    : big.length < 2 ? null // too early: each row says how far it is
      : clear ? `${first.name} does best in your work: more of its tasks ended in a merge than with ${names.slice(1).join(' and ')}.`
        : `No clear winner yet: ${names.slice(0, -1).join(', ')} and ${names.at(-1)} are too close to call.`
  const total = all.reduce((n, m) => n + m.n, 0)
  return <section className="mod-cmp" aria-label="How each model did">
    <div className="use-h"><h2 title={all.length ? `${count(total, 'decided task')}, counted on this computer` : 'Your tasks only, counted on this computer'}>How each model did in your projects</h2>
      {ever && <span className="mod-period"><Select label="Compare models over the last" value={period} set={setPeriod} of={() => ['7 days', '14 days', '30 days'].map(n => [n, n])} /></span>}</div>
    {verdict && <p className="mod-verdict" title="You chose which model got which task, so harder work may have gone to one of them">{verdict}</p>}
    {problem && <p className="mod-warn" role="status">Times and sizes can’t be read now, so they show as a dash. {problem.text}</p>}
    {all.length > 0 ? <div className="tab mod-t" role="table" aria-label="Models"><div role="row" className="tab-h"><span role="columnheader">Model</span><span role="columnheader" title="How many of the decided tasks you kept, 0 to 100%">Merged</span><span role="columnheader">Passed its checks</span><span role="columnheader">Usual time</span><span role="columnheader" title="New tokens per task, the middle one">Usual size</span></div>
      {byAgent(all, (m) => m.agent).map(([agent, part]) => <Fragment key={agent}><div role="row" className="tab-g"><span role="cell"><AgentLogo a={agent} z={14} />{agentName(agent)}</span></div>
      {part.map((m) => <div role="row" className="tab-r" key={m.key}><span role="cell"><b title={m.name}>{m.name}</b><small title={m.n < FEW ? `${FEW - m.n} more for a fair comparison` : m.n < 30 ? 'Under 30 tasks the likely range is still wide' : undefined}>{m.n < FEW ? `${m.n} of ${FEW} to compare` : count(m.n, 'task')}</small></span><Share k={m.merged} n={m.n} agent={m.agent} /><Share k={m.passed} n={m.checked} agent={m.agent} /><span role="cell">{m.ms ? took(m.ms) : '–'}</span><span role="cell" title={m.size ? `${m.size.toLocaleString('en')} new tokens` : undefined}>{m.size ? tokens(m.size) : '–'}</span></div>)}</Fragment>)}</div>
      : <ol className="mod-steps" aria-label="How this fills">
        <li className="ln"><span>1</span><span className="ln-t"><b>Give tasks to different models</b><span>Above, or per task in the box where you write.</span></span></li>
        <li className="ln"><span>2</span><span className="ln-t"><b>Decide about each task</b><span>Merge what you keep, delete what you don’t. Both count.</span></span></li>
        <li className="ln"><span>3</span><span className="ln-t"><b>Compare after {FEW} each</b><span>Then you see how often each model’s work was kept. {ever && `Nothing decided in the last ${period}.`}</span></span></li>
      </ol>}
    <details className="mod-how"><summary><span>How this is measured</span><Icon n="chevron-right" z={12} className="tw" /></summary>
      <p>Only your tasks, counted on this computer. You chose which model got which task, so harder work may have gone to one of them.</p>
      <p>A task counts when you merged it, or deleted it while it had changes. Merged is how many of those you kept. Checks are from the last run. The band is the likely range: where two bands overlap, the difference may be chance. With fewer than {FEW} tasks you only see the count. Time and size are the middle task, from the same numbers as Usage.</p></details>
  </section>
}
