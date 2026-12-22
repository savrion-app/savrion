import { Fragment, useMemo, useState } from 'react'
import { AgentLogo, B, count } from './kit/kit'
import { fullDay } from './times'
import { byAgent, dateOf, dayOf, projectName, sums, tokens, useAsk } from './setdata'
import { More, Seg, Select } from './setkit'
import { eachAccount, accountName, rateKey, type Seen } from './accounts'
import { AddCap, Caps } from './caps'
import { notThere } from './composer'
import { agentName, modelOf, useWorld, world } from './store'
import type { AgentKind, Limit, UsageLimit, UsageRow } from './types'
import { go, openTask } from './ui'
import { limitNow, useUsageNow } from './usage'
import { limitHead } from './usage-head'
import { UsageGraph } from './usage-graph'
import { SavedResets } from './resets'
import './set-meters.css'

/// Settings, Usage: how full your plans are, your own limits, where this window goes, and what used them. The answer comes first.

const HOUR = 3_600_000
const fresh = (l: Limit) => !l.resets || Date.parse(l.resets) > Date.now()
const Whose = ({ a }: { a: Seen }) => <span className="plan-n"><AgentLogo a={a.kind} z={20} /><span><b>{agentName(a.kind)}</b>{!!a.accounts?.length && <small title={accountName(a.kind, a.account)}>{accountName(a.kind, a.account)}</small>}</span></span>
/// How much is used is the word you look for, so it is the bright one. The rest of the sentence is quieter.
const Says = ({ s }: { s: string }) => { const m = /^(\d+% used)(.+)$/.exec(s); return <b>{m ? <>{m[1]}<span>{m[2]}</span></> : s}</b> }
/// One that can't work is set up on the page of the agents.
const Open = () => <B k="gho" h={26} onClick={() => go({ at: 'settings', page: 'agents' })}>Open Agents and models</B>
function Plan({ a }: { a: Seen }) {
  useUsageNow() // ticks, so the numbers move on by themselves
  const list = a.limits.filter(fresh), main = list.find((l) => l.name === '5 hours') ?? list[0], rest = list.filter((l) => l !== main)
  if (!main) return <div className="plan"><Whose a={a} /><span className="dim-s">{a.version === null || a.signed_in === false ? <>{notThere(a)} <Open /></> : 'Usage unavailable'}</span></div>
  const k = rateKey(a), m = limitNow(k, main)
  // The same parts on every row: how much, for which window, one static bar, and the other limits as words.
  return <div className="plan">
    <Whose a={a} />
    <div className={`plan-m ${m.tone}`} title={m.line}>
      <div className="plan-t"><Says s={limitHead(m, main)} /><small>{main.name}</small></div>
      <i className="plan-bar" aria-hidden><i style={{ width: `${Math.min(100, m.pct)}%` }} /></i></div>
    {rest.length > 0 && <div className="plan-r">{rest.map((l) => { const o = limitNow(k, l); return <span key={l.name} className={o.tone} title={o.line}>{l.name} <b>{o.pct}%</b></span> })}</div>}</div>
}

/// One bar for each day. What the bars say is also in words, for who can't see them.
function Days({ kind, days, top, of, say, last }: { kind: AgentKind; days: number[]; top: number; of: Map<number, number>; say: (n: number) => string; last: boolean }) {
  const w = [...of].filter(([d]) => days.includes(d)), most = w.reduce((m, x) => (x[1] > m[1] ? x : m), [0, 0]), today = days.at(-1)!
  return <div className="days" role="img" aria-label={`${agentName(kind)}: ${w.length ? `the most was ${say(most[1])}, on ${fullDay(dateOf(most[0]))}. Today ${say(of.get(today) ?? 0)}` : 'nothing in these days'}`}>
    <b title={agentName(kind)}><AgentLogo a={kind} z={15} /><span>{agentName(kind)}</span></b>
    <div className="bars">{days.map((d) => { const n = of.get(d) ?? 0; return <span key={d} className={d === today ? 'now' : undefined} title={`${fullDay(dateOf(d))}: ${n ? say(n) : 'nothing'}`}>{(d === most[0] || d === today) && n > 0 && <em style={{ bottom: `calc(${Math.min(100, (n / top) * 100)}% + 3px)` }}>{say(n)}</em>}<i style={{ height: `${Math.min(100, (n / top) * 100)}%` }} className={n ? undefined : 'zero'} /></span> })}</div>
    {last && <div className="names" aria-hidden>{days.map((d) => <span key={d} className={d === today ? 'now' : undefined}>{d === today ? 'Today' : dateOf(d).getDate()}</span>)}</div>}</div>
}
const fill = <K,>(m: Map<K, number>, k: K, n: number, add: boolean) => m.set(k, add ? (m.get(k) ?? 0) + n : Math.max(m.get(k) ?? 0, n))
function Chart({ rows, limits }: { rows: UsageRow[]; limits: UsageLimit[] }) {
  const days = useMemo(() => { const t = dayOf(Date.now()); return Array.from({ length: 14 }, (_, i) => t - 13 + i) }, []), five = limits.filter((l) => l.name === '5 hours')
  const [by, setBy] = useState<'plan' | 'tokens'>(five.length ? 'plan' : 'tokens'), plan = by === 'plan', of = new Map<AgentKind, Map<number, number>>()
  for (const x of plan ? five : rows) { const m = of.get(x.agent) ?? new Map<number, number>(); of.set(x.agent, m); fill(m, dayOf(x.hour * HOUR), 'used' in x ? x.used : x.input + x.output, !plan) }
  const top = plan ? 100 : Math.max(1, ...[...of.values()].flatMap((m) => days.map((d) => m.get(d) ?? 0))), all = [...of].sort(([a], [b]) => a.localeCompare(b))
  if (!all.length && !five.length) return null
  return <section aria-label="The last 2 weeks"><div className="use-h"><h2>{plan ? 'Highest 5-hour use per day' : 'New tokens per day'}, last 2 weeks</h2>{five.length > 0 && <Seg label="What the bars show" value={by} of={[['plan', 'Plan'], ['tokens', 'Tokens']]} set={setBy} />}</div>
    {!all.length && <p className="nothing-s">No token counts for these days.</p>}
    {all.map(([k, m], i) => <Days key={k} kind={k} days={days} top={top} of={m} say={(n) => (plan ? `${Math.round(n)}%` : tokens(n))} last={i === all.length - 1} />)}</section>
}

const spansOf = [['1', 'Today'], ['7', '7 days'], ['30', '30 days']] as [string, string][]
const modelName = (r: UsageRow) => (r.model ? modelOf(r.agent, r.model)?.name ?? r.model : `${agentName(r.agent)}, model not known`)
export function Usage() {
  const w = useWorld(), { data, problem, again } = useAsk({ cmd: 'usage.read', args: { days: 30 } }, 'usage', 30_000)
  const [by, setBy] = useState<'task' | 'model' | 'project'>('task'), [span, setSpan] = useState('7'), [more, setMore] = useState(false), [cap, setCap] = useState<string | null>(null)
  const rows = useMemo(() => (data?.rows ?? []).filter((r) => dayOf(r.hour * HOUR) > dayOf(Date.now()) - Number(span)), [data, span])
  const list = sums(rows, (r) => (by === 'task' ? r.task : by === 'model' ? `${r.agent} ${modelName(r)}` : r.project), (r) => r.input + r.output), sum = list.reduce((n, g) => n + g.n, 0), shown = more ? list : list.slice(0, 8)
  const turn = <T,>(f: (v: T) => void) => (v: T) => { f(v); setMore(false) }
  const plans = w.agents.filter((a) => a.version !== null && (!a.acp || a.limits.length > 0)).flatMap(eachAccount)
  // Every agent the graphs show has a row here, also one that is signed out or gone now.
  const graphed = new Set([...(data?.limits ?? []), ...(data?.rows ?? [])].map((x) => x.agent))
  const listed = [...plans, ...w.agents.filter((a) => graphed.has(a.kind) && !plans.some((p) => p.kind === a.kind))]
  return <div className="set-in use-p">
    <section aria-label="Plans"><div className="use-h"><h2 title="Reported by each agent. Savrion doesn’t buy extra usage">Accounts</h2><AddCap at={cap} setAt={setCap} /></div>
      {listed.length ? <>
        {listed.map((a) => <Fragment key={rateKey(a)}><Plan a={a} /><SavedResets a={a} /></Fragment>)}
      </> : <p className="nothing-s">{w.agents.some(a => a.version !== null) ? 'No agent has reported a plan.' : <>No agent is installed yet. <Open /></>}</p>}
    </section>
    <Caps at={cap} setAt={setCap} />
    {/* The lines need what was seen before: until then its place is kept. */}
    {data || problem ? <UsageGraph plans={plans} history={data?.limits ?? []} /> : plans.some((a) => a.limits.some((l) => fresh(l) && l.used > 0)) && <section aria-label="This window"><div className="use-h"><h2>{plans.every((a) => !a.limits.length || a.limits.some((l) => l.name === '5 hours')) ? 'This 5-hour window' : 'This window'}</h2></div><div className="wait-s burn-w" /></section>}
    {data && <Chart key={data.limits.some((l) => l.name === '5 hours') ? 'plan' : 'no'} rows={data.rows} limits={data.limits} />}
    <section aria-label="What used it"><div className="use-h"><h2>What used it</h2>{(!data || data.rows.length > 0) && <><Seg label="Grouped by" value={by} of={[['task', 'Tasks'], ['model', 'Models'], ['project', 'Projects']]} set={turn(setBy)} /><Select label="Days" value={spansOf.find((x) => x[0] === span)![1]} of={() => spansOf.map(([, t]) => [t, t])} set={(t) => turn(setSpan)(spansOf.find((x) => x[1] === t)![0])} /></>}</div>
      {!data ? (problem ? <p className="nothing-s" role="alert">{problem.text} <B k="gho" h={26} onClick={() => void again()}>Try again</B></p> : <div className="wait-s tall" aria-label="Adding it up" />)
        : list.length ? <div className="tab use-t" role="table" aria-label="What used it"><div role="row" className="tab-h"><span role="columnheader">{by === 'task' ? 'Task' : by === 'model' ? 'Model' : 'Project'}</span><span role="columnheader">Share</span><span role="columnheader">New tokens</span><span role="columnheader" title="What an agent had read before. It costs far less of a plan">Read again</span><span role="columnheader">Answers</span></div>
          {/* Each agent's logo once, over its rows, in the order of the biggest share. */}
          {(by === 'project' ? [[null, shown] as const] : byAgent(shown, (g) => g.of.at(-1)!.agent)).map(([agent, part]) => <Fragment key={agent ?? 'all'}>
          {agent && <div role="row" className="tab-g"><span role="cell"><AgentLogo a={agent} z={14} />{agentName(agent)}</span></div>}
          {part.map((g) => {
            const r = g.of.at(-1)!, t = by === 'task' ? world.tasks.get(r.task) : undefined, name = by === 'task' ? t?.title ?? r.title : by === 'model' ? modelName(r) : projectName(r.project), old = g.of.reduce((n, x) => n + x.cached, 0)
            const share = sum ? g.n / sum : 0
            const cells = <><span role="cell"><b title={name}>{name}</b></span><span role="cell"><i className="part" style={{ '--at': share } as object} /><em>{Math.round(share * 100)}%</em></span><span role="cell" className="much" title={g.n.toLocaleString('en')}>{tokens(g.n)}</span><span role="cell" title={old.toLocaleString('en')}>{tokens(old)}</span><span role="cell">{g.of.reduce((n, x) => n + x.turns, 0)}</span></>
            return t && !t.deleted ? <button type="button" role="row" key={g.key} className="tab-r" title={`Open ${name}`} onClick={() => openTask(t)}>{cells}</button> : <div role="row" key={g.key} className="tab-r">{cells}</div>
          })}</Fragment>)}
          {list.length > 8 && <B k="gho" className="more-b" aria-expanded={more} onClick={() => setMore(!more)}>{more ? 'Show less' : `${list.length - 8} more`}</B>}</div>
          : <p className="nothing-s">{!data.rows.length ? 'Nothing yet. What your tasks use shows here.' : span === '1' ? 'Nothing was used today.' : `No task used anything in the last ${span} days.`}</p>}</section>
    {data && data.rows.length > 0 && <More t="What counts here"><p>Counted from {count(new Set(data.rows.map((r) => r.task)).size, 'chat')} in Savrion. What you use in other programs is in the plans above, not in this list.</p></More>}
  </div>
}
