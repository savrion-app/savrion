import { useMemo, useState } from 'react'
import { Select } from './setkit'
import './set-models.css'
import { AgentLogo, count, Icon, took } from './kit/kit'
import { likely, sums, tokens, useAsk } from './setdata'
import { agentName, modelOf, sAny, useSignal, useWorld } from './store'
import type { AgentKind, Task } from './types'

/// Settings, Models: how each model did in your own projects. Only numbers that are yours, and never a winner out of chance.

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
  const w = useWorld(); useSignal(sAny)
  const [period, setPeriod] = useState('30 days')
  const since = useMemo(() => Date.now() - parseInt(period, 10) * 864e5, [period])
  const { data } = useAsk({ cmd: 'usage.read', args: { days: 30 } }, 'usage')
  // How long each task worked, and how many new tokens it used, from the same rows as Usage.
  const per = useMemo(() => {
    const rows = data?.rows.filter(r => r.hour >= Math.floor(since / 3.6e6)) ?? []
    return { ms: new Map(sums(rows, (r) => r.task, (r) => r.ms).map((g) => [g.key, g.n])), size: new Map(sums(rows, (r) => r.task, (r) => r.input + r.output).map((g) => [g.key, g.n])) }
  }, [data, since])
  const name = (t: Task) => modelOf(t.agent, t.model)?.name ?? t.model ?? agentName(t.agent)
  const all: Did[] = sums([...w.tasks.values()].filter(t => decided(t, since)), (t) => `${t.agent} ${name(t)}`, () => 1).map((g) => {
    const checked = g.of.filter((t) => t.checks.length)
    return { key: g.key, agent: g.of[0].agent, name: name(g.of[0]), n: g.n, merged: g.of.filter((t) => t.state === 'merged').length, checked: checked.length, passed: checked.filter((t) => t.checks.every((c) => c.ok)).length,
      ms: middle(g.of.map((t) => per.ms.get(t.id) ?? 0)), size: middle(g.of.map((t) => per.size.get(t.id) ?? 0)) }
  }).sort((a, b) => b.n - a.n)
  const big = all.filter((m) => m.n >= FEW).sort((a, b) => b.merged / b.n - a.merged / a.n), [first, next] = big, clear = first && next && big.slice(1).every((m) => likely(first.merged, first.n)[0] > likely(m.merged, m.n)[1])
  const names = big.map((m) => m.name), [t, s] = !all.length ? ['Nothing to compare yet', 'This page fills as you merge tasks, or delete ones you don’t want.']
    : big.length < 2 ? ['Too early to compare', `It takes ${FEW} decided tasks with each of two models before the numbers say something.`]
      : clear ? [`${first.name} does best in your work`, `More of its tasks ended in a merge than with ${names.slice(1).join(' and ')}.`]
        : ['No clear winner yet for your work', `${names.slice(0, -1).join(', ')} and ${names.at(-1)} are too close to call.`]
  const total = all.reduce((n, m) => n + m.n, 0), short = all.filter((m) => m.n < FEW)
  return <div className="set-in model-page">
    <section className="mod-hero" aria-label="Verdict">
      <div className="mod-hero-t"><h2>{t}</h2><p>{s}{all.length > 0 && <span> You chose which model got which task, so harder work may have gone to one of them.</span>}</p></div>
      <div className="mod-stats" aria-label="Counted">
        <span><b>{total}</b><small>{total === 1 ? 'decided task' : 'decided tasks'}</small></span>
        <span><b>{all.length}</b><small>{all.length === 1 ? 'model' : 'models'}</small></span>
        <span className="mod-period"><Select label="Compare models over the last" value={period} set={setPeriod} of={() => ['7 days', '14 days', '30 days'].map(n => [n, n])} /></span>
      </div>
    </section>
    {all.length > 0 ? <section aria-label="In your projects">
      <div className="use-h"><h2>In your projects</h2><span>Your tasks only, counted on this computer</span></div>
      <div className="tab mod-t" role="table" aria-label="Models"><div role="row" className="tab-h"><span role="columnheader">Model</span><span role="columnheader">Merged <small>0 to 100%</small></span><span role="columnheader">Passed its checks</span><span role="columnheader">Usual time</span><span role="columnheader" title="New tokens per task, the middle one">Usual size</span></div>
        {all.map((m) => <div role="row" className="tab-r" key={m.key}><span role="cell"><AgentLogo a={m.agent} z={16} /><b title={m.name}>{m.name}</b><small title={m.n >= FEW && m.n < 30 ? 'Under 30 tasks the likely range is still wide' : undefined}>{count(m.n, 'task')}</small></span><Share k={m.merged} n={m.n} agent={m.agent} /><Share k={m.passed} n={m.checked} agent={m.agent} /><span role="cell">{m.ms ? took(m.ms) : '–'}</span><span role="cell" title={m.size ? `${m.size.toLocaleString('en')} new tokens` : undefined}>{m.size ? tokens(m.size) : '–'}</span></div>)}</div>
    </section> : <Empty period={period} />}
    {short.length > 0 && all.length > 0 && <section className="mod-soon" aria-label="Before a fair comparison">
      <div className="use-h"><h2>Before a fair comparison</h2><span>{FEW} decided tasks per model</span></div>
      {short.map((m) => <div key={m.key} className={`mod-go ${m.agent}`}><span><AgentLogo a={m.agent} z={16} /><b title={m.name}>{m.name}</b><small>{m.n} of {FEW}</small></span>
        <i role="progressbar" aria-label={`${m.name}: ${m.n} of ${FEW}`} aria-valuemin={0} aria-valuemax={FEW} aria-valuenow={m.n} style={{ '--at': m.n / FEW } as object} />
        <small>{FEW - m.n === 1 ? '1 more task' : `${FEW - m.n} more tasks`}</small></div>)}
    </section>}
    <details className="mod-how"><summary><Icon n="eye" z={15} /><span>How this is measured</span><Icon n="chevron-right" z={14} className="tw" /></summary>
      <p>A task counts when you merged it, or deleted it while it had changes. Merged is how many of those you kept. Checks are from the last run. The band is the likely range: where two bands overlap, the difference may be chance. With fewer than {FEW} tasks you only see the count. Time and size are the middle task, from the same numbers as Usage.</p></details>
  </div>
}

/// For most people the page starts empty. Then it says what fills it, and in which order.
function Empty({ period }: { period: string }) {
  return <section className="mod-empty" aria-label="How this fills">
    <ol>
      <li><span>1</span><b>Give tasks to different models</b><small>Pick the model in the box where you write, per task.</small></li>
      <li><span>2</span><b>Decide about each task</b><small>Merge what you keep, delete what you don’t. Both count.</small></li>
      <li><span>3</span><b>Compare after {FEW} each</b><small>Then you see how often each model’s work was kept.</small></li>
    </ol>
    <p className="nothing-s">No decided tasks in the last {period}.</p>
  </section>
}
