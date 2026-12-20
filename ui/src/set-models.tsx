import { useMemo, useState } from 'react'
import { Select } from './setkit'
import './set-models.css'
import { AgentLogo, count, Icon, took } from './kit/kit'
import { likely, sums, useAsk } from './setdata'
import { agentName, modelOf, sAny, useSignal, useWorld } from './store'
import type { AgentKind, Task } from './types'

/// Settings, Models: how each model did in your own projects. Only numbers that are yours, and never a winner out of chance.

const FEW = 10
type Did = { key: string; agent: AgentKind; name: string; n: number; merged: number; checked: number; passed: number; ms: number | null }
/// A task counts once you decided: you merged it, or you deleted it while it had changes.
const decided = (t: Task, since: number) => Date.parse(t.deleted ?? t.since) > since && (t.state === 'merged' || (!!t.deleted && t.lines.files > 0))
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
  const time = useMemo(() => {
    const rows = data?.rows.filter(r => r.hour >= Math.floor(since / 3.6e6)) ?? []
    return new Map(sums(rows, (r) => r.task, (r) => r.ms).map((g) => [g.key, g.n]))
  }, [data, since])
  const name = (t: Task) => modelOf(t.agent, t.model)?.name ?? t.model ?? agentName(t.agent)
  const all: Did[] = sums([...w.tasks.values()].filter(t => decided(t, since)), (t) => `${t.agent} ${name(t)}`, () => 1).map((g) => {
    const took = g.of.map((t) => time.get(t.id)).filter((x): x is number => !!x).sort((a, b) => a - b), checked = g.of.filter((t) => t.checks.length)
    return { key: g.key, agent: g.of[0].agent, name: name(g.of[0]), n: g.n, merged: g.of.filter((t) => t.state === 'merged').length, checked: checked.length, passed: checked.filter((t) => t.checks.every((c) => c.ok)).length, ms: took.length ? took[Math.floor(took.length / 2)] : null }
  })
  const big = all.filter((m) => m.n >= FEW).sort((a, b) => b.merged / b.n - a.merged / a.n), [first, next] = big, clear = first && next && big.slice(1).every((m) => likely(first.merged, first.n)[0] > likely(m.merged, m.n)[1])
  const names = big.map((m) => m.name), [t, s] = !all.length ? ['Nothing to compare yet', 'This page fills when you merge tasks, or delete ones you don’t want.']
    : big.length < 2 ? ['Too early to compare', `It takes ${FEW} finished tasks with each of two models before the numbers say something.`]
      : clear ? [`${first.name} does best in your work`, `More of its tasks ended in a merge than with ${names.slice(1).join(' and ')}.`]
        : ['No clear winner yet for your work', `${names.slice(0, -1).join(', ')} and ${names.at(-1)} are too close to call.`]
  return <div className="set-in model-page">
    <div className="mod-h"><h2>{t}</h2><p>{s} {all.length > 0 && <span>You chose which model got which task, so harder work may have gone to one of them.</span>}</p></div>
    <div className="use-h"><h2>In your projects</h2>
      <span className="mod-period"><Select label="Compare models over the last" value={period} set={setPeriod} of={() => ['7 days', '14 days', '30 days'].map(n => [n, n])} /></span>
    </div>
    {all.length > 0 && <>
      <div className="tab mod-t" role="table" aria-label="Models"><div role="row" className="tab-h"><span role="columnheader">Model</span><span role="columnheader">Merged <small>0 to 100%</small></span><span role="columnheader">Passed its checks</span><span role="columnheader">Usual time</span></div>
        {all.sort((a, b) => b.n - a.n).map((m) => <div role="row" className="tab-r" key={m.key}><span role="cell"><AgentLogo a={m.agent} z={16} /><b title={m.name}>{m.name}</b><small title={count(m.n, 'task')}>{count(m.n, 'task')}{m.n >= FEW && m.n < 30 ? ', few' : ''}</small></span><Share k={m.merged} n={m.n} agent={m.agent} /><Share k={m.passed} n={m.checked} agent={m.agent} /><span role="cell">{m.ms ? took(m.ms) : ''}</span></div>)}</div></>}
    {!all.length && <p className="nothing-s">No decisions in the last {period}.</p>}
    <p className="set-foot"><Icon n="eye" z={15} /><span>{all.length ? `The band shows the likely range. Where bands overlap, the difference may be chance. A task counts when you merged it, or deleted it while it had changes. Checks are from the last run. With fewer than ${FEW} tasks you only see the count.` : 'Everything is counted on this computer, from your own tasks.'}</span></p>
  </div>
}
