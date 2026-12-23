import { type ReactNode, useState } from 'react'
import { AgentLogo, B, Icon, Menu, took } from './kit/kit'
import { type Last, lastPick, nextAgent, said, startOf } from './start-of'
import { own } from './starts'
import { agentName, agentPrefs, effortName, keep, modelOf, startEffort, useSignal, useWorld } from './store'
import type { AgentInfo, AgentKind, Effort, Id } from './types'
import { go } from './ui'

/// Settings, Agents and models: what new tasks start with. One button on the row of each agent for its model and effort, one line
/// that says which agent is next, and the projects that start with something else.

const fullName = (k: AgentKind) => (k === 'claude' ? 'Claude Code' : agentName(k))

/// A choice here counts for the next new task with this agent, also when you chose another model in the box before.
function choose(k: AgentKind, c: { model?: string; effort?: Effort }) {
  agentPrefs.set({ ...(c.model && { model: { ...agentPrefs.model, [k]: c.model } }), ...(c.effort && { effort: { ...agentPrefs.effort, [k]: c.effort } }) })
  const l = keep.get<NonNullable<Last> | null>('choice', null); if (l?.agent === k) keep.set('choice', { ...l, model: null, effort: null })
}

/// What the next new task with this agent gets, as the box where you write works it out. The menu has its models, then the effort.
export function StartsWith({ a, own: picks }: { a: AgentInfo; /** It chooses the models of its subagents itself. */ own?: boolean }) {
  useSignal(agentPrefs.s)
  const [on, setOn] = useState(false), { m, effort } = startOf(a, lastPick())
  if (!m) return <span />
  const now = said(m, effort), est = a.estimates.find((e) => e.effort === effort), subs = a.subagent_models?.map((id) => modelOf(a.kind, id, a.models)?.name ?? id) ?? []
  const foot = [est && `A turn usually takes ${took(est.ms)}.`, subs.length ? `${fullName(a.kind)} gives its subagents ${subs.join(', ')}.` : picks && 'It chooses the models of its subagents itself.'].filter(Boolean).join(' ')
  return <span className="drop down"><B k="gho" title={now} aria-label={`Model for new tasks, ${now}`} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setOn(!on)}>{m.name}{effort && ` · ${effortName[effort]}`}</B>
    {on && <Menu className="end start-m" label="Model for new tasks" head={<div className="menu-h">For new tasks</div>} foot={foot ? <p className="menu-f">{foot}</p> : undefined} close={() => setOn(false)}
      items={[...a.models.map((x) => ({ t: x.name, radio: true, on: x.id === m.id, do: () => choose(a.kind, { model: x.id }) })), null,
        ...(m.efforts.length > 1 ? m.efforts.map((e) => ({ t: `${effortName[e]} effort`, radio: true, on: e === effort, do: () => choose(a.kind, { model: m.id, effort: e }) })) : [])]} />}</span>
}

/// Which agent is next. With only one to choose from there is nothing to say.
export function useNext(): ReactNode {
  const w = useWorld(); useSignal(agentPrefs.s)
  const on = w.agents.filter((a) => a.version !== null && a.signed_in !== false && !agentPrefs.off.includes(a.kind)), last = lastPick(), a = nextAgent(w.agents, last)
  return on.length > 1 && a ? `New tasks start with ${fullName(a.kind)}${a.kind === last?.agent ? ', the agent you used last' : ''}.` : null
}

/// The projects with a choice of their own. More than two fold.
export function OwnStarts() {
  const w = useWorld(), [all, setAll] = useState(false); useSignal(own.s); useSignal(agentPrefs.s)
  const list = Object.entries(own.all).flatMap(([id, o]) => {
    const p = w.projects.get(id as Id), a = o.agent && w.agents.find((x) => x.kind === o.agent)
    if (!p || !o.agent) return []
    const m = a ? modelOf(o.agent, o.model ?? null, a.models) ?? modelOf(o.agent, null, a.models) : undefined
    return [{ id: p.id, name: p.name, kind: o.agent, line: said(m, o.effort ?? (a ? startEffort(o.agent, m) : null)) }]
  })
  return <>{(all || list.length < 3 ? list : []).map((p) => <button key={p.id} type="button" className="ln to own-start" onClick={() => go({ at: 'settings', page: 'project', project: p.id })}><AgentLogo a={p.kind} z={20} /><span className="ln-t"><b>{p.name}</b><span>Starts with {[fullName(p.kind), p.line].filter(Boolean).join(', ')}</span></span><Icon n="chevron-right" z={12} className="dim" /></button>)}
    {list.length > 2 && <button type="button" className="ln to agent-others" aria-expanded={all} onClick={() => setAll(!all)}><span className="ln-t"><b>{all ? 'Fewer projects' : `${list.length} projects start with something else`}</b></span><Icon n={all ? 'chevron-down' : 'chevron-right'} z={12} className="dim" /></button>}</>
}
