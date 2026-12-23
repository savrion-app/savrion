import { Fragment, useMemo, useState } from 'react'
import { Select } from './setkit'
import './set-models.css'
import { AgentLogo, count, Icon, took } from './kit/kit'
import { byAgent, likely, sums, tokens, useAsk } from './setdata'
import { agentName, modelOf, sAny, useSignal, world } from './store'
import type { AgentKind, Task } from './types'

/// Settings, Agents and models, How each model did: only numbers of your own projects, and never a winner out of chance. What new tasks
/// start with is on the row of each agent (set-start.tsx).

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
export function Models() {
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
  return <div className="set-in model-page"><section className="mod-cmp" aria-label="How each model did">
    <div className="use-h"><h2 title={all.length ? `${count(total, 'decided task')}, counted on this computer` : 'Your tasks only, counted on this computer'}>In your projects</h2>
      {ever && <span className="mod-period"><Select label="Compare models over the last" value={period} set={setPeriod} of={() => ['7 days', '14 days', '30 days'].map(n => [n, n])} /></span>}</div>
    {verdict && <p className="mod-verdict" title="You chose which model got which task, so harder work may have gone to one of them">{verdict}</p>}
    {problem && <p className="mod-warn" role="status">Times and sizes can’t be read now, so they show as a dash. {problem.text}</p>}
    {all.length > 0 ? <div className="tab mod-t" role="table" aria-label="Models"><div role="row" className="tab-h"><span role="columnheader">Model</span><span role="columnheader" title="How many of the decided tasks you kept, 0 to 100%">Merged</span><span role="columnheader">Passed its checks</span><span role="columnheader">Usual time</span><span role="columnheader" title="New tokens per task, the middle one">Usual size</span></div>
      {byAgent(all, (m) => m.agent).map(([agent, part]) => <Fragment key={agent}><div role="row" className="tab-g"><span role="cell"><AgentLogo a={agent} z={14} />{agentName(agent)}</span></div>
      {part.map((m) => <div role="row" className="tab-r" key={m.key}><span role="cell"><b title={m.name}>{m.name}</b><small title={m.n < FEW ? `${FEW - m.n} more for a fair comparison` : m.n < 30 ? 'Under 30 tasks the likely range is still wide' : undefined}>{m.n < FEW ? `${m.n} of ${FEW} to compare` : count(m.n, 'task')}</small></span><Share k={m.merged} n={m.n} agent={m.agent} /><Share k={m.passed} n={m.checked} agent={m.agent} /><span role="cell">{m.ms ? took(m.ms) : '–'}</span><span role="cell" title={m.size ? `${m.size.toLocaleString('en')} new tokens` : undefined}>{m.size ? tokens(m.size) : '–'}</span></div>)}</Fragment>)}</div>
      : <ol className="mod-steps" aria-label="How this fills">
        <li className="ln"><span>1</span><span className="ln-t"><b>Give tasks to different models</b><span>In the box where you write, or for all new tasks on the page before this one.</span></span></li>
        <li className="ln"><span>2</span><span className="ln-t"><b>Decide about each task</b><span>Merge what you keep, delete what you don’t. Both count.</span></span></li>
        <li className="ln"><span>3</span><span className="ln-t"><b>Compare after {FEW} each</b><span>Then you see how often each model’s work was kept. {ever && `Nothing decided in the last ${period}.`}</span></span></li>
      </ol>}
    <details className="mod-how"><summary><span>How this is measured</span><Icon n="chevron-right" z={12} className="tw" /></summary>
      <p>Only your tasks, counted on this computer. You chose which model got which task, so harder work may have gone to one of them.</p>
      <p>A task counts when you merged it, or deleted it while it had changes. Merged is how many of those you kept. Checks are from the last run. The band is the likely range: where two bands overlap, the difference may be chance. With fewer than {FEW} tasks you only see the count. Time and size are the middle task, from the same numbers as Usage.</p></details>
  </section></div>
}
