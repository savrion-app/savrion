import { useEffect, useRef, useState } from 'react'
import { B, count, cx, Icon, Menu } from './kit/kit'
import { countsIn, house, readRules, setRules, useRules } from './setdata'
import { Found, Switch } from './setkit'
import { useWorld } from './store'
import type { HouseRule, Id, Problem } from './types'
import { say, useLayer } from './ui'

/// Settings, Rules: what you want of every agent, in your own words.

const keepThem = (rules: HouseRule[]) => setRules(rules).catch((p: Problem) => say(p.text))
const where = (r: HouseRule, name: (id: Id) => string | undefined) => (!r.projects.length ? 'All projects' : r.projects.map((id) => name(id) ?? 'a project that isn’t in the list').join(', '))

/// Where a rule counts. Nothing chosen: everywhere.
function Where({ of, set, label }: { of: Id[]; set: (p: Id[]) => void; label: string }) {
  const w = useWorld(), [on, setOn] = useState(false), names = of.map((id) => w.projects.get(id)?.name).filter(Boolean)
  return <span className="drop down"><B k="gho" aria-label={label} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setOn(!on)}><span className="cut" title={names.join(', ')}>{!names.length ? 'All projects' : names.length > 2 ? count(names.length, 'project') : names.join(', ')}</span></B>
    {on && <Menu className="end" label="Where it counts" close={() => setOn(false)} items={[{ t: 'All projects', radio: true, on: !of.length, do: () => set([]) }, null, ...[...w.projects.values()].sort((a, b) => a.name.localeCompare(b.name)).map((p) => ({ t: p.name, sub: p.folder, radio: true, on: of.includes(p.id), do: () => set(of.includes(p.id) ? of.filter((x) => x !== p.id) : [...of, p.id]) }))]} />}</span>
}
/// New, or one that you change. Ctrl Enter or Enter keeps it, Esc leaves it as it was.
function Edit({ r, done }: { r: HouseRule; done: (r: HouseRule | null) => void }) {
  const [text, setText] = useState(r.text), [projects, setProjects] = useState(r.projects), el = useRef<HTMLTextAreaElement>(null), ok = text.trim() !== ''
  useLayer(() => done(null)); useEffect(() => { const t = el.current!; t.focus(); t.setSelectionRange(t.value.length, t.value.length) }, [])
  useEffect(() => { const t = el.current!; t.style.height = 'auto'; t.style.height = t.scrollHeight + 'px' }, [text])
  return <div className="rule-e" role="group" aria-label={r.text ? 'Change this rule' : 'New rule'}>
    <textarea ref={el} rows={1} aria-label="The rule, in your own words" placeholder="Such as: answer in English, or never change files in the refunds folder" value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); if (ok) done({ ...r, text, projects }) } }} />
    <div><Where of={projects} set={setProjects} label="Where it counts" /><span className="gap" /><B k="gho" onClick={() => done(null)}>Cancel</B><B k="pri" off={!ok} onClick={() => done({ ...r, text, projects })}>{r.text ? 'Save' : 'Add rule'}</B></div></div>
}
export function RuleRow({ r, q, edit }: { r: HouseRule; q?: string; edit?: () => void }) {
  const w = useWorld(), [menu, setMenu] = useState(false), all = house.rules ?? []
  const put = (c: Partial<HouseRule>) => void keepThem(all.map((x) => (x.id === r.id ? { ...x, ...c } : x)))
  const remove = () => { const i = all.findIndex((x) => x.id === r.id); void keepThem(all.filter((x) => x.id !== r.id)); say('Rule deleted', { undo: () => { const now = house.rules ?? []; void keepThem([...now.slice(0, i), r, ...now.slice(i)]) } }) }
  return <div className={cx('rule', !r.on && 'off')}><b><Found t={r.text} q={q} /></b>
    {edit ? <Where of={r.projects} set={(projects) => put({ projects })} label={`Where it counts: ${where(r, (id) => w.projects.get(id)?.name)}`} /> : <small>{where(r, (id) => w.projects.get(id)?.name)}</small>}
    {edit && <span className="drop down"><B k="gho" icon="ellipsis" lab={`More for “${r.text.slice(0, 40)}”`} aria-haspopup="menu" aria-expanded={menu} onClick={() => setMenu(!menu)} />{menu && <Menu className="end" label="More" close={() => setMenu(false)} items={[{ t: 'Change', icon: 'pencil', do: edit }, { t: 'Delete', icon: 'trash', do: remove }]} />}</span>}
    <Switch label={`Use this rule: ${r.text.slice(0, 60)}`} on={r.on} set={(on) => put({ on })} /></div>
}
export function Rules({ project }: { project?: Id }) {
  const w = useWorld(), rules = useRules(), [at, setAt] = useState<Id | 'new' | null>(null), [bad, setBad] = useState(false)
  useEffect(() => { void readRules().then(() => setBad(false), () => setBad(true)) }, [])
  const only = project && w.projects.get(project), list = (rules ?? []).filter((r) => !only || !r.projects.length || countsIn({ ...r, on: true }, only.id))
  const done = (r: HouseRule | null) => { setAt(null); if (r) void keepThem(at === 'new' ? [...(rules ?? []), r] : rules!.map((x) => (x.id === r.id ? r : x))) }
  const fresh = (): HouseRule => ({ id: crypto.randomUUID(), text: '', on: true, projects: only ? [only.id] : [] })
  return <div className="set-in">
    <div className="rules-t"><p>Every agent hears these with your next message, and follows them next to the CLAUDE.md and AGENTS.md files of your projects.</p>{at !== 'new' && rules && <B icon="plus" onClick={() => setAt('new')}>Add rule</B>}</div>
    {at === 'new' && <Edit r={fresh()} done={done} />}
    {!rules ? (bad ? <p className="nothing-s" role="alert">Your rules can’t be read now. <B k="gho" h={26} onClick={() => void readRules().then(() => setBad(false), () => {})}>Try again</B></p> : <div className="wait-s" aria-label="Reading your rules" />)
      : list.length ? <div className="rules">{list.map((r) => (at === r.id ? <Edit key={r.id} r={r} done={done} /> : <RuleRow key={r.id} r={r} edit={() => setAt(r.id)} />))}</div>
        : at !== 'new' && <div className="none-s"><b>No rules yet</b><p>A rule is something you would otherwise say in every task. Agents can still get one wrong, so it doesn’t replace your review.</p></div>}
    {list.length > 0 && <p className="set-foot"><Icon n="eye" z={15} /><span>A rule is an instruction, not a lock: an agent can miss one. What it may do at all, you choose at each task.</span></p>}
  </div>
}
