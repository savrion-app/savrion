import { useEffect, useId, useRef, useState } from 'react'
import { accountName, accountOf } from './accounts'
import { tell, useOnce } from './ask'
import { type Choice as Model, giveBack, ModelMenu } from './composer'
import { editing } from './editkept'
import { ago, AgentLogo, B, count, cx, Dialog, Icon, Mark, Pick } from './kit/kit'
import { fileIcon } from './kit/more'
import { branch, going, type Going } from './goopen'
import { bringPart, others } from './goopen-chat'
import { Path } from './row-tools'
import { shown } from './shown'
import { agentName, ask, busy, chatOf, modelLabel, useTask } from './store'
import type { BackLook, Problem, Task } from './types'
import { act, say, speak } from './ui'
import './folder.css'
import './goback.css'

export function GoWindow() {
  const it = going.it, t = useTask(it?.task ?? '')
  // The chat of the window is gone, for example because another window deleted it.
  useEffect(() => { if (it && !t) going.set(null) })
  if (!it || !t) return null
  return it.is === 'back' ? <Back task={t} it={it} /> : it.is === 'kept' ? <Kept task={t} /> : <Hand task={t} chosen={it.to} account={it.account} />
}
const close = () => going.set(null)

// ---------- going back

const filesOf = (l: BackLook | null) => (l?.undo ? [...l.undo.back, ...l.undo.part] : [])
function Back({ task, it }: { task: Task; it: Extract<Going, { is: 'back' }> }) {
  const [look, setLook] = useState<BackLook | null>(null), [wrong, setWrong] = useState<Problem | null>(null), [pick, setPick] = useState<'files' | 'chat' | null>(null), [out, setOut] = useState<string[]>([]), [newer, setNewer] = useState(false), [on, once] = useOnce(), name = useId(), who = agentName(look?.agent ?? task.agent)
  // While the agent works the list of files grows, so it's looked at again when that ends.
  const works = busy(task)
  useEffect(() => { let here = true; ask({ cmd: 'task.back.look', args: { task: task.id, message: it.message } }).then((r) => { if (here && r.is === 'back') { setLook(r.look); setWrong(null) } }, (p: Problem) => here && setWrong(p)); return () => { here = false } }, [works, task.lines.files])
  const all = filesOf(look), n = all.length - out.length, can = !!look?.undo, files = can && all.length > 0 && (pick ?? 'files') === 'files', maybe = look?.undo?.maybe ?? [], left = look?.undo?.left ?? []
  const go = () => look && once(async () => {
    // One further on that you were changing leaves the chat too.
    const list = chatOf(task).rows.list, at = (m?: string) => list.findIndex((x) => x.k === 'me' && x.id === m), later = at(editing.open(task.id)?.message) > at(it.message)
    const r = await tell({ cmd: 'task.back', args: { task: task.id, message: it.message, files, seen: all, leave: files ? out : [] } })
    if (r?.is === 'back') { setLook(r.look); setNewer(true); return }
    if (r?.is !== 'task') return
    // What you were changing in this message goes to the box. Until now it stood in its field, so closing this window loses nothing.
    const mine = editing.kept(task.id, it.message) ?? it
    editing.done(task.id, it.message); if (later) editing.away(task.id, true)
    close(); giveBack(task.id, mine.text, mine.files); setTimeout(() => act.focus?.())
    // The line in the chat says it. A note would lie over its button.
    speak('You’re back at this message. Your words are in the box')
  })
  const title = 'Go back to this message'
  const gone = look ? `${look.messages === 1 ? 'This message leaves' : `${count(look.messages, 'message')} leave`} the chat, with the answers.` : ''
  return <Dialog label={title} close={close} className="fold-d goback"><h2>{title}</h2>
    <p className="go-q" dir="auto" title={it.text}>{it.text || count(it.files.length, 'file')}</p>
    {wrong ? <p role="alert">{shown(wrong.text)}</p> : !look ? <div className="go-w" role="status"><Mark s="work" /><span>Looking at what would change</span></div> : <>
      <div className="go-c" role="radiogroup" aria-label="What goes back">
        <Choice name={name} on={files} off={!can || !all.length} set={() => setPick('files')} t="The chat and the files" s={!can ? shown(look.stay ?? '') : all.length ? `${count(n, 'file')} ${n === 1 ? 'goes' : 'go'} back to how ${n === 1 ? 'it was' : 'they were'} then${left.length ? `, ${left.length} can’t` : ''}` : 'No file changed since this message'} />
        <Choice name={name} on={!files} set={() => setPick('chat')} t="Only the chat" s="The files stay as they are now" />
      </div>
      {newer && <p role="alert">More files changed in the meantime. Look again, and then go back.</p>}
      {files && <>
        <details className="go-f"><summary><Icon n="chevron-right" z={14} />{all.length === 1 ? 'Which file' : `Which ${all.length} files`}</summary><ul className="why-l">{look.undo!.back.map((p) => <li key={p}><Icon n={fileIcon(p)} z={14} /><span><Path p={p} /></span></li>)}{look.undo!.part.map((p) => <li key={p}><Icon n={fileIcon(p)} z={14} /><span><Path p={p} /><small>What you or another task changed in it later stays</small></span></li>)}</ul></details>
        {left.length > 0 && <div role="group" aria-labelledby="go-left"><p id="go-left">{left.length === 1 ? 'This file stays as it is:' : 'These files stay as they are:'}</p><ul className="why-l">{left.map((x) => <li key={x.path}><Icon n={fileIcon(x.path)} z={14} /><span><Path p={x.path} /><small>{shown(x.why)}</small></span></li>)}</ul></div>}
        {maybe.length > 0 && <div role="group" aria-labelledby="go-may"><p id="go-may">{maybe.length === 1 ? 'This one changed while a command ran. If you saved it yourself, leave it out.' : 'These changed while a command ran. If you saved one of them yourself, leave it out.'}</p>
          <ul className="com-l">{maybe.map((p) => { const yes = !out.includes(p); return <li key={p}><label><input type="checkbox" checked={yes} onChange={() => setOut(yes ? [...out, p] : out.filter((x) => x !== p))} /><Path p={p} /></label></li> })}</ul></div>}
      </>}
      <ul className="go-n">
        <li>{gone} You can bring all of it back with one click.</li>
        {look.busy && <li>{agentName(task.agent)} works now, so it stops first.</li>}
        {look.forgets === 'told' && <li>{who} can’t forget a part of its own chat. So it begins a new one, and gets what was said until here as text. You can also leave this chat as it is. <B k="gho" h={26} icon="git-branch" onClick={() => { close(); void branch(task, it.message, { k: 'me', key: '', id: it.message, text: it.text, files: it.files, at: '', commit: null }) }}>New chat from here</B></li>}
        {look.notes.map((x) => <li key={x}>{shown(x)}</li>)}
      </ul></>}
    <div className="acts"><B h={32} onClick={close}>{wrong ? 'Close' : 'Cancel'}</B>{!wrong && <B data-first k="pri" h={32} icon="undo-2" off={!look || on} onClick={go}>{look?.busy ? 'Stop and go back' : 'Go back'}</B>}</div></Dialog>
}
const Choice = ({ name, on, off, set, t, s }: { name: string; on: boolean; off?: boolean; set: () => void; t: string; s: string }) => <label className={cx('go-o', on && 'on', off && 'off')}><input type="radio" name={name} checked={on} disabled={off} onChange={set} /><span><b>{t}</b><small>{s}</small></span></label>

// ---------- what you went back from

function Kept({ task }: { task: Task }) {
  const [on, once] = useOnce(), all = (task.kept ?? []).toReversed(), title = 'Earlier versions of this chat'
  useEffect(() => { if (!all.length) close() }, [all.length])
  return <Dialog label={title} close={close} className="fold-d goback"><h2>{title}</h2>
    <p>Each is what came after a message you went back to. When you bring one back, the chat and the files are as they were, and what you said since then is kept here.</p>
    <ul className="go-k">{all.map((k, i) => <li key={k.id}><span><b dir="auto" title={k.text}>{k.text || 'A part without a message'}</b><small>{[count(k.messages, 'message'), k.files ? count(k.files, 'file') : 'without files', ago(k.at) === 'now' ? 'just now' : `${ago(k.at)} ago`].join(', ')}</small></span>
      <B data-first={i ? undefined : ''} h={28} icon="undo-2" off={on || task.state === 'merging'} onClick={() => once(() => bringPart(task, k.id).then((ok) => { if (ok) close() }))}>Bring back</B></li>)}</ul>
    <div className="acts"><B h={32} onClick={close}>Close</B></div></Dialog>
}

// ---------- another agent

function Hand({ task, chosen, account }: { task: Task; chosen?: Extract<Going, { is: 'hand' }>['to']; account?: string }) {
  // Another agent first, and else the same one with another account.
  const all = others(task), mine = task.account ?? '', elsewhere = all.find((a) => a.kind !== task.agent), [acc, setAcc] = useState<Partial<Record<Task['agent'], string>>>(() => { if (chosen) return { [task.agent]: mine, ...(account !== undefined && { [chosen.agent]: account }) }; const own = all.find((a) => a.kind === task.agent); return { [task.agent]: account ?? (elsewhere ? mine : ['', ...(own?.accounts ?? []).map((x) => x.id)].find((x) => x !== mine) ?? mine) } })
  const whose = (k: Task['agent']) => acc[k] ?? accountOf(k, task.project)
  const [to, setTo] = useState<Model>(() => chosen ? { ...chosen, setting: task.setting } : ({ agent: account !== undefined ? task.agent : elsewhere?.kind ?? task.agent, model: null, effort: null, setting: task.setting })), [text, setText] = useState<string | null>(null), [own, setOwn] = useState(''), [menu, setMenu] = useState(false), [on, once] = useOnce(), box = useRef<HTMLTextAreaElement>(null), many = (k: Task['agent']) => !!all.find((a) => a.kind === k)?.accounts?.length, called = (k: Task['agent'], id: string) => (many(k) || id ? `${agentName(k)} (${accountName(k, id)})` : agentName(k)), name = called(to.agent, whose(to.agent)), from = called(task.agent, mine)
  const load = () => ask({ cmd: 'task.handover', args: { task: task.id } }).then((r) => { if (r.is === 'text') { setText(r.text); setOwn((o) => o || r.text) } }, (p: Problem) => { say(p.text, { bad: true }); setText('') })
  useEffect(() => { void load() }, [])
  const same = to.agent === task.agent && whose(to.agent) === mine, moves = to.agent === task.agent, works = busy(task) || task.state === 'question', changed = text !== null && own !== text
  const go = () => once(async () => {
    const r = await tell({ cmd: 'task.move', args: { task: task.id, agent: to.agent, model: to.model, until: null, limit: null, account: whose(to.agent), handover: changed && own.trim() ? own : null } })
    if (r?.is === 'task' && to.effort && r.task.effort !== to.effort) await tell({ cmd: 'task.set', args: { task: task.id, title: null, setting: null, model: null, effort: to.effort } })
    if (r) { close(); say(`${name} has this task now`); setTimeout(() => act.focus?.()) }
  })
  const title = moves && !same ? 'Go on with another account' : 'Hand over to another agent'
  if (!all.length) return <Dialog label={title} close={close} className="fold-d goback"><h2>{title}</h2><p>{agentName(task.agent)} is the only agent that is ready to use. Sign in to another one in Settings, under Agents and models.</p><div className="acts"><B data-first h={32} onClick={close}>Close</B></div></Dialog>
  return <Dialog label={title} close={close} className="fold-d goback hand"><h2>{title}</h2>
    <div className="go-to"><span>From <AgentLogo a={task.agent} z={16} /> <b>{from}</b> to</span><span className="drop down"><Pick data-first lead={<AgentLogo a={to.agent} z={16} />} aria-label={`Who goes on: ${name}`} aria-haspopup="menu" aria-expanded={menu} data-opens={menu ? 'on' : undefined} onClick={() => setMenu(!menu)}>{[modelLabel(to.agent, to.model, null) || agentName(to.agent), many(to.agent) && accountName(to.agent, whose(to.agent))].filter(Boolean).join(', ')}</Pick>
      {menu && <ModelMenu value={to} fixed={false} accounts={{ of: whose, set: (k, id) => { setAcc({ ...acc, [k]: id }); if (k !== to.agent) setTo((v) => ({ ...v, agent: k, model: null, effort: null })) } }} set={(c) => setTo((v) => ({ ...v, ...c }))} close={() => setMenu(false)} />}</span></div>
    <label className="go-h"><span>What {name} is told <small>You can change it</small></span>{text === null ? <div className="go-w" role="status"><Mark s="work" /><span>Writing the summary</span></div> : <textarea ref={box} value={own} spellCheck={false} dir="auto" onChange={(e) => setOwn(e.target.value)} />}</label>
    {same && <p role="alert">This task already works with {name}. Choose another agent{many(task.agent) && ' or account'}.</p>}
    <ul className="go-n">{moves && !same && <li>{agentName(task.agent)} can’t take its own memory of this chat to another account. So it starts a new session there, and gets the text above.</li>}<li>The chat, the files and running programs stay. Notes with more detail go along.</li><li>{works ? `${agentName(task.agent)} stops first, and ${name} goes on right away.` : task.problem?.kind === 'plan_limit' ? `${name} goes on right away.` : `${name} reads this with your next message.`}</li></ul>
    <div className="acts">{changed && <B k="gho" h={32} onClick={() => setOwn(text ?? '')}>Use the first version</B>}<span className="gap" /><B h={32} onClick={close}>Cancel</B><B k="pri" h={32} off={on || text === null || same} onClick={go}>{works ? 'Stop and hand over' : 'Hand over'}</B></div></Dialog>
}
