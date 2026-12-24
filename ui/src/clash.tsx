import './clash.css'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { GUARD, tell, useOnce } from './ask'
import { useChecks } from './checks'
import { GhIcon } from './ghkit'
import { person } from './github'
import { AgentLogo, B, count, cx, Icon, Mark } from './kit/kit'
import { base, Card, dir } from './kit/more'
import { ReadyActs } from './merge'
import { shown, shownName, shownText } from './shown'
import { agentName, busy, sAny, useSignal, useWorld, world } from './store'
import { short } from './tasks'
import { act, DUR, go, move, openTask, speak, useCol } from './ui'
import type { ClashFile, ClashKind, Kept, Solve, Task, TaskClash } from './types'

/// When work doesn't fit on the newest code anymore. The agent puts both together in the copy of the task, after one click. Then you
/// see what became of each file, and merging or pushing is yours to do.

const FEW = 2
/// Two arrows that meet, as round as the other marks of a task.
const Clashes = ({ z = 15 }: { z?: number }) => <svg className="i" role="img" aria-label="Clash" width={z + 'rem'} height={z + 'rem'} viewBox="0 0 14 14" fill="none"><circle cx="7" cy="7" r="6.2" fill="var(--amf)" /><path d="M2.9 7h2.9M4.4 5.2L6.1 7 4.4 8.8M11.1 7H8.2M9.6 5.2L7.9 7l1.7 1.8" stroke="var(--ama)" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" /></svg>
const kinds = (k: ClashKind, into: string): string => ({
  lines: 'both changed the same lines', both_new: 'both made a file with this name', gone_here: `this task deleted it, ${into} changed it`, gone_there: `${into} deleted it, this task changed it`,
  names: 'another name or place on each side', binary: 'not text, so one of both is chosen', lock: 'made again by its package manager', submodule: `the version in ${into} stays`,
})[k]
const keeps = (k: Kept, into: string): string => ({ both: 'Put together', project: `As in ${into}`, task: 'As this task made it', gone: 'Deleted' })[k]

/// The whole path in one piece. On screen it is in two parts, so a screen reader would hear a gap in it.
const whole = (f: ClashFile) => (f.from ? `${shownName(f.from)}, now ${shownName(f.path)}` : shownName(f.path))

function Files({ s, task, done }: { s: Solve; task: Task; done?: boolean }) {
  const [all, setAll] = useState(false), into = shownText(s.into), list = all || s.files.length <= FEW + 2 ? s.files : s.files.slice(0, FEW)
  const line = (f: ClashFile) => <li key={f.path} className={cx(done && 'did')}>
    {done && <Mark s={f.left ? 'warn' : 'ready'} z={14} />}
    <button type="button" title={whole(f)} aria-label={whole(f)} onClick={() => go({ at: 'review', task: task.id, file: f.path })}><code><span>{shownName(dir(f.path))}</span><b>{shownName(base(f.path))}</b></code></button>
    <span>{done ? (f.left ? shown(f.left) : f.kept ? (f.kind === 'lock' && f.kept === 'both' ? 'Made again' : keeps(f.kept, into)) : '') : kinds(f.kind, into)}</span>
    {done && !f.left && f.said && <p dir="auto">{shown(f.said)}</p>}</li>
  return <><ul className="cl-f" aria-label="Files that clash">{list.map(line)}</ul>{list.length < s.files.length && <B k="gho" h={26} className="cl-more" onClick={() => setAll(true)}>{count(s.files.length - list.length, 'other file')}</B>}</>
}

/// Your own words for it, in the card itself: the message box stays for everything else.
function Words({ hint, go: send, close, label }: { hint: string; label: string; go: (t: string) => void; close: () => void }) {
  const el = useRef<HTMLInputElement>(null), done = () => { const t = el.current?.value.trim(); if (t) send(t) }
  return <form className="cl-w" onSubmit={(e) => { e.preventDefault(); done() }}><input ref={el} autoFocus dir="auto" aria-label={hint} placeholder={hint} onKeyDown={(e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close() } }} />
    <B k="pri" h={30} keys="Enter" onClick={done}>{label}</B><B k="gho" h={30} icon="x" lab="Not now, Esc" onClick={close} /></form>
}

/// Where the next step stands otherwise. `beside`: the changes are open next to the chat, with Merge under them.
export function ClashCard({ task, beside }: { task: Task; beside: boolean }) {
  const s = task.solve!, who = agentName(task.agent), into = shownText(s.into), n = s.files.length, number = task.github?.pull, own = useChecks(task.project)?.saved?.checks.length ?? 0
  const [going, once] = useOnce(), [say, setSay] = useState(false), [more, setMore] = useState(false), since = useRef(performance.now()), el = useRef<HTMLDivElement>(null)
  const on = busy(task), halted = task.state === 'stopped' || task.state === 'failed', ask = !on && !halted && (s.stage === 'found' || s.stage === 'left'), solved = !on && !halted && s.stage === 'solved'
  const solve = (text: string | null = null) => { if (performance.now() - since.current > GUARD) once(() => tell({ cmd: 'task.solve', args: { task: task.id, text } }).then((r) => { if (r) setSay(false) })) }
  const back = () => once(() => tell({ cmd: 'task.solve.back', args: { task: task.id } }, 'The copy is as it was before'))
  useEffect(() => { since.current = performance.now(); setMore(false) }, [s.stage])
  useLayoutEffect(() => { if (ask || solved) move(el.current, [{ opacity: 0, transform: 'translateY(10px)' }, {}], DUR.base) }, [s.stage, ask, solved])
  useEffect(() => { if (ask) speak(s.stage === 'left' ? 'Not everything is put together yet' : `This doesn’t fit on ${into} anymore`); else if (solved) speak(`It fits on ${into} again. Look at it`) }, [ask, solved])
  const { on: here } = useCol()
  useLayoutEffect(() => { if (!ask || !here) return; act.answer = (i) => { if (i === 0 && !say) solve() }; return () => { act.answer = undefined } })
  const Back = () => s.back ? <B k="gho" icon="undo-2" off={going} title="The copy is again as it was before both came together" onClick={back}>Put it back</B> : null

  if (on) return s.stage === 'fitting' || s.stage === 'working' ? <div className="strip quiet cl-on"><Clashes /><span>{s.stage === 'fitting' ? `Getting the newest ${into} into this copy` : `Putting ${n === 1 ? shownName(s.files[0].path) : count(n, 'file')} together with ${into}`}</span></div> : null
  if (halted) return s.stage === 'working' || s.stage === 'left' ? <div className="strip"><Clashes /><span>This copy now has the newest {into} too, and they aren’t put together yet.</span><span className="gap" /><Back /></div> : null
  if (solved) return <div ref={el}><Card mark={<Mark s="ready" z={15} />} title={`It fits on ${into} again`}
    acts={<>{s.github && number ? <><B k="pri" icon="eye" onClick={() => go({ at: 'review', task: task.id })}>Read the changes</B><B onClick={() => go({ at: 'send', task: task.id })}><GhIcon n="push" z={14} />Push to #{number}</B></> : !beside && <ReadyActs task={task} />}<span className="gap" /><Back /></>}>
    <p>{who} put both together. {s.github ? 'Nothing is on GitHub yet.' : 'Nothing is merged yet.'}</p><Files s={s} task={task} done /></Card></div>
  if (!ask) return <div className="strip quiet"><Mark s="work" z={14} /><span>Looking at what {who} did</span></div>
  const left = s.stage === 'left', first = s.commits.slice(0, more ? 20 : 2)
  return <div ref={el}><Card mark={<Clashes />} title={left ? 'Not everything is put together yet' : `Let ${who} combine both changes?`}
    acts={say ? <Words hint={`How should ${who} combine them?`} label="Combine" go={solve} close={() => setSay(false)} /> : <><B k="pri" keys="Alt 1" off={going} onClick={() => solve()}>{left ? `Let ${who} finish it` : `Let ${who} combine them`}</B><B onClick={() => setSay(true)}>Say how</B><span className="gap" /><Back />
      {(s.commits.length > 2 || s.commits.some((c) => c.text)) && !left && <B k="gho" aria-expanded={more} onClick={() => setMore(!more)} after={<Icon n={more ? 'chevron-down' : 'chevron-right'} z={14} />}>Details</B>}</>}>
    {left ? <p>Until then nothing can be merged{s.github ? ' or pushed' : ''}.</p> : <>
      <dl className="cl-s">
        {first.map((c) => <div key={c.commit}><dt><Icon n="git-branch" z={14} /><span title={person(c.by)}>{person(c.by)}, on {into}</span></dt><dd dir="auto"><span className={more ? undefined : 'cl-t'} title={shown(c.title)}>{shown(c.title)}</span>{more && c.text && <small>{shown(c.text)}</small>}</dd></div>)}
        {!first.length && <div><dt><Icon n="git-branch" z={14} /><span>{into}</span></dt><dd>Changed since this task began</dd></div>}
        <div><dt><AgentLogo a={task.agent} /><span>This task</span></dt><dd dir="auto"><span className={more ? undefined : 'cl-t'} title={shownText(task.title)}>{shownText(task.title)}</span></dd></div>
      </dl></>}
    <Files s={s} task={task} done={left} />
    {!left && <p>{who} works in the copy of this task{own > 0 && !s.github ? `, and your ${count(own, 'check')} run after it` : ''}. You look at the result before {s.github ? 'it goes to GitHub' : 'anything is merged'}.</p>}
  </Card></div>
}

// ---------- two tasks

const name = (id: string, n = 44) => { const t = world.tasks.get(id); return t ? shownText(short(t.title, n)) : 'A task that is gone' }
/// One question for both, above the list of what needs you.
function Pair({ c }: { c: TaskClash }) {
  const [going, once] = useOnce(), [say, setSay] = useState(false), [a, b] = c.tasks, first = c.first, other = first === a ? b : a
  const answer = (first: string | null, text: string | null) => once(() => tell({ cmd: 'clash.answer', args: { id: c.id, first, text } }).then((r) => { if (r) setSay(false) }))
  const Task = ({ id }: { id: string }) => <button type="button" className="link" title={world.tasks.get(id)?.title} onClick={() => { const t = world.tasks.get(id); if (t) openTask(t) }}>{name(id)}</button>
  if (first) return <div className="ov-strip cl-p" data-row={':clash' + c.id} role="note"><span><Clashes /></span><b title={name(first, 200)}>{name(first)} goes first</b><span title={`${name(other, 200)} goes on top of it by itself, after you merged the first`}>{name(other)} goes on top of it by itself, after you merged the first</span>
    <span className="ov-hold">{world.tasks.get(first)?.state === 'ready' && <B k="gho" h={26} onClick={() => go({ at: 'review', task: first })}>Read the changes</B>}<B k="gho" h={26} off={going} onClick={() => answer(null, null)}>Change</B></span></div>
  const files = c.files.slice(0, 3), working = c.tasks.some((id) => { const t = world.tasks.get(id); return t && busy(t) })
  return <section className="cl-q" data-row={':clash' + c.id} aria-label={`${name(a)} and ${name(b)} clash`}>
    <Card mark={<Clashes />} title="Which of these goes first?" label="Two tasks clash"
      acts={say ? <Words hint="What should both agents do?" label="Tell both" go={(t) => answer(null, t)} close={() => setSay(false)} /> : <>
        <B k="pri" off={going} title={name(a, 200)} onClick={() => answer(a, null)}>{name(a, 26)} first</B><B off={going} title={name(b, 200)} onClick={() => answer(b, null)}>{name(b, 26)} first</B><B k="gho" onClick={() => setSay(true)}>Something else</B></>}>
      <p className="cl-n"><Task id={a} /> and <Task id={b} /> change the same lines in {files.map((f, i) => <span key={f}>{i > 0 && (i === files.length - 1 && c.files.length <= 3 ? ' and ' : ', ')}<code>{shownName(f)}</code></span>)}{c.files.length > 3 && ` and ${c.files.length - 3} more`}.</p>
      <p>{c.words ? 'You told both agents what to do. ' : ''}You merge the first one. Then the agent of the other puts its work on top of that, in its own copy.{working ? ' Both go on until then.' : ''}</p></Card></section>
}
export function Pairs({ only }: { only: string | null }) {
  useWorld(); useSignal(sAny)
  return <>{world.clashes.filter((c) => !only || c.project === only).map((c) => <Pair key={c.id} c={c} />)}</>
}
/// In the sidebar: both tasks in one line, until you answered. `skip`: the ones that stand in the list itself, above their two tasks.
export function PairNav({ skip }: { skip?: (c: TaskClash) => boolean }) {
  useWorld(); useSignal(sAny)
  return <>{world.clashes.filter((c) => !c.first && !skip?.(c)).map((c) => <ClashLine key={c.id} c={c} />)}</>
}
/// The line of one clash. In the list its two tasks stand under it.
export function ClashLine({ c, tab, sub }: { c: TaskClash; tab?: boolean; sub?: boolean }) {
  return <button type="button" className={cx('nav cl-nav', sub && 'cl-head')} data-key={sub ? 'clash:' + c.id : undefined} tabIndex={tab === undefined ? undefined : tab ? 0 : -1} title={`${c.tasks.map((x) => name(x, 200)).join('\n')}\nchange the same lines. Choose which goes first`} onClick={() => go({ at: 'overview' })}><Clashes />{sub ? <span>Both change the same lines</span> : <span><i dir="auto">{name(c.tasks[0], 200)}</i> and <i dir="auto">{name(c.tasks[1], 200)}</i> clash</span>}</button>
}
