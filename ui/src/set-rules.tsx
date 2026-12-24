import { useEffect, useRef, useState } from 'react'
import { B, count, cx, Icon, Menu } from './kit/kit'
import { countsIn, house, readBy, readRules, setRules, useRuleFiles, useRules } from './setdata'
import { Found, More, Switch } from './setkit'
import { shownName } from './shown'
import { shell, useWorld } from './store'
import type { HouseRule, Id, Problem, Project } from './types'
import { say, useLayer, withUndo } from './ui'
import './set-rules.css'

/// Settings, Rules: what agents follow, and where each rule comes from. Yours: Savrion gives them along with your next message.
/// The project's: CLAUDE.md and AGENTS.md in its folder, which the agents read by themselves.

const keepThem = (rules: HouseRule[]) => setRules(rules).catch((p: Problem) => say(p.text, { bad: true }))
const where = (r: HouseRule, name: (id: Id) => string | undefined) => (!r.projects.length ? 'All projects' : r.projects.map((id) => name(id) ?? 'a project that isn’t in the list').join(', '))
/// Things people often say in every task. Only a start: a click puts it in the box, and you still choose to keep it.
const IDEAS = ['Write commit messages in English', 'Ask me before you add a new library', 'Keep answers short, and say what you changed']

/// Where a rule counts. Nothing chosen: everywhere.
function Where({ of, set, label }: { of: Id[]; set: (p: Id[]) => void; label: string }) {
  const w = useWorld(), [on, setOn] = useState(false), names = of.map((id) => w.projects.get(id)?.name).filter(Boolean)
  return <span className="drop down"><B k="gho" aria-label={label} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setOn(!on)}><span className="cut" title={names.join(', ')}>{!names.length ? 'All projects' : names.length > 2 ? count(names.length, 'project') : names.join(', ')}</span></B>
    {on && <Menu className="end" label="Where it counts" close={() => setOn(false)} items={[{ t: 'All projects', radio: true, on: !of.length, do: () => set([]) }, null, ...[...w.projects.values()].sort((a, b) => a.name.localeCompare(b.name)).map((p) => ({ t: p.name, sub: p.folder, radio: true, on: of.includes(p.id), do: () => set(of.includes(p.id) ? of.filter((x) => x !== p.id) : [...of, p.id]) }))]} />}</span>
}
/// New, or one that you change. Enter keeps it, Shift Enter makes a new line, Esc leaves it as it was.
function Edit({ r, done }: { r: HouseRule; done: (r: HouseRule | null) => void }) {
  const [text, setText] = useState(r.text), [projects, setProjects] = useState(r.projects), el = useRef<HTMLTextAreaElement>(null), ok = text.trim() !== ''
  useLayer(() => done(null)); useEffect(() => { const t = el.current!; t.focus(); t.setSelectionRange(t.value.length, t.value.length) }, [])
  useEffect(() => { const t = el.current!; t.style.height = 'auto'; t.style.height = t.scrollHeight + 'px' }, [text])
  const fresh = !r.text || !house.rules?.some((x) => x.id === r.id)
  return <div className="rule-e" role="group" aria-label={fresh ? 'New rule' : 'Change this rule'}>
    <textarea ref={el} rows={1} aria-label="The rule, in your own words" placeholder="Such as: answer in English, or never change files in the refunds folder" value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); if (ok) done({ ...r, text, projects }) } }} />
    <div><span className="rule-e-k">Counts in</span><Where of={projects} set={setProjects} label="Where it counts" /><span className="gap" /><small className="rule-e-h">Enter keeps it, Esc cancels</small><B k="gho" onClick={() => done(null)}>Cancel</B><B k="pri" off={!ok} onClick={() => done({ ...r, text, projects })}>{fresh ? 'Add rule' : 'Save'}</B></div></div>
}
/// One of your rules. A click on the words changes it in place.
export function RuleRow({ r, q, edit }: { r: HouseRule; q?: string; edit?: () => void }) {
  const w = useWorld(), [menu, setMenu] = useState(false), all = house.rules ?? []
  const put = (c: Partial<HouseRule>) => void keepThem(all.map((x) => (x.id === r.id ? { ...x, ...c } : x)))
  const remove = () => { const all = house.rules ?? [], i = all.findIndex((x) => x.id === r.id); void keepThem(all.filter((x) => x.id !== r.id)); say('Rule deleted', { undo: () => { const now = house.rules ?? []; void keepThem([...now.slice(0, i), r, ...now.slice(i)]) } }) }
  return <div className={cx('rule', !r.on && 'off')}>
    {edit ? <button type="button" className="rule-t" title="Change this rule" onClick={edit}><b><Found t={r.text} q={q} /></b><Icon n="pencil" z={13} className="rule-pen" /></button> : <b><Found t={r.text} q={q} /></b>}
    {edit ? <Where of={r.projects} set={(projects) => put({ projects })} label={`Where it counts: ${where(r, (id) => w.projects.get(id)?.name)}`} /> : <small>{where(r, (id) => w.projects.get(id)?.name)}</small>}
    {edit && <span className="drop down"><B k="gho" icon="ellipsis" lab={`More for “${r.text.slice(0, 40)}”`} aria-haspopup="menu" aria-expanded={menu} onClick={() => setMenu(!menu)} />{menu && <Menu className="end" label="More" close={() => setMenu(false)} items={[{ t: 'Change', icon: 'pencil', do: edit }, { t: 'Delete', icon: 'trash', do: () => withUndo(remove) }]} />}</span>}
    <Switch label={`Use this rule: ${r.text.slice(0, 60)}`} on={r.on} set={(on) => put({ on })} /></div>
}

export function Rules({ project }: { project?: Id }) {
  const w = useWorld(), rules = useRules(), [at, setAt] = useState<Id | 'new' | null>(null), [idea, setIdea] = useState(''), [bad, setBad] = useState<Problem | null>(null), [trying, setTrying] = useState(false), [every, setEvery] = useState(false)
  useEffect(() => { void readRules().then(() => setBad(null), (p: Problem) => setBad(p)) }, [])
  const only = project ? w.projects.get(project) : undefined, list = (rules ?? []).filter((r) => !only || !r.projects.length || countsIn({ ...r, on: true }, only.id))
  const done = (r: HouseRule | null) => { setAt(null); setIdea(''); if (r) void keepThem(at === 'new' ? [...(rules ?? []), r] : rules!.map((x) => (x.id === r.id ? r : x))) }
  const fresh = (): HouseRule => ({ id: crypto.randomUUID(), text: idea, on: true, projects: only ? [only.id] : [] })
  const again = () => { setTrying(true); void readRules().then(() => setBad(null), (p: Problem) => setBad(p)).finally(() => setTrying(false)) }
  const add = (text = '') => { setIdea(text); setAt('new') }
  const on = list.filter((r) => r.on).length, projects = only ? [only] : [...w.projects.values()].sort((a, b) => b.used.localeCompare(a.used)), few = every ? projects : projects.slice(0, 5)
  return <div className="set-in rules-page">
    <section className="rul-sec" aria-label="Your rules">
      <div className="rul-h block-h"><h2>Yours</h2>{rules && at !== 'new' && <B k="gho" icon="plus" onClick={() => add()}>Add rule</B>}</div>
      <p className="block-n" title={list.length ? 'Click a rule to change its words' : undefined}>{only ? `The ones that count in ${shownName(only.name)}. ` : ''}Every agent gets these with your next message.{list.length > 0 && ` ${on === list.length ? `${count(on, 'rule')} on` : `${on} of ${count(list.length, 'rule')} on`}.`}</p>
      {at === 'new' && <Edit r={fresh()} done={done} />}
      {!rules ? (bad ? <div className="rul-bad" role="alert"><Icon n="triangle-alert" z={16} /><div><b>Your rules can’t be read now</b><p>{bad.text.replace(/\.$/, '')}. Nothing was changed; try again in a moment.</p></div><B k="gho" off={trying} icon="refresh-cw" onClick={again}>{trying ? 'Trying' : 'Try again'}</B></div> : <div className="wait-s" aria-label="Reading your rules" />)
        : list.length ? <div className="rules">{list.map((r) => (at === r.id ? <Edit key={r.id} r={r} done={done} /> : <RuleRow key={r.id} r={r} edit={() => setAt(r.id)} />))}</div>
          : at !== 'new' && <div className="rul-empty"><b>No rules of your own yet</b><p>A rule is something you would otherwise say in every task. Start with one of these, or write your own.</p>
            <div className="rul-ideas">{IDEAS.map((t) => <button key={t} type="button" onClick={() => add(t)}><Icon n="plus" z={14} />{t}</button>)}</div></div>}
    </section>
    <section className="rul-sec" aria-label="In the project">
      <div className="rul-h block-h"><h2>{only ? `In ${shownName(only.name)}` : 'In your projects'}</h2></div>
      {projects.length > 0 && <p className="block-n" title="Agents read them by themselves when they start, and anyone can change them like any other file">CLAUDE.md and AGENTS.md in each folder.</p>}
      {projects.length ? <div className="rul-pros">{few.map((p, i) => <Files key={p.id} p={p} i={i} alone={!!only} />)}
        {projects.length > few.length || every ? <B k="gho" className="rul-all" icon={every ? 'chevron-down' : 'chevron-right'} aria-expanded={every} onClick={() => setEvery(!every)}>{every ? 'Fewer projects' : `All ${count(projects.length, 'project')}`}</B> : null}</div>
        : <p className="nothing-s">No projects yet. Their CLAUDE.md and AGENTS.md show here once you add one.</p>}
    </section>
    <More t="Rules are not locks"><p>A rule is an instruction: an agent can miss one. What it may do at all, you choose at each task, and in Permissions.</p></More>
  </div>
}

/// The rules files of one project, with who reads them.
function Files({ p, i, alone }: { p: Project; i: number; alone: boolean }) {
  const { files, problem } = useRuleFiles(p.id)
  const show = (path?: string) => void shell()?.showFolder({ project: p.id, path }).catch((e: Problem) => say(e?.text ?? 'Couldn’t open the folder', { bad: true }))
  return <div className="rul-pro" style={{ '--i': i } as object}>
    {!alone && <div className="rul-pro-h"><b title={p.folder}>{shownName(p.name)}</b><small title={p.folder}>{shownName(p.folder)}</small></div>}
    {problem ? <p className="rul-none"><Icon n="triangle-alert" z={14} />The file names of {shownName(p.name)} can’t be read now. {problem.text}</p>
      : !files ? <div className="wait-s rul-wait" aria-label={`Looking for rules files in ${p.name}`} />
        : files.length ? files.map((f) => <div key={f} className="rul-file"><span><code title={f}>{shownName(f)}</code><small>{readBy(f)}</small></span><B k="gho" h={26} onClick={() => show(f)}>Show in folder</B></div>)
          : <p className="rul-none">No CLAUDE.md or AGENTS.md here. Agents then follow only yours, and what they find in the code.</p>}
  </div>
}
