import { useEffect, useState } from 'react'
import './accounts.css'
import './folder.css'
import { AgentLogo, B, count, Dialog, Mark } from './kit/kit'
import { shown, shownName } from './shown'
import { ask, sTask, useSignal, world } from './store'
import type { Brought, BroughtItem, Id, Problem } from './types'
import { act, say } from './ui'

/// The skills and tool servers that a project brings along. Nothing of them runs until you say yes, and one that changes asks again.

const open = (b: Brought) => b.items.filter((i) => i.state === 'asks' || i.state === 'changed')
const kinds = (l: BroughtItem[]) => { const v = l.filter((i) => i.kind === 'server').length, s = l.length - v; return [s && count(s, 'skill'), v && count(v, 'tool server')].filter(Boolean).join(' and ') }
const read = (project: Id) => ask({ cmd: 'brought.read', args: { project } }).then((r) => (r.is === 'brings' ? r.brought : null))

/// `all`: also what was answered before, for the page of the plugins.
export function BroughtWindow({ project, all, close }: { project: Id; all?: boolean; close: (answered: boolean) => void }) {
  const [b, setB] = useState<Brought | null>(null), [out, setOut] = useState<ReadonlySet<string>>(new Set()), [bad, setBad] = useState(''), [wait, setWait] = useState(false), name = shownName(world.projects.get(project)?.name ?? 'This project')
  const load = (keep = false) => read(project).then((x) => { setB(x); if (x && !keep) setOut(new Set(x.items.filter((i) => i.state === 'no').map((i) => i.id))) }, (p: Problem) => setBad(p.text))
  useEffect(() => { void load() }, [project])
  const list = b ? (all ? b.items : open(b)) : [], yes = list.filter((i) => !i.no && !out.has(i.id))
  const give = async (take: BroughtItem[]) => {
    if (!b) return
    setWait(true); setBad('')
    try {
      await ask({ cmd: 'brought.answer', args: { project, stamp: b.stamp, yes: take.map((i) => i.id), no: list.filter((i) => !take.includes(i)).map((i) => i.id) } })
      say(take.length ? `${kinds(take)} of ${name} ${take.length === 1 ? 'counts' : 'count'} from the next message` : `Nothing that ${name} brings is used`); close(true)
    } catch (p) { setBad((p as Problem).text); setWait(false); void load(true) }
  }
  const title = `What ${name} brings along`, turn = (id: string) => setOut((s) => { const n = new Set(s); if (!n.delete(id)) n.add(id); return n })
  return <Dialog label={title} close={() => close(false)} className="fold-d bro"><h2>{title}</h2>
    <p>Whoever made this project made these too. A skill tells an agent what to do, and a tool server is a program that runs on this computer with your rights. Nothing of them is used until you say yes. When one changes, you’re asked about that one again.{list.some((i) => i.kind === 'server' && !/^https?:/.test(i.runs[0] ?? '')) && ' Of a tool server that covers how it starts and the files named there, not other files that those load.'}</p>
    {b && !list.length && <p>There is nothing to answer now.</p>}
    <ul className="bro-l">{list.map((i) => <li key={i.id}><label><input type="checkbox" checked={!i.no && !out.has(i.id)} disabled={!!i.no} onChange={() => turn(i.id)} />
      <span><b dir="auto">{shownName(i.name)}</b><em>{i.kind === 'server' ? 'Tool server' : 'Skill'}{i.state === 'changed' && ', changed since your yes'}</em>{i.about && <small dir="auto">{shownName(i.about)}</small>}</span>{i.agents.map((a) => <AgentLogo key={a} a={a} z={16} />)}</label>
      {i.runs.length > 0 && <><p>{i.kind === 'server' ? 'Starts with the agent:' : 'Runs this by itself when it’s used:'}</p><pre tabIndex={0} dir="ltr">{i.runs.map((r) => shown(r)).join('\n')}</pre></>}
      {i.files.length > 0 && <p>Comes with {i.files.slice(0, 12).map(shownName).join(', ')}{i.files.length > 12 && ` and ${i.files.length - 12} more`}</p>}
      {i.no && <p>{i.no}</p>}</li>)}</ul>
    {bad && <p role="alert">{bad}</p>}
    <div className="acts"><B h={32} off={wait || !list.length} onClick={() => void give([])}>Use none</B><span className="gap" /><B k="gho" h={32} onClick={() => close(false)}>Later</B>
      <B data-first k="pri" h={32} off={wait || !yes.length} onClick={() => void give(yes)}>{list.length === 1 || !yes.length ? 'Use it' : yes.length === list.length ? `Use all ${yes.length}` : `Use ${yes.length === 1 ? 'this one' : `these ${yes.length}`}`}</B></div></Dialog>
}

/// Above the message box, once per project. It never holds anything up: until you answer, agents work without it.
export function BroughtLine({ project, task }: { project: Id; task?: Id }) {
  const [b, setB] = useState<Brought | null>(null), [on, setOn] = useState(false); useSignal(sTask(task ?? ''))
  const state = task ? world.tasks.get(task)?.state : ''
  useEffect(() => {
    let here = true
    const f = () => void read(project).then((x) => here && setB(x), () => {}); f()
    addEventListener('focus', f); return () => { here = false; removeEventListener('focus', f) }
  }, [project, state])
  const l = b && b.project === project ? open(b) : []
  if (!l.length) return null
  const them = l.length === 1 ? 'it' : 'them'
  return <><div className="mode-l bro-a" role="note"><Mark s="ask" z={14} /><span>{l.every((i) => i.state === 'changed') ? `${kinds(l)} of this project changed since your yes. Use ${them} like this?` : `This project brings ${kinds(l)}. Use ${them}?`}</span><B h={26} aria-haspopup="dialog" onClick={() => setOn(true)}>Look at {them}</B></div>
    {on && <BroughtWindow project={project} close={(done) => { setOn(false); if (done) void read(project).then(setB, () => {}); setTimeout(() => act.focus?.()) }} />}</>
}
