import { useEffect, useRef, useState } from 'react'
import './addskill.css'
import type { Offer } from './catalogue'
import { AgentLogo, B, count, Dialog, Icon, Mark } from './kit/kit'
import { PlugIcon } from './plugicon'
import * as m from './plugs'
import { shown, shownName } from './shown'
import { facts, stranger } from './skillfacts'
import { ask, shell, useWorld } from './store'
import type { AgentKind, Id, Problem, SkillFrom, SkillPlan } from './types'
import { say } from './ui'

/// Before a skill or a plugin of somebody else is added: whose it is, what it can do by itself and what it tells an agent. All of that
/// was written by a stranger, so it's shown as plain text. Nothing of it is on this computer until you say yes.

export type Put = (f: () => ReturnType<typeof ask>, bad?: (p: Problem) => void) => Promise<boolean | 'old'>
export const Agents2 = ({ all, to, set, off = [] }: { all: AgentKind[]; to: AgentKind[]; set: (l: AgentKind[]) => void; off?: AgentKind[] }) => <>{all.map((a) => <button key={a} type="button" role="checkbox" aria-checked={to.includes(a)} disabled={off.includes(a)} onClick={() => set(to.includes(a) ? to.filter((x) => x !== a) : [...to, a])}><i>{to.includes(a) && <Icon n="check" z={12} />}</i><AgentLogo a={a} z={16} />{m.nameOf(a)}</button>)}</>
const BOTH: AgentKind[] = ['claude', 'codex']
const look = (from: SkillFrom) => ask({ cmd: 'skills.look', args: { from } }).then((r) => { if (r.is !== 'skill_plan') throw { text: 'This doesn’t work yet.' }; return r.plan })

/// One of ours is text that we wrote, so one click is enough. It goes to each agent that is here and has nothing else with that name.
export async function addReady(o: Offer, id: string, project: Id | null, here: AgentKind[], put: Put): Promise<boolean> {
  try {
    const p = await look({ is: 'ready', id }), there = p.skills.flatMap((s) => s.there), to = here.filter((a) => !there.includes(a))
    if (!to.length) { say(`${m.both(here)} already ${here.length > 1 ? 'have' : 'has'} another skill with the name ${id}. Rename or remove that one first`, { bad: true }); return false }
    return !!await put(() => ask({ cmd: 'skills.add', args: { stamp: p.stamp, skills: p.skills.map((s) => s.name), agents: to, project } })) && (say(`${o.name} is added. Type / in a message to use it`), true)
  } catch (p) { say((p as Problem).text, { bad: true }); return false }
}

export function AddSkill({ from: first, offer, project, where, put, close, added }: { from: SkillFrom; offer?: Offer; project: Id | null; where: string; put: Put; close: () => void; added: () => void }) {
  const w = useWorld(), found = BOTH.filter((a) => w.agents.some((x) => x.kind === a && x.found)), here = found.length ? found : BOTH
  const [from, setFrom] = useState(first), [plan, setPlan] = useState<SkillPlan | null>(null), [out, setOut] = useState<ReadonlySet<string>>(new Set()), [to, setTo] = useState<AgentKind[]>(here), [read, setRead] = useState(''), [bad, setBad] = useState(''), [wait, setWait] = useState(false)
  const box = useRef<HTMLDivElement>(null), asked = useRef(0), again = from.is === 'changed'
  const load = () => {
    const mine = ++asked.current
    setBad(''); setPlan(null)
    look(from).then((p) => { if (mine === asked.current) { setPlan(p); setOut(new Set()); setTo(here.filter((a) => !p.skills.some((s) => s.there.includes(a)) && !(p.commands.length && !p.commands.some((c) => c.agent === a && !c.no)))) } }, (p: Problem) => { if (mine === asked.current) setBad(p.text) })
  }
  useEffect(() => { load(); return () => { ++asked.current } }, [from])
  useEffect(() => { box.current?.focus() }, [!!plan, from])
  const name = offer?.name ?? (plan ? shownName(plan.name) : ''), take = plan?.skills.filter((s) => !out.has(s.name)) ?? [], own = !!plan?.commands.length
  // The agents that can't get it, and why.
  const no = plan ? here.flatMap((a) => { const s = plan.skills.find((s) => s.there.includes(a)), c = plan.commands.filter((c) => c.agent === a); return s ? [{ a, why: `${m.nameOf(a)} already has another skill with the name ${shownName(s.name)}` }] : own && (!c.length || c.some((c) => c.no)) ? [{ a, why: c.find((c) => c.no)?.no ?? `It’s not made for ${m.nameOf(a)}` }] : [] }) : []
  const can = !!plan && !plan.no && !plan.choices.length && !wait && (again || (own || take.length > 0) && to.length > 0)
  const yes = async () => {
    if (!can) return
    setWait(true); setBad('')
    const ok = await put(() => ask({ cmd: 'skills.add', args: { stamp: plan.stamp, skills: take.map((s) => s.name), agents: to, project } }), (p) => setBad(p.text))
    setWait(false)
    if (!ok) return
    const many = plan.kind === 'plugin' && !own ? count(take.length, 'skill') : ''
    say(again ? `${name} is used again from the next message` : own ? `${name} is added. Agents have it from the next message` : `${many || name} ${take.length > 1 && many ? 'are' : 'is'} added. Type / in a message to use ${take.length > 1 ? 'them' : 'it'}`)
    close(); added()
  }
  const title = !plan ? offer ? `Add ${offer.name}?` : 'Looking at it' : plan.choices.length ? 'Which one do you want?' : again ? `${name} changed. Use it like this?` : `Add ${name}?`
  const link = plan && /^https:\/\//.test(plan.source) ? plan.source : offer?.source, l = plan ? facts(plan, offer) : []
  const kind = plan?.kind ?? offer?.kind ?? 'skill', about = offer?.about ?? (plan?.skills.length === 1 ? plan.skills[0].about : '')
  return <Dialog label={title} className="pl-add addsk" close={() => { if (!wait) close() }}>
    <div role="group" aria-label={title} aria-busy={!plan && !bad} tabIndex={-1} ref={box} className="pl-plan">
      <div className="pl-addh"><PlugIcon kind={kind} name={name || 'skill'} z={36} plain bare /><h2 dir="auto">{title}</h2></div>
      {about && !plan?.choices.length && <p dir="auto">{shownName(about).replace(/([^.!?…])$/, '$1.')}</p>}
      {!plan && !bad && <p role="status"><Mark s="work" /> Getting it from where it is, to show you what’s in it. Nothing runs.</p>}
      {plan && <>
        {again && <p>Someone or something changed it since you added it. Until you say yes, agents start without it.</p>}
        {plan.choices.length > 0 && <><p>There are {plan.choices.length} skills at this address. Look at one, and add what you want.</p>
          <ul className="addsk-c">{plan.choices.map((c) => <li key={JSON.stringify(c.from)}><button type="button" onClick={() => setFrom(c.from)}><Icon n="book-open" z={16} /><span dir="auto">{shownName(c.name)}</span><Icon n="chevron-right" z={14} className="dim" /></button></li>)}</ul></>}
        {l.length > 0 && <ul className="pl-facts">{l.map((f) => <li key={f.t}><Icon n={f.icon} z={16} /><span>{f.t}{f.list ? ':' : '.'}{f.list && <code className="addsk-l" tabIndex={0} dir="ltr">{f.list.slice(0, 40).map((x) => shown(x)).join('\n')}{f.list.length > 40 && `\nand ${f.list.length - 40} more`}</code>}</span></li>)}</ul>}
        {plan.skills.length > 0 && <ul className="addsk-s">{plan.skills.map((s) => { const open = read === s.name; return <li key={s.name}>
          {plan.skills.length > 1 && !again ? <label><input type="checkbox" checked={!out.has(s.name)} onChange={() => setOut((o) => { const n = new Set(o); if (!n.delete(s.name)) n.add(s.name); return n })} /><span><b dir="auto">{shownName(s.name)}</b>{s.about && <small dir="auto">{shownName(s.about)}</small>}</span></label> : null}
          <button type="button" className="a" aria-expanded={open} onClick={() => setRead(open ? '' : s.name)}>{open ? 'Hide what it says' : plan.skills.length > 1 ? 'Read it' : 'Read what it tells agents'}</button>
          {open && <pre tabIndex={0} dir="auto" aria-label={`The text of ${shownName(s.name)}`}>{shown(s.text)}</pre>}</li> })}</ul>}
        {plan.notes.filter((n) => n !== stranger(plan)).map((n) => <p key={n}>{m.apps(shown(n))}</p>)}
        {own && !plan.no && <div className="pl-keys"><p>{to.length > 1 ? 'The agents get it themselves' : `${m.both(to) || 'The agent'} gets it itself`}, always in the newest version. This runs when you say yes:</p>{plan.commands.filter((c) => to.includes(c.agent)).map((c) => <span key={c.agent + c.command} className="pl-cmd"><AgentLogo a={c.agent} z={16} /><span><code>{shown(c.command)}</code></span></span>)}</div>}
        {!again && !plan.no && !plan.choices.length && <div className="pl-l"><span>For</span><span className="pl-who"><Agents2 all={here} to={to} set={setTo} off={no.map((x) => x.a)} /><small>{project ? `Only in ${where}` : 'In every project'}</small>{no.map((x) => <small key={x.a} className="addsk-no">{shown(x.why)}.</small>)}</span></div>}
        {!again && !own && !plan.no && !plan.choices.length && take.length > 0 && <p>It becomes a folder in the skills of {m.both(to.length ? to : here)}, so it works outside Savrion too. Remove takes it out again.</p>}
        <div className="pl-from">{link && <small><button type="button" className="a" onClick={() => void shell()?.openUrl(link)}>Its page</button>{plan.version && !own && `, version ${shownName(plan.version)}`}</small>}{!link && plan.source && <code>{shown(plan.source)}</code>}</div>
        {plan.no && <p role="alert" className="bad"><Mark s="warn" /><span>{shown(plan.no)}</span></p>}
      </>}
      {bad && <p role="alert" className="bad"><Mark s="warn" /><span>{shown(bad)}</span></p>}
      <div className="acts">{from !== first && <><B k="gho" icon="arrow-left" off={wait} onClick={() => setFrom(first)}>Back</B><span className="gap" /></>}<B k="gho" off={wait} onClick={close}>{plan?.no ? 'Close' : again ? 'Not now' : 'Cancel'}</B>
        {bad && !plan ? <B k="pri" onClick={load}>Try again</B> : !plan?.no && !plan?.choices.length && <B k="pri" off={!can} onClick={() => void yes()}>{wait ? 'One moment' : again ? 'Use it' : take.length > 1 ? `Add ${take.length} skills` : 'Add'}</B>}</div>
    </div>
  </Dialog>
}
