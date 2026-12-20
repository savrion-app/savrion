import { Fragment, useEffect, useRef, useState } from 'react'
import { accountName, asAccount, eachAccount, type PickAccount, rateKey, type Seen } from './accounts'
import { helperModels } from './helper-model'
import { type ModelMenuProps, estimateOf, howToSetUp, isReady, notThere } from './composer'
import { AgentLogo, cx, Icon, Ring, usePop } from './kit/kit'
import { GetCodex, SignB, SignHow, SignMore } from './signs'
import { agentName, agentPrefs, effortName, modelOf, useWorld } from './store'
import type { AgentInfo, Effort } from './types'
import { fullest, usageTitle, usageWords } from './usage'

const hints: Record<Effort, string> = { low: 'Quick, for small things', medium: 'Everyday work', high: 'Thinks before it edits', extra: 'Hard bugs, big changes', max: 'For the hardest work' }
/// One thick slider. The colour lies under the whole bar and opens up as far as you drag.
function EffortBar({ list, value, set, agent }: { list: Effort[]; value: Effort; set: (e: Effort) => void; agent?: AgentInfo }) {
  const bar = useRef<HTMLDivElement>(null), n = list.length, [at, setAt] = useState(Math.max(0, list.indexOf(value)))
  const x = (k: number) => (n === 1 ? 100 : (k / (n - 1)) * 100)
  const move = (cx: number) => { const r = bar.current!.getBoundingClientRect(); setAt(Math.round(Math.min(1, Math.max(0, (cx - r.left - 15) / (r.width - 30))) * (n - 1))) }
  // When the engine refuses, the old one is back.
  useEffect(() => setAt(Math.max(0, list.indexOf(value))), [value])
  const take = (k: number) => { setAt(k); if (list[k] !== value) set(list[k]) }
  return (
    <div className="effort">
      <div className="effort-h"><b>Effort</b><span>{hints[list[at]]}</span>{estimateOf(agent, list[at]) && <small className="effort-t">{estimateOf(agent, list[at])} a turn</small>}</div>
      <div ref={bar} className="bar" role="slider" tabIndex={0} aria-label="Effort" aria-valuemin={0} aria-valuemax={n - 1} aria-valuenow={at} aria-valuetext={effortName[list[at]]} style={{ '--at': x(at) / 100 } as React.CSSProperties}
        onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); move(e.clientX) }} onPointerMove={(e) => { if (e.buttons) move(e.clientX) }} onPointerUp={() => take(at)}
        onKeyDown={(e) => { const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0; if (d) { e.preventDefault(); take(Math.min(n - 1, Math.max(0, at + d))) } }}>
        <i className="bar-f" />{list.map((e, k) => <i key={e} className={cx('dot', k < at && 'in', k === at && 'no')} style={{ left: `calc(15px + (100% - 30px) * ${x(k) / 100})` }} />)}<i className="thumb" />
      </div>
      <div className="bar-l" aria-hidden>{list.map((e, k) => <button key={e} type="button" tabIndex={-1} className={k === at ? 'on' : undefined} style={{ left: `calc(15px + (100% - 30px) * ${x(k) / 100})` }} onClick={() => take(k)}>{effortName[e]}</button>)}</div>
    </div>
  )
}

/// Where you pick an agent that doesn't have to ask: what Savrion can't keep safe then.
const late = 'It can do a step without asking first. Undo works for the files of your project, not for anything else on this computer.'
/// Above the models of an agent: its name, how much of its plan is used, and when that changes. Always there, so no model looks like another agent's.
const used = (a: Seen) => { const l = isReady(a) ? fullest(a) : null, words = l ? usageWords(rateKey(a), l) : ''; return { l, words: !isReady(a) ? notThere(a).replace(/^./, (x) => x.toLowerCase()) : !l ? (a.kind === 'claude' || a.kind === 'codex' ? 'Usage unavailable' : '') : l.used < 100 && !words.endsWith('used') ? `${Math.round(l.used)}% used, ${words}` : words } }
function PlanLine({ a, name }: { a: Seen; name?: string }) {
  const { l, words } = used(a)
  return <div className="plan-l" title={l ? usageTitle(a) : undefined}>{l ? <Ring p={Math.min(100, l.used)} z={14} w={2.4} /> : <AgentLogo a={a.kind} z={14} />}<span>{agentName(a.kind)}{name && `, ${name}`}</span>
    <small>{words}</small></div>
}
/// The accounts of one agent, when there is more than one: whose plan this task uses.
function AccountLines({ a, p, fixed }: { a: AgentInfo; p: PickAccount; fixed: boolean }) {
  const cur = p.of(a.kind)
  return <div className="plan-a" role="radiogroup" aria-label={`Account for ${agentName(a.kind)}`}>{eachAccount(a).map((s) => {
    const id = s.account ?? '', on = id === cur, { l, words } = used(s)
    return <button key={id} type="button" role="radio" aria-checked={on} data-account={id || 'usual'} title={l ? usageTitle(s) : undefined} className={cx('model acc-o', on && 'on')} onClick={() => { if (!on) p.set(a.kind, id) }}>{l ? <Ring p={Math.min(100, l.used)} z={14} w={2.4} /> : <Icon n="bot" z={14} className="dim" />}<b>{accountName(a.kind, s.account)}</b><small>{words}</small>{on && <Icon n="check" z={16} />}</button>
  })}{fixed && <p className="plan-how">With another account this chat starts a new session there, with what was said so far.</p>}</div>
}
function HelperModels({ a, helpers }: { a: Seen; helpers: NonNullable<ModelMenuProps['helpers']> }) {
  const [picked, choose] = helpers, options = helperModels(a.kind, a.account ?? '')
  if (!options.length) return null
  return <div className="effort">
    <div className="effort-h"><b>Default for new subagents</b><span>Some subagents choose their own model.</span></div>
    <div role="radiogroup" aria-label="Default for new subagents">
      {[{ id: '', name: 'Agent decides' }, ...options].map(({ id, name }) => {
        const on = (picked?.id ?? '') === id
        return <button key={id} type="button" className={cx('model', 'acc-o', on && 'on')} role="radio" aria-checked={on} data-subagent-model={id}
          onClick={() => choose(!id || !a.version ? null : { id, version: a.version })}>
          <b>{name}</b>{on && <Icon n="check" z={16} />}
        </button>
      })}
    </div>
  </div>
}
export function ModelMenu({ value, fixed, set, close, accounts, helpers }: ModelMenuProps) {
  const box = usePop(close)
  // Each agent only with the models the engine says it has. One that can't work yet shows how to set it up instead.
  const w = useWorld(), list = w.agents.map((a) => (accounts ? asAccount(a, accounts.of(a.kind)) : a)).filter((a) => (!fixed || a.kind === value.agent) && (!agentPrefs.off.includes(a.kind) || a.kind === value.agent) && (!isReady(a) ? a.kind !== 'fake' : a.acp || a.models.length > 0))
  // OpenCode can know hundreds of them.
  const [q, setQ] = useState(''), f = q.trim().toLowerCase(), many = list.reduce((n, a) => n + a.models.length, 0) > 14, fits = (a: AgentInfo, name: string) => !f || `${name} ${agentName(a.kind)}`.toLowerCase().includes(f)
  const here = list.find((a) => a.kind === value.agent), now = here && isReady(here) ? modelOf(value.agent, value.model, here.models) : null
  return (
    <div ref={box} className="menu models" role="dialog" aria-label="Model and effort">
      {many && <label className="model-f"><Icon n="search" /><input type="text" aria-label="Search models" placeholder="Search models" value={q} autoComplete="off" spellCheck={false} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); box.current?.querySelector<HTMLElement>('.model')?.click() } }} /></label>}
      <div role="listbox" aria-label="Model">
        {list.filter((a) => !f || a.models.some((m) => fits(a, m.name))).map((a) => [accounts && a.accounts?.length ? <Fragment key={a.kind}><div className="plan-l"><AgentLogo a={a.kind} z={14} /><span>{agentName(a.kind)}</span></div><AccountLines a={w.agents.find((x) => x.kind === a.kind)!} p={accounts} fixed={fixed} /></Fragment> : <PlanLine key={a.kind} a={a} />, ...(!isReady(a) ? [<div key={a.kind + ' how'} className="plan-how">{a.version === null ? a.kind === 'codex' && !a.found ? <>Install Codex CLI, then check again. <GetCodex /></> : howToSetUp(a) : <><SignHow a={a} /><SignB a={a} h={26} /><SignMore a={a} /></>}</div>] : !a.models.length ? [<button key={a.kind + ' own'} type="button" role="option" aria-selected={a.kind === value.agent} className={cx('model', a.kind === value.agent && 'on')} onClick={() => set({ agent: a.kind, model: null, effort: null })}><AgentLogo a={a.kind} z={20} /><b>Set in {agentName(a.kind)}</b>{a.kind === value.agent && <Icon n="check" z={16} />}</button>] : a.models.filter((m) => fits(a, m.name)).map((m) => {
          const on = a.kind === value.agent && m.id === now?.id
          return <button key={a.kind + m.id} type="button" role="option" aria-selected={on} className={cx('model', on && 'on')} onClick={() => set({ agent: a.kind, model: m.id, effort: value.effort && m.efforts.includes(value.effort) ? value.effort : m.efforts.includes('high') ? 'high' : (m.efforts[0] ?? null) })}>
            <AgentLogo a={a.kind} z={20} /><b>{m.name}</b>{on && <Icon n="check" z={16} />}</button>
        })), ...(isReady(a) && a.acp && !a.acp.asks_first ? [<p key={a.kind + ' asks'} className="plan-how">{late}</p>] : [])])}
        {!list.length && <p className="menu-f">No model is known yet. The agent then picks its own.</p>}
      </div>
      {helpers && here && !fixed && !accounts?.of(here.kind) && <HelperModels a={here} helpers={helpers} />}
      {now && now.efforts.length > 1 && <EffortBar key={now.id} list={now.efforts} value={value.effort ?? now.efforts[0]} agent={here} set={(effort) => set({ effort })} />}
    </div>
  )
}
