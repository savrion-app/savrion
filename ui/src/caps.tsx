import { useEffect, useRef, useState } from 'react'
import './accounts.css'
import { tell } from './ask'
import { AgentLogo, B, Icon, Mark, Menu } from './kit/kit'
import { readNumber } from './number'
import { Seg } from './setkit'
import { agentName, ask, caps, sCaps, useSignal, useWorld } from './store'
import type { AgentKind, Cap, CapPer, CapUnit, Problem } from './types'
import { say, withUndo } from './ui'

/// Settings, Usage: limits that you set yourself. There is none until you make one. Only numbers that an agent really says.

const nf = new Intl.NumberFormat('en', { maximumFractionDigits: 2 }), usd = new Intl.NumberFormat('en', { style: 'currency', currency: 'USD', maximumFractionDigits: 3 })
const amount = (u: CapUnit, n: number) => (u === 'percent' ? `${nf.format(n)}%` : u === 'money' ? usd.format(n) : `${n >= 1e6 ? `${nf.format(n / 1e6)} million` : nf.format(Math.round(n))} tokens`)
const perWords: Record<CapPer, string> = { task: 'for each task', day: 'a day', week: 'a week' }
const nameOf = (c: Cap) => `${c.agent ? agentName(c.agent) : 'Every agent'}, ${amount(c.unit, c.amount)} ${c.unit === 'percent' ? `of the plan (${c.limit})` : perWords[c.per]}`

const Down = () => <Icon n="chevron-down" z={12} className="dim" />
function Edit({ was, close }: { was: Cap | null; close: () => void }) {
  const w = useWorld(), there = w.agents.filter((a) => a.version !== null), able = there.filter((a) => a.counts?.length || a.limits.length)
  const [c, setC] = useState<Cap>(() => was ?? { id: '', agent: null, unit: 'tokens', per: 'day', amount: 0, more: 0 }), [n, setN] = useState(was ? String(+was.amount.toFixed(was.amount < 1 ? 3 : 2)) : ''), [menu, setMenu] = useState<'who' | 'limit' | null>(null), [bad, setBad] = useState(''), el = useRef<HTMLInputElement>(null)
  useEffect(() => el.current?.focus(), [])
  const a = w.agents.find((x) => x.kind === c.agent), names = a ? [...new Set([a, ...(a.accounts ?? [])].flatMap((x) => x.limits.map((l) => l.name)))] : []
  const says = (u: CapUnit) => (u === 'percent' ? names.length > 0 : a ? !!a.counts?.includes(u) : able.some((x) => x.counts?.includes(u)))
  // What can't be known isn't offered.
  const units = ([['tokens', 'Tokens'], ['money', 'Money'], ['percent', 'Percent of the plan']] as [CapUnit, string][]).filter(([u]) => says(u)), unit = says(c.unit) ? c.unit : units[0]?.[0] ?? 'tokens', limit = c.limit && names.includes(c.limit) ? c.limit : names[0]
  const silent = c.agent ? [] : there.filter((x) => x.kind !== 'fake' && !x.counts?.includes(unit)).map((x) => agentName(x.kind))
  const typed = n.trim() ? readNumber(n, unit === 'tokens' ? 'Tokens are whole numbers. For a million and a half, type 1,500,000' : undefined) : null, num = typed && 'n' in typed ? typed.n : 0
  const why = !typed ? '' : 'why' in typed ? typed.why : num <= 0 ? 'Type a number above zero' : unit === 'percent' && num > 100 ? 'Type 100 percent or less' : '', can = num > 0 && !why
  // What was understood, in full, before it counts.
  const means = can ? `Stops at ${unit === 'tokens' ? `${nf.format(num)} tokens` : amount(unit, num)} ${unit === 'percent' ? `of the plan (${limit})` : perWords[c.per]}` : ''
  const send = async () => {
    if (!can) return
    try { await ask({ cmd: 'cap.set', args: { cap: { ...c, unit, limit: unit === 'percent' ? limit : null, amount: num, used: null, more: 0 } } }); say(was ? 'The limit is changed' : 'The limit counts from now on'); close() } catch (p) { setBad((p as Problem).text) }
  }
  const pick = (agent: AgentKind | null) => setC({ ...c, agent })
  return <form className="agent-add cap-f" aria-label={was ? 'Change this limit' : 'Add a limit'} onSubmit={(e) => { e.preventDefault(); void send() }} onKeyDown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); close() } }}>
    <div className="cap-l"><span>For</span><span className="drop down"><B aria-haspopup="menu" aria-expanded={menu === 'who'} aria-label={`For ${c.agent ? agentName(c.agent) : 'every agent'}`} after={<Down />} onClick={() => setMenu(menu ? null : 'who')}>{c.agent ? agentName(c.agent) : 'Every agent'}</B>
      {menu === 'who' && <Menu label="For" close={() => setMenu(null)} items={[{ t: 'Every agent', radio: true, on: !c.agent, do: () => pick(null) }, ...able.map((x) => ({ t: agentName(x.kind), radio: true, on: c.agent === x.kind, do: () => pick(x.kind) }))]} />}</span></div>
    {units.length > 1 && <div className="cap-l"><span>Count</span><Seg label="Count" value={unit} of={units} set={(u) => { setC({ ...c, unit: u }); setN('') }} /></div>}
    <div className="cap-l"><span>Stop at</span><span className="cap-n"><input ref={el} type="text" inputMode="decimal" aria-label="Stop at" aria-invalid={!!(bad || why)} aria-describedby="cap-is" value={n} autoComplete="off" onChange={(e) => { setN(e.target.value); setBad('') }} />
      {unit === 'percent' ? <><span>% of</span>{names.length > 1 ? <span className="drop down"><B aria-haspopup="menu" aria-expanded={menu === 'limit'} aria-label={`Which limit of the plan: ${limit}`} after={<Down />} onClick={() => setMenu(menu ? null : 'limit')}>{limit}</B>
        {menu === 'limit' && <Menu label="Which limit of the plan" close={() => setMenu(null)} items={names.map((t) => ({ t, radio: true, on: t === limit, do: () => setC({ ...c, limit: t }) }))} />}</span> : <span>{limit}</span>}</>
        : <><span>{unit === 'money' ? 'US dollars' : 'tokens'}</span><Seg label="For how long" value={c.per} of={[['task', 'Each task'], ['day', 'A day'], ['week', 'A week']]} set={(per) => setC({ ...c, per })} /></>}</span></div>
    <p>{unit === 'percent' ? 'As the agent says it, so what you use outside Savrion counts too.' : unit === 'money' ? 'As the agent counts it, when it’s paid per use.' : 'New tokens, read and written in Savrion. What an agent reads again doesn’t count.'} At the limit the agent finishes its step, everything stays, and you choose: go on, hand it to another agent, or stop.{silent.length > 0 && ` ${silent.join(' and ')} ${silent.length === 1 ? 'doesn’t' : 'don’t'} say this, so that isn’t counted.`}</p>
    {bad && <p role="alert" className="bad"><Mark s="warn" />{bad}</p>}
    <div><B k="pri" off={!can} onClick={() => void send()}>{was ? 'Save' : 'Set this limit'}</B><B k="gho" onClick={close}>Cancel</B><output id="cap-is" className="cap-is">{why || means}</output></div><input type="submit" hidden /></form>
}

function Row({ c, edit }: { c: Cap; edit: () => void }) {
  const most = c.amount + c.more, used = c.used ?? null, each = c.per === 'task' && c.unit !== 'percent', name = nameOf(c)
  const remove = async () => { if (await tell({ cmd: 'cap.remove', args: { id: c.id } })) say('The limit is gone', { undo: () => void tell({ cmd: 'cap.set', args: { cap: { ...c, id: '', used: null, more: 0 } } }) }) }
  return <div className={`cap${used !== null && used >= most ? ' full' : ''}`} data-cap={c.id}>{c.agent ? <AgentLogo a={c.agent} z={20} /> : <Icon n="layers" z={16} />}<span><b>{name}</b></span>
    <span className="cap-u">{used === null ? each ? 'Counts for each task by itself' : 'Not known yet' : <>{amount(c.unit, used).replace(' tokens', '')} used{c.more > 0 && `, you added ${amount(c.unit, c.more)}`}<i style={{ '--at': `${Math.min(100, (used / most) * 100)}%` } as object} /></>}</span>
    <span className="cap-x"><B k="gho" icon="pencil" lab={`Change: ${name}`} onClick={edit} /><B k="gho" icon="trash" lab={`Remove: ${name}`} onClick={() => withUndo(remove)} /></span></div>
}
/// Which one is open: the id of a limit, '' for a new one, null for none.
type At = { at: string | null; setAt: (at: string | null) => void }
/// Without limits there is no empty group for them: the way to make one stands beside Accounts.
export function AddCap({ at, setAt }: At) {
  useSignal(sCaps)
  return caps.list.length || at !== null ? null : <span role="group" aria-label="Your limits"><B k="gho" icon="plus" onClick={() => setAt('')}>Add a limit</B></span>
}
export function Caps({ at, setAt }: At) {
  useSignal(sCaps)
  const all = caps.list, shut = () => setAt(null)
  if (!all.length && at === null) return null
  return <section aria-label="Your limits"><div className="use-h"><h2>Your limits</h2>{at === null && <B k="gho" icon="plus" onClick={() => setAt('')}>Add a limit</B>}</div>
    {all.map((c) => (at === c.id ? <Edit key={c.id} was={c} close={shut} /> : <Row key={c.id} c={c} edit={() => setAt(c.id)} />))}
    {at === '' && <Edit was={null} close={shut} />}</section>
}
