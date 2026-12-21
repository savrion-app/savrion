import { Fragment, useEffect, useState } from 'react'
import { accountName, asAccount, eachAccount, type PickAccount, type Seen } from './accounts'
import { helperModels } from './helper-model'
import { type ModelMenuProps, estimateOf, howToSetUp, isReady, notThere } from './composer'
import { AgentLogo, cx, Icon, Meter, usePop } from './kit/kit'
import { icons } from './mode'
import { brief, ModeList } from './modemenu'
import { keyOf } from './theme'
import { GetCodex, SignB, SignHow, SignMore } from './signs'
import { agentName, agentPrefs, effortName, modelOf, settingName, useWorld } from './store'
import type { AgentInfo, Effort } from './types'
import { planNow, usageTitle, useUsageNow } from './usage'

const hints: Record<Effort, string> = { low: 'Quick, for small things', medium: 'Everyday work', high: 'Thinks before it edits', extra: 'Hard bugs, big changes', max: 'For the hardest work' }
/// Effort as plain words in a row. Pointing at one says what it does; arrows move the choice.
function EffortRow({ list, value, set, agent }: { list: Effort[]; value: Effort; set: (e: Effort) => void; agent?: AgentInfo }) {
  const [look, setLook] = useState<Effort | null>(null), shown = look ?? value, est = estimateOf(agent, shown)
  const take = (k: number) => { const e = list[Math.min(list.length - 1, Math.max(0, k))]; if (e !== value) set(e) }
  return (
    <div className="effort">
      <div className="effort-s" role="radiogroup" aria-label="Effort" onMouseLeave={() => setLook(null)}
        onKeyDown={(e) => { const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0; if (d) { e.preventDefault(); take(list.indexOf(value) + d); const at = e.currentTarget; setTimeout(() => at.querySelector<HTMLElement>('[aria-checked=true]')?.focus()) } }}>
        <span>Effort</span>
        {list.map((e) => <button key={e} type="button" role="radio" aria-checked={e === value} tabIndex={e === value ? 0 : -1} className={cx(e === value && 'on')} onMouseEnter={() => setLook(e)} onFocus={() => setLook(e)} onBlur={() => setLook(null)} onClick={() => take(list.indexOf(e))}>{effortName[e]}</button>)}
      </div>
      <div className="effort-h"><span>{hints[shown]}</span>{est && <small className="effort-t">{est} a turn</small>}</div>
    </div>
  )
}

/// Where you pick an agent that doesn't have to ask: what Savrion can't keep safe then.
const late = 'It can do a step without asking first. Undo works for the files of your project, not for anything else on this computer.'
/// Above the models of an agent: its name, how much of its plan is used, and when that changes. Always there, so no model looks like another agent's.
const used = (a: Seen) => { const u = isReady(a) ? planNow(a) : null; return { u, words: !isReady(a) ? notThere(a).replace(/^./, (x) => x.toLowerCase()) : !u ? (a.kind === 'claude' || a.kind === 'codex' ? 'Usage unavailable' : '') : u.line } }
function PlanLine({ a, name }: { a: Seen; name?: string }) {
  useUsageNow()
  const { u, words } = used(a)
  return <div className="plan-l" title={u ? usageTitle(a) : undefined}><span>{agentName(a.kind)}{name && `, ${name}`}</span>
    <small>{words}</small></div>
}
/// The accounts of one agent, when there is more than one: whose plan this task uses.
function AccountLines({ a, p, fixed }: { a: AgentInfo; p: PickAccount; fixed: boolean }) {
  const cur = p.of(a.kind)
  return <div className="plan-a" role="radiogroup" aria-label={`Account for ${agentName(a.kind)}`}>{eachAccount(a).map((s) => {
    const id = s.account ?? '', on = id === cur, { u, words } = used(s)
    return <button key={id} type="button" role="radio" aria-checked={on} data-account={id || 'usual'} title={u ? usageTitle(s) : undefined} className={cx('model acc-o', on && 'on')} onClick={() => { if (!on) p.set(a.kind, id) }}>{u ? <Meter p={u.pct} z={14} tone={u.tone} /> : <Icon n="bot" z={14} className="dim" />}<b>{accountName(a.kind, s.account)}</b><small>{words}</small>{on && <Icon n="check" z={16} />}</button>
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
/// The one menu behind the composer's model button: models grouped by agent, the effort, and at the bottom how much the agent may
/// decide, which opens as a page of its own. Elsewhere (automations, issues, going back) it's only models and effort.
export function ModelMenu({ value, fixed, set, close, accounts, helpers, mode }: ModelMenuProps) {
  const box = usePop(close), [page, setPage] = useState(mode?.page ?? 'models')
  // Each agent only with the models the engine says it has. One that can't work yet shows how to set it up instead.
  const w = useWorld(), list = w.agents.map((a) => (accounts ? asAccount(a, accounts.of(a.kind)) : a)).filter((a) => (!fixed || a.kind === value.agent) && (!agentPrefs.off.includes(a.kind) || a.kind === value.agent) && (!isReady(a) ? a.kind !== 'fake' : a.acp || a.models.length > 0))
  // OpenCode can know hundreds of them.
  const [q, setQ] = useState(''), f = q.trim().toLowerCase(), many = list.reduce((n, a) => n + a.models.length, 0) > 14, fits = (a: AgentInfo, name: string) => !f || `${name} ${agentName(a.kind)}`.toLowerCase().includes(f)
  const here = list.find((a) => a.kind === value.agent), now = here && isReady(here) ? modelOf(value.agent, value.model, here.models) : null
  useEffect(() => { if (mode?.page) setPage(mode.page) }, [mode?.page])
  if (mode && page === 'mode') return (
    <div ref={box} className="menu models modes" role="dialog" aria-label={`How much may ${mode.agent} decide?`} data-shot="pick-menu">
      <button type="button" className="menu-h back" onClick={() => setPage('models')}><Icon n="arrow-left" z={14} />How much may {mode.agent} decide?<span>{keyOf('mode')}</span></button>
      <ModeList value={value.setting} agent={mode.agent} task={mode.task} set={(setting) => { close(); set({ setting }) }} />
    </div>
  )
  return (
    <div ref={box} className="menu models" role="dialog" aria-label="Model and effort" data-shot="pick-menu">
      {many && <label className="model-f"><Icon n="search" /><input type="text" aria-label="Search models" placeholder="Search models" value={q} autoComplete="off" spellCheck={false} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); box.current?.querySelector<HTMLElement>('.model')?.click() } }} /></label>}
      {/* Extension point: a rail of providers (one column, left of this list) and "Ask two" (two models answer the same message)
          plug in here, around the listbox. The earlier attempt is on the branch claude/picker, commit 61d6d7f. */}
      <div role="listbox" aria-label="Model">
        {list.filter((a) => !f || a.models.some((m) => fits(a, m.name))).map((a) => [accounts && a.accounts?.length ? <Fragment key={a.kind}><div className="plan-l"><span>{agentName(a.kind)}</span></div><AccountLines a={w.agents.find((x) => x.kind === a.kind)!} p={accounts} fixed={fixed} /></Fragment> : <PlanLine key={a.kind} a={a} />, ...(!isReady(a) ? [<div key={a.kind + ' how'} className="plan-how">{a.version === null ? a.kind === 'codex' && !a.found ? <>Install Codex CLI, then check again. <GetCodex /></> : howToSetUp(a) : <><SignHow a={a} /><SignB a={a} h={26} /><SignMore a={a} /></>}</div>] : !a.models.length ? [<button key={a.kind + ' own'} type="button" role="option" aria-selected={a.kind === value.agent} className={cx('model', a.kind === value.agent && 'on')} onClick={() => set({ agent: a.kind, model: null, effort: null })}><AgentLogo a={a.kind} z={16} /><b>Set in {agentName(a.kind)}</b>{a.kind === value.agent && <Icon n="check" z={16} />}</button>] : a.models.filter((m) => fits(a, m.name)).map((m) => {
          const on = a.kind === value.agent && m.id === now?.id
          return <button key={a.kind + m.id} type="button" role="option" aria-selected={on} className={cx('model', on && 'on')} onClick={() => set({ agent: a.kind, model: m.id, effort: value.effort && m.efforts.includes(value.effort) ? value.effort : m.efforts.includes('high') ? 'high' : (m.efforts[0] ?? null) })}>
            <AgentLogo a={a.kind} z={16} /><b>{m.name}</b>{on && <Icon n="check" z={16} />}</button>
        })), ...(isReady(a) && a.acp && !a.acp.asks_first ? [<p key={a.kind + ' asks'} className="plan-how">{late}</p>] : [])])}
        {!list.length && <p className="menu-f">No model is known yet. The agent then picks its own.</p>}
      </div>
      {helpers && here && !fixed && !accounts?.of(here.kind) && <HelperModels a={here} helpers={helpers} />}
      {now && now.efforts.length > 1 && <EffortRow key={now.id} list={now.efforts} value={value.effort ?? now.efforts[0]} agent={here} set={(effort) => set({ effort })} />}
      {mode && <button type="button" className="mode-r" aria-label={`Setting: ${settingName[value.setting]}. Change`} onClick={() => setPage('mode')}>
        <Icon n={icons[value.setting]} z={16} className={value.setting === 'on_its_own' ? 'amf' : undefined} /><b>{settingName[value.setting]}</b><small>{brief[value.setting]}</small><Icon n="chevron-right" z={14} /></button>}
    </div>
  )
}
