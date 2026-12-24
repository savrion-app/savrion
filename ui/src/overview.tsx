import './overview.css'
import { canUpdate, UpdateIt } from './agent-update'
import { type CSSProperties, Fragment, type KeyboardEvent as Key, memo, type ReactNode, type RefObject, Suspense, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { alone, partOf, tell, undoMerge, useLeft, useOnce } from './ask'
import { AskedBy } from './ask-more'
import { broken, state } from './autowords'
import { type Choice, Composer, draftDestination, followStart, notThere } from './composer'
import { afterPlan, choseMode, lastChoice } from './first'
import { TitleBar } from './frame'
import { Planet } from './kit/planet'
import { AgentLogo, ago, B, clock, count, cx, Icon, Mark, Menu, type MenuItem, Meter, signOf } from './kit/kit'
import { base, fileIcon, Pm, Ring } from './kit/more'
import type { IconName } from './kit/icons'
import { Views } from './ghkit'
import { part, piece } from './part'
import { asked, openSearch, ovOnly, OwnIcon, useAnswers } from './nav'
import { hold, when } from './nav-more'
import { OfflineRow } from './offline'
import { useFiles } from './panel'
import { askedFor, brief, plainly, stepsOf, wished } from './plain'
import { shown, shownName } from './shown'
import { usePassed } from './schedule-time'
import { scheduledVersion, useSchedule } from './schedule-loader'
import { firstSchedule, firstTime, localTime, scheduleLabel, unanswered } from './schedule'
import { addProject, startMessage } from './start'
import { GetClaude, GetCodex, SignB, SignMore } from './signs'
import { LaterFold } from './later'
import { agentName, agentPrefs, ask, autos, busy, keep, modelOf, needsYou, sAny, sAutos, shelved, Signal, useSignal, useWorld, world, startEffort } from './store'
import { clashing, markOf } from './tasks'
import { intoOf, mergeNow } from './tasks-more'
import { taskItems } from './task-menu'
import { keyOf, listTime, useSettings } from './theme'
import { TimeInput } from './timeinput'
import { longestClock } from './times'
import { FromNowOn, MoreLines, useSeen, Wants } from './wants'
import type { AgentKind, Id, Limit, Problem, Project, Question, Task, WorksIn } from './types'
import { FolderPick, WorksPick } from './where'
import { away, CHATS, direct, groupOf, placeName } from './works'
import { accountName, accountOf, eachAccount, rateKey } from './accounts'
import { fullest, limitNow, limitWord, pace, useUsageNow, validHoldTime } from './usage'
import { act, calm, go, isLight, layerOpen, looked, move, narrow, navigationRequest, openTask, say, useUi, view, waitingTasks } from './ui'
import { RecoveredStarts } from './start-recovery'


/// What stays the same when you come back here: the open row, the project, and how much of each list shows.
const mem = { open: null as Id | null, only: ovOnly.id, merged: false, more: { needs: 0, prog: 0, scheduled: 0, done: 0, merged: 0 }, top: 0, stopped: new Set<Id>() }
const sMem = new Signal()
const Pairs = part(() => import('./clash').then((m) => m.Pairs))
const put = (m: Partial<typeof mem>) => { Object.assign(mem, m); if ('only' in m) ovOnly.set(mem.only); sMem.fire() }
// The sidebar picks a project here too.
ovOnly.s.sub(() => { if (mem.only !== ovOnly.id) { mem.only = ovOnly.id; sMem.fire() } })



function headline(t: Task): string {
  if (t.question) return asked(t.question)
  if (t.state === 'failed') return t.problem?.text ?? `${agentName(t.agent)} couldn’t go on`
  if (t.state === 'ready' && t.solve) return clashing(t) ? `Clashes with ${shownName(t.solve.into)}` : `Fits on ${shownName(t.solve.into)} again`
  return t.state === 'ready' ? `${count(t.lines.files, 'file')} ready to merge` : `${agentName(t.agent)} answered you`
}

/// The closed row of a permission says what it is about: the command itself, or the agent's reason, not only “Run this command?”.
function lineOf(t: Task): [string, ReactNode] {
  const s = t.question?.kind === 'permission' ? t.question.step : null, h = headline(t)
  if (!s) return [h, h]
  if (stepsOf(t.question!).length > 1) { const w = `Change ${shownName(askedFor(t.question!))}`; return [w, w] }
  if (s.kind === 'command') { const said = plainly(s.title), c = shownName(s.title); if (said) return [shownName(said), shownName(said)]; return [c, <code key="c" className="ov-cmdl">{c}</code>] }
  const w = s.kind === 'page' ? shownName(wished(s)) : s.why ? shownName(s.why) : s.file ? `${{ edit: 'Change', read: 'Read', web: 'Open', tool: 'Use', plan: 'Do', picture: 'Look at', command: 'Run', page: 'Use', make: 'Make' }[s.kind]} ${shownName(base(s.file))}` : h
  return [w, w]
}

// ---------- the open row: the question, what helps you decide, the answers

/// What the number keys do, in the same order as the buttons.
type Keys = { current: (() => void)[] }
type Inside = { t: Task; keys: Keys; dots: ReactNode }
const Body = ({ title, more, det, children }: { title: string; more?: string; det: ReactNode; children: ReactNode }) => (
  <div className="ov-b"><h3 data-q>{title}{more && <small>{more}</small>}</h3><div data-d><div className="ov-det">{det}</div><div className="ov-acts">{children}</div></div></div>
)

function Ask({ t, q, keys, dots }: Inside & { q: Question }) {
  const { p, part, sent, give, back } = useAnswers(t, q), [many, setMany] = useState<Id[]>([]), [write, setWrite] = useState(false), text = useRef<HTMLInputElement>(null)
  useEffect(() => { setMany([]); setWrite(false) }, [part])
  const perm = q.kind === 'permission', plan = q.kind === 'plan', mid = perm ? p.answers.slice(1, -1) : [], steps = useMemo(() => stepsOf(q), [q]), who = agentName(t.agent)
  // Until all of what it wants to do was in view, nothing can be allowed.
  const seen = useSeen(perm, hold), { blind, showAll } = seen
  // Two short answers are buttons. More of them, or answers that need a line of their own, are rows.
  const list = !perm && !plan && (p.many || p.answers.length > 2 || p.answers.some((a) => a.label.length > 40 || (a.line?.length ?? 0) > 40))
  const take = p.answers.map((a, i) => when(() => { if (blind && i < p.answers.length - 1) showAll(); else if (p.many && !alone(a.id)) setMany((m) => (m.includes(a.id) ? m.filter((x) => x !== a.id) : [...m, a.id])); else void give({ answers: [a.id], text: null }) }))
  const read = when(() => go({ at: 'chat', task: t.id }))
  useLayoutEffect(() => { keys.current = write || sent ? [] : plan ? [read, ...take] : mid.length ? [take[0], take.at(-1)!] : take })
  const send = () => { const v = text.current?.value.trim(); if (v) void give({ answers: [], text: v }) }
  const det = <>
    <AskedBy t={t} />
    {steps.length > 0 && <Wants steps={steps} who={who} seen={seen} />}
    <MoreLines seen={seen} />
    {plan ? <p>{/[.?!]$/.test(p.title) ? '' : `${p.title}. `}Nothing has changed yet.</p> : p.line ? <p className="ask-p">{p.line}</p> : !q.step && !list && <p>{who} waits for your answer.</p>}
    {list && !write && <div className="answers" role="group" aria-label={p.title}>{p.answers.map((a, i) => {
      const on = many.includes(a.id)
      return <button key={a.id} type="button" className="answer" role={p.many && !alone(a.id) ? 'checkbox' : undefined} aria-checked={p.many && !alone(a.id) ? on : undefined} onClick={take[i]}>
        {p.many && !alone(a.id) && <i className={cx('tick', on && 'in')}>{on && <Icon n="check" z={12} />}</i>}<span><b>{a.label}{a.main && <em>{who} suggests this</em>}</b>{a.line && <small>{a.line}</small>}</span><kbd>{i < 9 ? i + 1 : ''}</kbd></button>
    })}</div>}
  </>
  return (
    <div className={sent ? 'sent' : undefined}>
      <Body title={plan ? asked(q) : p.title} more={q.parts.length > 1 ? `${part + 1} of ${q.parts.length}` : undefined} det={det}>
        {write ? <form className="ov-write" onSubmit={(e) => { e.preventDefault(); send() }}>
          <input ref={text} autoFocus aria-label="Your own answer" placeholder="Answer in your own words" onKeyDown={(e: Key) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); setWrite(false) } }} />
          <B k="pri" h={30} keys="Enter" onClick={send}>Send</B><B k="gho" h={30} icon="x" lab="Back to the answers, Esc" onClick={() => setWrite(false)} /></form>
          : <>
            {plan && <B k="pri" h={30} icon="eye" keys="1" onClick={read}>Read the plan</B>}
            {!list && p.answers.map((a, i) => mid.includes(a) ? null : <span key={a.id} className={cx('pick2', mid.length > 0 && !i && 'split')}><B h={30} k={a.main && !perm && !plan ? 'pri' : 'def'} keys={String(plan ? i + 2 : mid.length && i ? 2 : i + 1)} icon={blind && i < p.answers.length - 1 ? 'chevron-down' : undefined} onClick={take[i]}>{blind && i < p.answers.length - 1 ? 'Read the rest first' : a.label}</B>{!i && <FromNowOn h={30} mid={mid} off={blind} take={(m) => take[m + 1]()} />}
              {!perm && !plan && (a.main || a.line) && <small>{a.main ? `${who} suggests this` : a.line}</small>}</span>)}
            {p.many && <B k="pri" h={30} off={!many.length} onClick={when(() => void give({ answers: many, text: null }))}>{many.length ? `Choose ${many.length === 1 ? 'this one' : `these ${many.length}`}` : 'Choose at least one'}</B>}
            {p.free && !perm && <B k="gho" h={30} icon="message-square" onClick={() => setWrite(true)}>Something else</B>}
            {back && <B k="gho" h={30} icon="arrow-left" onClick={back}>Back to part {part}</B>}{dots}</>}
      </Body>
    </div>
  )
}
function Failed({ t, keys, dots }: Inside) {
  const n = t.lines.files, w = t.queue.length, old = t.problem?.kind === 'agent_old' ? world.agents.find((a) => a.kind === t.agent && canUpdate(a)) : undefined
  const again = when(() => void tell({ cmd: 'task.continue', args: { task: t.id } })), see = when(() => go({ at: 'chat', task: t.id }))
  useLayoutEffect(() => { keys.current = [again, see] })
  return <Body title={headline(t)} det={<p>{n ? `${count(n, 'changed file')} ${n === 1 ? 'is' : 'are'} kept.` : 'No files were changed.'}{w > 0 && ` ${agentName(t.agent)} then first reads your ${w === 1 ? 'message' : `${w} messages`}.`}</p>}>
    {old && <UpdateIt a={old} h={30} k="pri" words={`Update ${agentName(t.agent)}`} then={() => void tell({ cmd: 'task.continue', args: { task: t.id } })} />}<B k={old ? 'def' : 'pri'} h={30} keys="1" onClick={again}>Try again</B><B h={30} keys="2" onClick={see}>See what happened</B>{dots}</Body>
}
function Ready({ t, keys, dots }: Inside) {
  const { files } = useFiles(t), s = t.solve, see = when(() => { looked(t); go({ at: s ? 'chat' : 'review', task: t.id }) })
  useLayoutEffect(() => { keys.current = [see] })
  return <Body title={headline(t)} det={<div className="ov-files">
    {files?.slice(0, 2).map((f) => <button key={f.path} type="button" title={shownName(f.path)} onClick={() => { looked(t); go({ at: 'review', task: t.id, file: f.path }) }}><Icon n={fileIcon(f.path)} z={14} /><code>{shownName(base(f.path))}</code><Pm a={f.added} d={f.removed} /></button>)}
    {files && files.length > 2 && <small>and {files.length - 2} more</small>}</div>}><B k="pri" h={30} icon={s ? undefined : 'eye'} keys="1" onClick={see}>{!s ? 'Read the changes' : clashing(t) ? 'Look at the clash' : 'See what it kept'}</B>{dots}</Body>
}
/// What it runs, its files and a script that changed have to be seen before a yes, and that doesn't fit here.
function AskReady({ t, keys, dots }: Inside) {
  const read = when(() => go({ at: 'chat', task: t.id }))
  useLayoutEffect(() => { keys.current = [read] })
  return <Body title={headline(t)} det={<p>{t.question!.parts[0].line}</p>}><B k="pri" h={30} keys="1" onClick={read}>Read and answer</B>{dots}</Body>
}
function Answered({ t, keys, dots }: Inside) {
  const read = when(() => go({ at: 'chat', task: t.id }))
  useLayoutEffect(() => { keys.current = [read] })
  return <Body title={headline(t)} det={<p>No files were changed.</p>}><B k="pri" h={30} keys="1" onClick={read}>Read the answer</B>{dots}</Body>
}

type Open = (t: Task, x: number, y: number) => void
const Name = ({ t, p }: { t: Task; p?: string }) => <><span className="ov-t" dir="auto" title={t.title}>{t.title}</span>{p && <small className="ov-p" title={p}>{p}</small>}</>
/// See .ov-time::after: the column of times fits how this computer writes them.
const clockWidth = () => { const [a, b] = longestClock().map((x) => JSON.stringify(x)); return { '--tm-a': a, '--tm-b': b } as CSSProperties }
const Time = ({ at }: { at: string }) => useSettings() && <span className="ov-time" title={clock(at)}>{listTime(at)}</span>
const right = (t: Task, menu: Open) => (e: React.MouseEvent) => { e.preventDefault(); const r = e.currentTarget.getBoundingClientRect(); menu(t, e.clientX || r.left + 40, e.clientY || r.bottom) }
/// Whose work it is and how much it changed, at the same place in every row, so that the eye can run down the list.
const Meta = ({ t }: { t: Task }) => <span className="ov-meta"><AgentLogo a={t.agent} /><Pm a={t.lines.added} d={t.lines.removed} /></span>
/// Checks that failed on the newest changes. An older result isn't about what you would merge now.
const failedChecks = (t: Task) => (t.checks ?? []).filter((c) => !c.edited_after && !c.ok).length
/// Merges what the task changed, as the engine lists it now, with the usual 10 seconds to undo. A clash, running checks or a
/// missing Git name go to the place where they are solved.
async function mergeFrom(t: Task) {
  if (clashing(t)) return go({ at: 'chat', task: t.id })
  if (t.running_checks) return say('Merge waits until your checks are done')
  // Something to look at first, as in the chat: files that changed after the agent was done, or a missing Git name. Review shows it.
  if (t.problem) return go({ at: 'review', task: t.id })
  const a = await ask({ cmd: 'task.files', args: { task: t.id, from: null } }).catch((p: Problem) => { say(p.text, { bad: true }); return null })
  if (a?.is !== 'files' || !a.state) return
  looked(t)
  await ask({ cmd: 'task.merge', args: { task: t.id, seen: a.state, message: null } }).catch((p: Problem) => (p.kind === 'git_name' || p.detail ? go({ at: 'review', task: t.id }) : say(p.text, { bad: true })))
}
/// A button of a row. With less room only its icon shows. The name stays, for the pointer and for a screen reader.
const A = ({ icon, text, ...b }: { icon: IconName; text: string } & Omit<Parameters<typeof B>[0], 'icon' | 'lab' | 'children'>) => <B h={26} k="gho" icon={icon} lab={text} {...b}><span className="ov-al">{text}</span></B>
/// What you can do with a row, when you point at it or it has the keyboard. The place is kept while hidden, so nothing moves.
function Acts({ t, menu, answer }: { t: Task; menu: Open; answer?: () => void }) {
  const [going, once] = useOnce(), files = t.lines.files > 0, on = busy(t)
  // Merge without reading only stands on a row when nothing changed since the agent was done. Otherwise reading comes first.
  const ready = t.state === 'ready' && files && !direct(t) && !clashing(t), quick = ready && !t.problem
  return <span className="ov-more">
    {answer && t.question && <A k="def" icon="message-square" text="Answer" onClick={answer} />}
    {t.state === 'failed' && <A k="def" icon="retry" text="Try again" onClick={() => void tell({ cmd: 'task.continue', args: { task: t.id } })} />}
    {files && t.state !== 'merging' && t.state !== 'merged' && <A k={ready ? 'def' : 'gho'} icon="eye" text="Read the changes" onClick={() => { looked(t); go({ at: 'review', task: t.id }) }} />}
    {quick && <A icon="git-merge" text="Merge" off={going || !!t.running_checks} title={t.running_checks ? 'Waits until your checks are done' : `Merge into ${intoOf(t)} without reading the changes first. You have 10 seconds to undo it`} onClick={() => once(() => mergeFrom(t))} />}
    {(on || t.state === 'stopped') && <A icon={on ? 'pause' : 'play'} text={on ? 'Stop' : 'Continue'} onClick={() => void tell({ cmd: on ? 'task.stop' : 'task.continue', args: { task: t.id } })} />}
    <A icon="arrow-right" text="Open" onClick={() => openTask(t)} />
    <Dots t={t} menu={menu} />
  </span>
}
const Dots = ({ t, menu }: { t: Task; menu: Open }) => <B k="gho" h={26} icon="ellipsis" className="ov-dots" lab={`More for ${t.title}`} aria-haspopup="menu" onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); menu(t, r.left, r.bottom + 4) }} />

type NeedProps = { t: Task; p?: string; open: boolean; tick: number; pick: (id: Id) => void; step: (d: 1 | -1) => void; first: boolean; last: boolean; menu: Open; keys: Keys }
const Need = memo(({ t, p, open, pick, step, first, last, menu, keys }: NeedProps) => {
  const q = t.question, title = headline(t)
  if (!open) { const [said, line] = lineOf(t), bad = t.state === 'ready' ? failedChecks(t) : 0; return (
    <div className="ov-need ov-task" data-row={t.id} onContextMenu={right(t, menu)}>
      <button type="button" className="ov-line" aria-expanded={false} onClick={() => pick(t.id)}><Mark s={markOf(t)} /><span className="ov-n" data-n><Name t={t} p={p} /></span>
        <span className="ov-q" title={said}><span data-q><span>{line}</span>{q && q.parts.length > 1 && <small>{partOf(q) + 1} of {q.parts.length}</small>}{t.running_checks ? <small className="ov-chk"><Mark s="work" z={12} />Checks running, Merge waits</small> : bad > 0 && <small className="ov-bad">{bad === 1 ? '1 check failed' : `${bad} checks failed`}</small>}</span></span></button>
      <Acts t={t} menu={menu} answer={() => pick(t.id)} /><Meta t={t} /><Time at={t.since} />
    </div>
  ) }
  const x = { t, keys, dots: <Dots t={t} menu={menu} /> }
  return (
    <section className="ov-need open" data-row={t.id} data-open tabIndex={-1} aria-label={`${t.title}: ${title}`} onContextMenu={right(t, menu)}>
      <i className="ov-hl" /><Mark s={markOf(t)} />
      <div className="ov-who"><button type="button" className="ov-n" data-n onClick={() => openTask(t)}><Name t={t} p={p} /></button>
        <div data-by><span><AgentLogo a={t.agent} />{agentName(t.agent)}</span><Pm a={t.lines.added} d={t.lines.removed} /></div></div>
      {q && t.setup?.ask?.question === q.id ? <AskReady {...x} /> : q ? <Ask key={q.id} q={q} {...x} /> : t.state === 'failed' ? <Failed {...x} /> : t.state === 'ready' ? <Ready {...x} /> : <Answered {...x} />}
      <div className="ov-go"><Time at={t.since} /><span data-go>{!first && <B k="gho" keys="K" onClick={() => step(-1)}>Back</B>}{!last && <B k="gho" keys="J" onClick={() => step(1)}>Next</B>}</span></div>
    </section>
  )
})

// ---------- one quiet line

function Merging({ t }: { t: Task }) {
  const m = t.merge, left = useLeft(m?.until), s = Math.ceil(left / 1000), runs = !m || m.started || s <= 0, text = runs ? mergeNow(t) : `Merges into ${m.into} in ${s} ${s === 1 ? 'second' : 'seconds'}`
  return <><span className="ov-mark">{runs ? <Mark s="work" /> : <span className="ov-ion"><Ring p={left / 100} /></span>}</span>
    <span className="ov-s strong" title={text} data-merge={t.id}>{text}</span>
    {!runs && <span className="ov-more stay"><B h={26} keys="Z" onClick={() => undoMerge(t)}>Undo</B></span>}</>
}
const ActiveFaces = piece(() => import('./subagents-planet').then((m) => m.ActiveFaces))
function Helpers({ task }: { task: Task }) {
  // Loading a helper list can involve reading the task's history.
  const ref = useRef<HTMLElement>(null), [visible, setVisible] = useState(false)
  useEffect(() => {
    const observer = new IntersectionObserver(([entry]) => setVisible(entry.isIntersecting))
    observer.observe(ref.current!)
    return () => observer.disconnect()
  }, [])
  return <small className="ov-helpers" ref={ref} onClick={() => openTask(task)}>{count(task.subagents, 'subagent')}{visible && <ActiveFaces task={task.id} />}</small>
}
type RunProps = { t: Task; p?: string; tick: number; menu: Open }
const Run = memo(({ t, p, menu }: RunProps) => {
  const w = t.queue.length, on = busy(t), long = ago(t.since)
  // Cut off at a small width, so the whole of it is behind the pointer.
  const says = t.state === 'starting' ? 'Starting' : on ? (t.now ? shown(brief(t.now)) : long === 'now' ? 'Just started working' : `Working for ${long}`) : unanswered(t) && t.queue.some((q) => q.offline) ? 'Goes when you’re online' : `Stopped at ${clock(t.since)}`
  return (
    <div className="ov-run ov-task" data-row={t.id} onContextMenu={right(t, menu)}>
      <button type="button" className="ov-n" data-n aria-description={t.state !== 'merging' && t.subagents > 0 ? count(t.subagents, 'subagent') : undefined} onClick={() => openTask(t)}><Name t={t} p={p} /></button>
      {t.state === 'merging' ? <Merging t={t} /> : <>
        <span className="ov-mark"><Mark s={signOf(t.state)} /></span>
        <span className={t.subagents > 0 ? 'ov-s ov-with-helpers' : 'ov-s'} title={says}><span>{says}</span>{t.subagents > 0 && <Helpers task={t} />}{w > 0 && <small>{w === 1 ? '1 message waits' : `${w} messages wait`}</small>}</span>
        <Acts t={t} menu={menu} /></>}
      <Meta t={t} /><Time at={t.created} />
    </div>
  )
})
const Merged = memo(({ t, p, menu }: Omit<RunProps, 'tick'>) => (
  <div className="ov-run ov-merged ov-task" data-row={t.id} onContextMenu={right(t, menu)}><button type="button" className="ov-n" data-n onClick={() => openTask(t)}><Name t={t} p={p} /></button>
    <span className="ov-mark"><Mark s={signOf(t.state)} /></span><span className="ov-s">{t.state === 'merged' && t.lines.files ? `${count(t.lines.files, 'file')} in ${intoOf(t)}` : t.lines.files ? `${count(t.lines.files, 'file')} changed` : 'Answered'}</span>
    <Acts t={t} menu={menu} /><Meta t={t} /><span className="ov-time" title={clock(t.since)}>{clock(t.since).split(', ')[0]}</span></div>
))
const Strip = ({ icon, title, text, children, k }: { icon: ReactNode; title: string; text: string; children?: ReactNode; k: string }) => <div className="ov-strip" data-row={k} role="note">{icon}<b title={title}>{title}</b><span title={text}>{text}</span>{children}</div>
const Head = ({ title, n, end, k }: { title: string; n: number; end?: string; k: string }) => <h2 className="ov-h" data-row={k}><span data-n>{title}</span><em key={n}>{n}</em>{end && <small>{end}</small>}</h2>

/// A plan that is almost used up stops several tasks at once, so it's told once, here.
const tight = () => world.agents.flatMap(eachAccount).flatMap((a) => { const l = fullest(a); return l && (l.used >= 85 || pace(rateKey(a), l).out) && matters(a.kind, a.account ?? '') ? [{ a: a.kind, l, acc: a.account ?? '' }] : [] })
/// Each account has a plan of its own, so a line is only about the tasks that use it.
const uses = (t: Task, a: AgentKind, acc: Id) => t.agent === a && (t.account ?? '') === acc && !t.deleted
/// A plan that runs out only matters here when your work leans on it: a task that goes on, an automation, or what your next task starts with.
/// The sidebar and Usage say it either way.
const matters = (a: AgentKind, acc: Id) => keep.get<{ agent?: string } | null>('choice', null)?.agent === a || [...world.tasks.values()].some((t) => uses(t, a, acc) && !shelved(t) && t.state !== 'merged' && (t.state !== 'answered' || t.queue.length > 0)) || [...autos.values()].some((x) => x.on && x.plan.agent === a)
const planKey = (a: AgentKind, acc: Id) => (acc ? `${a} ${acc}` : a), called = (a: AgentKind, acc: Id) => (world.agents.find((x) => x.kind === a)?.accounts?.length ? `${agentName(a)} (${accountName(a, acc)})` : agentName(a))
const headOf = (a: AgentKind, l: Limit, acc: Id) => { const u = limitNow(planKey(a, acc), l), n = called(a, acc); return u.state === 'full' ? `${n} is used up` : u.state === 'soon' && u.out ? `${n} runs out around ${clock(new Date(u.out).toISOString())}` : `${n} is almost used up` }
/// Bulk queue holds and releases apply only to the tasks in this view.
const waitingFor = (a: AgentKind, acc: Id) => [...world.tasks.values()].filter((t) => uses(t, a, acc) && fits(t) && !shelved(t)).flatMap((t) => t.queue.filter(q => !q.schedule).map((q) => ({ t, q })))
/// The next time it is this time of day.
const nextAt = (hm: string) => { const [h, m] = hm.split(':').map(Number), d = new Date(); d.setHours(h, m, 0, 0); if (d.getTime() <= Date.now()) d.setDate(d.getDate() + 1); return d.toISOString() }
const roomy = (a: AgentKind) => world.agents.find((x) => x.kind !== a && x.version !== null && x.signed_in !== false && (fullest(x)?.used ?? 0) < 85)
/// On the line of a plan that runs out: start the next task on an agent with room, or hold what waits until a time or until the limit starts again.
function LimitActs({ a, l, acc }: { a: AgentKind; l: Limit; acc: Id }) {
  const [menu, setMenu] = useState<{ x: number; y: number; h: number } | null>(null), [working, once] = useOnce(), [at, setAt] = useState('')
  // A personal time or a different limit must keep waiting.
  const all = waitingFor(a, acc), free = all.filter((x) => x.q.until == null), held = all.filter((x) => x.q.limit === l.name && validHoldTime(x.q.until)), other = roomy(a)
  const back = l.resets && Date.parse(l.resets) > Date.now() ? l.resets : null
  const put = (until: string | null, limit: string | null, list = free) => { setMenu(null); once(() => Promise.all(list.map(({ t, q }) => tell({ cmd: 'queue.hold', args: { task: t.id, queued: q.id, until, limit } }))).then((r) => { if (r.every(Boolean)) say(until || limit ? `${count(list.length, 'message')} wait${list.length === 1 ? 's' : ''}` : 'They go now') })) }
  // Every task of this agent that still has work goes on with the other one. A working or asking one is stopped first by the engine.
  const going = [...world.tasks.values()].filter((t) => uses(t, a, acc) && (busy(t) || t.state === 'stopped' || t.state === 'question' || t.state === 'failed'))
  // Moving waits for the limit itself when it runs out soon: the engine moves them the moment the agent says it is used up.
  const out = l.used < 100 ? pace(planKey(a, acc), l).out : null, set = going.filter((t) => t.moving), when = out ? l.name : null
  const move = () => once(() => Promise.all(going.filter((t) => !t.moving).map((t) => tell({ cmd: 'task.move', args: { task: t.id, agent: other!.kind, model: null, until: out ? new Date(out).toISOString() : null, limit: when } }))).then((r) => { const n = r.filter(Boolean).length; if (n) say(out ? `${count(n, 'task')} ${n === 1 ? 'moves' : 'move'} to ${agentName(other!.kind)} at ${clock(new Date(out).toISOString())}` : `${count(n, 'task')} moved to ${agentName(other!.kind)}`) }))
  const unmove = () => once(() => Promise.all(set.map((t) => tell({ cmd: 'task.move.cancel', args: { task: t.id } }))).then((r) => { if (r.some(Boolean)) say('They stay with ' + agentName(a)) }))
  const shut = () => setMenu(null)
  return <span className="ov-hold">
    {set.length > 0 ? <B k="gho" h={26} off={working} title={`${count(set.length, 'task')} ${set.length === 1 ? 'moves' : 'move'} to ${agentName(set[0].moving!.agent)} ${set[0].moving!.at ? `at ${clock(set[0].moving!.at)}${set[0].moving!.limit ? `, or sooner when ${agentName(a)} is used up` : ''}` : `when ${agentName(a)} is used up`}`} onClick={unmove}>Don’t move</B>
      : other && going.length > 0 && <B k="gho" h={26} off={working} title={`${count(going.length, 'task')} of ${agentName(a)} go on with ${agentName(other.kind)}, with notes of what was done${out ? `, when ${agentName(a)} is used up` : ''}`} onClick={move}>{out ? `Move at ${clock(new Date(out).toISOString())}` : `Move to ${agentName(other.kind)}`}</B>}
    {free.length > 0 && back && <B k="gho" h={26} off={working} title={`${count(free.length, 'message')} to ${agentName(a)} wait until the ${limitWord(l.name)} starts again`} onClick={() => put(null, l.name)}>Wait until {clock(back)}</B>}
    {!free.length && held.length > 0 && <B k="gho" h={26} off={working} title={`${count(held.length, 'message')} held`} onClick={() => put(null, null, held)}>Send {held.length === 1 ? 'it' : 'them'} now</B>}
    {free.length > 0 && <span className="drop down"><B k="gho" h={26} icon="ellipsis" lab={back ? 'Wait until another time' : 'Wait until'} aria-haspopup="menu" aria-expanded={!!menu} onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(), w = Math.min(360, innerWidth - 16); setMenu(menu ? null : { x: Math.max(8, Math.min(r.right - w, innerWidth - w - 8)), y: r.bottom + 6, h: innerHeight - r.bottom - 14 }) }}>{back ? undefined : 'Wait until'}</B>
      {menu && <Menu className="ov-hold-m at" style={{ left: menu.x, top: menu.y, maxHeight: menu.h }} label="Wait until" close={shut} items={[
        ...(back ? [{ t: `When the ${limitWord(l.name)} starts again`, r: clock(back), icon: 'refresh-cw' as const, do: () => put(null, l.name) }] : []),
        { t: 'In an hour', r: clock(new Date(Date.now() + 3.6e6).toISOString()), icon: 'clock' as const, do: () => put(new Date(Date.now() + 3.6e6).toISOString(), null) },
        { t: 'Tomorrow morning', r: clock(nextAt('09:00')), icon: 'sun' as const, do: () => put(nextAt('09:00'), null) },
      ]} foot={<form className="ov-hold-at" onSubmit={(e) => { e.preventDefault(); if (at) put(nextAt(at), null) }}><label>At<TimeInput value={at} set={setAt} /></label><B k="gho" h={26} off={!at} onClick={() => put(nextAt(at), null)}>Wait</B></form>} />}</span>}
  </span>
}
/// The line of a plan that runs out. It follows every task, so a move that waits shows at once.
function LimitLine({ a, l, acc }: { a: AgentKind; l: Limit; acc: Id }) {
  useSignal(sAny); useUsageNow()
  return <Strip k={':limit' + planKey(a, acc)} icon={<span><Meter p={l.used} z={16} tone={l.used >= 100 ? 'full' : 'soon'} /></span>} title={headOf(a, l, acc)} text={movingOf(a, acc) || roomOf(a, l)}><LimitActs a={a} l={l} acc={acc} /></Strip>
}
/// An automation that failed before it had a task, or that Savrion switched off. One with a task stands above already, with that task.
function FailedAutos() {
  useSignal(sAutos)
  return <>{[...autos.values()].filter((a) => broken(a) && (!mem.only || a.plan.project === mem.only) && (a.paused || !a.runs.at(-1)?.task)).map((a) => <Strip key={a.id} k={':auto' + a.id} icon={<span><Mark s="fail" /></span>} title={shownName(a.plan.name)} text={shownName(state(a).text.replace(/\s+/g, ' '))}><B k="gho" h={26} onClick={() => go({ at: 'auto', id: a.id })}>Look at it</B></Strip>)}</>
}
/// Tasks that wait to move say so on the line, until the move happens or you take it back.
function movingOf(a: AgentKind, acc: Id) {
  const m = [...world.tasks.values()].filter((t) => uses(t, a, acc) && t.moving), x = m[0]?.moving
  return x ? `${count(m.length, 'task')} ${m.length === 1 ? 'moves' : 'move'} to ${agentName(x.agent)} ${x.at ? `at ${clock(x.at)}` : `when ${agentName(a)} is used up`}` : ''
}
/// Another agent with room says where work can go on. Otherwise when this one starts again.
function roomOf(a: AgentKind, l: Limit) {
  const other = world.agents.find((x) => x.kind !== a && x.version !== null && x.signed_in !== false && (fullest(x)?.used ?? 0) < 85)
  if (other) { const n = [...world.tasks.values()].filter((t) => t.agent === other.kind && (busy(t) || t.state === 'stopped')).length; return `${agentName(other.kind)} has room${n ? ` for its ${n === 1 ? 'task' : `${n} tasks`}` : ''}` }
  return `${l.name}${l.resets ? `, starts again at ${clock(l.resets)}` : ''}`
}

// ---------- rows glide to their new place

const spring = (z: number, n = 26) => { const w = -Math.log(0.002) / z, d = w * Math.sqrt(1 - z * z); return `linear(${Array.from({ length: n + 1 }, (_, i) => { const t = i / n; return i === n ? 1 : +(1 - Math.exp(-z * w * t) * (Math.cos(d * t) + ((z * w) / d) * Math.sin(d * t))).toFixed(4) }).join(', ')})` }
/// A touch too far and then still. `SOFT` has no such touch, for long ways.
const SPRING = spring(0.74), SOFT = spring(0.93), T = 280
type Place = { y: number; top: number; h: number; part: string }
/// Measures after every change and lets each row slide from where it was. Nothing runs while nothing moves.
export function useGlide(box: RefObject<HTMLDivElement | null>, mine: RefObject<boolean>) {
  const was = useRef<{ w: number; open: string | undefined; at: Map<string, Place> } | null>(null)
  useLayoutEffect(() => {
    const b = box.current!, all = [...b.querySelectorAll<HTMLElement>('[data-row]')], old = was.current, half = new Map<string, number>()
    // A row that is still on its way starts from where it is now.
    for (const r of all) for (const a of r.getAnimations()) if (a.id === 'clip') a.cancel(); else if (a.id === 'glide') { half.set(r.dataset.row!, new DOMMatrix(getComputedStyle(r).transform).m42); a.cancel() }
    const zero = b.getBoundingClientRect().top - b.scrollTop, at = new Map<string, Place>(), open = all.find((r) => r.dataset.open !== undefined), id = open?.dataset.row
    // The eye follows the middle of the name, whether the row is open or not.
    for (const r of all) { const q = r.getBoundingClientRect(), n = (r.querySelector('[data-n]') ?? r).getBoundingClientRect(); at.set(r.dataset.row!, { y: n.top + n.height / 2 - zero, top: q.top - zero, h: q.height, part: r.parentElement?.dataset.part ?? '' }) }
    was.current = { w: b.clientWidth, open: id, at }
    if (!old) hold()
    else if (id && (old.open !== id || Math.abs((old.at.get(id)?.top ?? 0) - at.get(id)!.top) > 1)) hold(!mine.current)
    mine.current = false
    if (!old || old.w !== b.clientWidth || calm()) return
    const from = b.scrollTop - 200, to = b.scrollTop + b.clientHeight + 200, seen = (y: number) => y > from && y < to
    // When another row opens, everything moves with one curve and without overshoot. Then each edge goes in a straight line from
    // where it was to where it ends, and two rows that don't touch at the start or the end never touch in between.
    const opening = !!open && old.open !== id, how = (d: number) => ({ easing: opening || Math.abs(d) > 130 ? SOFT : SPRING })
    let up = 0
    for (const r of all) {
      const k = r.dataset.row!, p = old.at.get(k), n = at.get(k)!
      if (!p) { if (seen(n.y)) move(r, [{ opacity: 0, transform: 'translateY(-6px)' }, {}], 200); continue }
      const d = p.y + (half.get(k) ?? 0) - n.y
      if (Math.abs(d) < 0.5 || (!seen(p.y) && !seen(n.y))) continue
      if (k === id) up = d
      const a = move(r, [{ transform: `translateY(${d}px)` }, { transform: 'none' }], T, how(d))
      if (!a) continue
      a.id = 'glide'
      if (p.part !== n.part) { r.classList.add('fly'); a.onfinish = a.oncancel = () => r.classList.remove('fly'); move(r.querySelector('.ov-mark'), [{ scale: 0.2 }, { scale: 1 }], 240, { easing: SPRING }) }
    }
    if (old.open === id || !open) return
    // The light behind the open question glides along, and the line grows into the question.
    const p = old.at.get(old.open ?? ''), n = at.get(id!)!, me = old.at.get(id!)
    // The light comes from the row that was open, or else grows out of this row as it was. What is open only shows inside the light,
    // so the buttons never lie over the row below, and the light never lags behind the words.
    const f = p ?? me
    if (f) {
      const d = f.top - n.top - up, below = n.h - f.h - d
      move(open.querySelector('.ov-hl'), [{ transform: `translateY(${d}px)`, height: f.h + 'px' }, { transform: 'none', height: n.h + 'px' }], T, how(d))
      const c = move(open, [{ clipPath: `inset(${d}px 0 ${below}px 0 round 12px)` }, { clipPath: 'inset(0 0 0 0 round 12px)' }], T, how(d)); if (c) c.id = 'clip'
    }
    // Rows that pass through the light on their way up come before the answers do.
    const late = p && n.top < p.top ? T - 80 : 40
    move(open.querySelector('[data-q]'), [{ transform: 'scale(.765)' }, { transform: 'none' }], T, { easing: SOFT })
    move(open.querySelector('[data-d]'), [{ opacity: 0, transform: 'translateY(-8px)' }, {}], 220, { delay: late, fill: 'backwards' })
    for (const s of ['[data-by]', '[data-go]']) move(open.querySelector(s), [{ opacity: 0 }, {}], 180, { delay: late, fill: 'backwards' })
    move(all.find((r) => r.dataset.row === old.open)?.querySelector('[data-q]'), [{ transform: 'scale(1.3)' }, { transform: 'none' }], T, { easing: SOFT })
  })
}

// ---------- the page

const PAGE = 50
const fits = (t: Task) => !mem.only || groupOf(t) === mem.only
const byUse = (m: Map<Id, Project>) => [...m.values()].sort((a, b) => b.used.localeCompare(a.used))
const parts = () => {
  const all = [...world.tasks.values()].filter((t) => !t.deleted && !shelved(t)), rank = (t: Task) => (t.state === 'merging' ? 0 : t.state === 'stopped' ? 2 : 1)
  return {
    needs: waitingTasks().filter(t => firstTime(t) == null),
    scheduled: all.filter(t => firstTime(t) != null).sort((a, b) => firstTime(a)! - firstTime(b)!),
    // Done in your own folder, or just answered: nothing waits for you there, but this is where you find it back.
    done: all.filter((t) => (t.state === 'done' || t.state === 'answered') && firstTime(t) == null && !unanswered(t) && !needsYou(t) && (t.put.pinned || !away(t, null))).sort((a, b) => b.since.localeCompare(a.since)),
    merged: all.filter((t) => t.state === 'merged').sort((a, b) => b.since.localeCompare(a.since)),
    // A first message that waits for the internet has no answer yet.
    prog: all.filter((t) => busy(t) || (unanswered(t) && t.queue.some((q) => q.offline)) || t.state === 'merging' || t.state === 'stopped').sort((a, b) => rank(a) - rank(b) || b.created.localeCompare(a.created)),
  }
}


export function Overview() {
  const w = useWorld(); useSignal(sAny); useSignal(sMem)
  const [tick, setTick] = useState(0), [menu, setMenu] = useState<{ t: Task; x: number; y: number } | null>(null)
  const box = useRef<HTMLDivElement>(null), at = useRef(0), mine = useRef(false), keys = useRef<(() => void)[]>([])
  useEffect(() => { const i = setInterval(() => setTick((n) => n + 1), 30_000); return () => clearInterval(i) }, [])
  useLayoutEffect(() => { const b = box.current!; b.scrollTop = mem.top; return () => { mem.top = b.scrollTop } }, [])
  if (mem.only && mem.only !== CHATS && !w.projects.has(mem.only)) mem.only = null
  const pairs = w.clashes.filter((c) => !mem.only || c.project === mem.only), asks = pairs.filter((c) => !c.first).length
  const all = parts(), needs = all.needs.filter(fits), prog = all.prog.filter(fits), scheduled = all.scheduled.filter(fits), done = all.done.filter(fits), merged = all.merged.filter(fits)
  // One wake-up for the list. Keep listening for clock changes after the last deadline.
  const now = Date.now(), next = scheduled.find(t => firstTime(t)! > now)
  usePassed(next ? firstTime(next)! : scheduled.length ? firstTime(scheduled[0])! : undefined)
  const reviewDue = scheduled.some(t => firstTime(t)! <= now && firstSchedule(t)!.review)
  // The project you used last goes without a name, so that the others stand out.
  const home = byUse(w.projects)[0]?.id, name = (t: Task) => (t.project !== home && !mem.only ? placeName(t) || undefined : undefined)

  // When the open one is answered, the next one takes its place.
  const found = needs.findIndex((t) => t.id === mem.open), i = found < 0 ? Math.min(at.current, needs.length - 1) : found, cur = needs[i]
  useLayoutEffect(() => { at.current = Math.max(0, i); mem.open = cur?.id ?? null; if (!cur) keys.current = [] })
  useGlide(box, mine)
  const pick = useRef((id: Id) => {
    mine.current = true; put({ open: id })
    requestAnimationFrame(() => {
      // The overview can be gone by now, after a key that opened another screen.
      const b = box.current, r = b?.querySelector<HTMLElement>('[data-open]')
      if (!b || !r) return
      r.focus({ preventScroll: true })
      if (b.querySelector('[data-part=needs] > *') === r) b.scrollTop = 0; else r.scrollIntoView({ block: 'nearest' })
    })
  }).current
  const by = useRef<(d: 1 | -1) => void>(() => {}), step = useRef((d: 1 | -1) => by.current(d)).current, show = useRef<Open>((t, x, y) => setMenu({ t, x, y })).current
  by.current = (d) => { const n = needs[i + d]; if (!n) return; if (i + d >= PAGE + mem.more.needs) mem.more.needs += PAGE; pick(n.id) }

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (layerOpen() || e.ctrlKey || e.metaKey || e.altKey || (e.target as Element).closest?.('input,textarea,[contenteditable]')) return
      const k = e.key.toLowerCase(), n = /^[1-9]$/.test(k) ? keys.current[+k - 1] : undefined
      const merges = k === 'z' ? parts().prog.filter((t) => t.merge && !t.merge.started && fits(t)).sort((a, b) => b.since.localeCompare(a.since)) : []
      if (k === 'j' || k === 'k') step(k === 'j' ? 1 : -1)
      else if (n) { if (!e.repeat) n() }
      else if (k === 'enter' && mem.open && !(e.target as Element).closest?.('button')) { const t = world.tasks.get(mem.open); if (t && !e.repeat) openTask(t) }
      else if (merges.length) { if (!e.repeat) undoMerge(merges[0]) }
      else if (k === 'f' && filterOpen.f) filterOpen.f()
      else if (k === 'escape' && mem.only) put({ only: null })
      else return
      e.preventDefault(); e.stopPropagation()
    }
    // Before the keys of the whole window, so that Esc takes away the filter.
    addEventListener('keydown', key, true); act.answer = (n) => keys.current[n]?.()
    return () => { removeEventListener('keydown', key, true); act.answer = undefined }
  }, [])

  if (![...w.tasks.values()].some((t) => !t.deleted)) return <div className="ov" ref={box} data-part="chat"><div className="ov-in"><OfflineRow text="Agents need the internet to answer." /><DayOne /></div></div>
  const day = new Date().toDateString(), today = merged.filter((t) => new Date(t.since).toDateString() === day), list = today.length && !mem.more.merged ? today.slice(0, PAGE) : merged.slice(0, PAGE + mem.more.merged)
  const away = mem.only ? [...all.needs, ...all.prog].filter((t) => !fits(t)) : [], you = away.filter(needsYou), files = (today.length ? today : merged).reduce((n, t) => n + t.lines.files, 0)
  const rest = (k: 'needs' | 'prog' | 'scheduled' | 'done', n: number) => { const left = n - PAGE - mem.more[k]; return left > 0 && <B k="gho" h={30} className="ov-all" onClick={() => put({ more: { ...mem.more, [k]: mem.more[k] + PAGE } })}>{left > PAGE ? `Show ${PAGE} more, ${left} are left` : `Show ${left} more`}</B> }
  const progress = <Fragment key="progress">
    {prog.length > 0 && <Head title={prog.some((t) => t.state !== 'stopped') ? 'In progress' : 'Stopped'} n={prog.length} end="since start" k=":prog" />}
    <div data-part="prog">{prog.slice(0, PAGE + mem.more.prog).map((t) => <Run key={t.id} t={t} p={name(t)} tick={tick} menu={show} />)}</div>
    {rest('prog', prog.length)}
  </Fragment>
  return (
    <div className="ov" ref={box} data-part="chat">
      <div className="ov-in" style={clockWidth()}>
        <OfflineRow text="Agents need the internet to answer." />
        {!needs.length && !asks && reviewDue ? null : needs.length || asks || mem.only ? <Head title="Needs you" n={needs.length + asks} end={needs.length + asks ? 'waiting' : undefined} k=":needs" /> : <Calm n={prog.filter((t) => t.state !== 'stopped').length} />}
        {pairs.length > 0 && <Suspense fallback={null}><Pairs only={mem.only} /></Suspense>}
        <div data-part="needs">
          {needs.slice(0, PAGE + mem.more.needs).map((t, n) => <Need key={t.id} t={t} p={name(t)} open={n === i} tick={tick} pick={pick} step={step} first={n === 0} last={n === needs.length - 1} menu={show} keys={keys} />)}
          {!needs.length && !asks && !reviewDue && mem.only && <div className="ov-none" data-row=":none"><Mark s="ready" /><span>{mem.only ? `Nothing needs you in ${w.projects.get(mem.only)?.name ?? 'your chats'}.` : 'Nothing needs you. You’ll see it here when something does.'}</span>{!prog.length && !mem.only && <B k="pri" h={30} keys={keyOf('new')} onClick={() => go({ at: 'new' })}>New task</B>}</div>}
        </div>
        {rest('needs', needs.length)}
        <FailedAutos />
        {tight().map(({ a, l, acc }) => <LimitLine key={planKey(a, acc)} a={a} l={l} acc={acc} />)}
        {!reviewDue && progress}
        {scheduled.length > 0 && <Head title="Scheduled" n={scheduled.length} k=":scheduled" />}
        <div data-part="scheduled">{scheduled.slice(0, PAGE + mem.more.scheduled).map((t) => {
          const { at, review } = firstSchedule(t)!, due = at <= now
          const date = localTime(new Date(at), 'medium')
          return <div key={t.id} className="ov-run ov-task" data-row={t.id} onContextMenu={right(t, show)}>
            <button type="button" className="ov-n" data-n onClick={() => openTask(t)}><Name t={t} p={name(t)} /></button>
            <span className="ov-mark">{due && review ? <Mark s="ask" /> : <Icon n="clock" z={14} label="Scheduled" />}</span>
            <span className="ov-s" title={date}>{scheduleLabel(review, due, date)}{due && ' · ' + date}</span>
            <span className="ov-more"><B h={26} onClick={() => openTask(t)}>Review</B><Dots t={t} menu={show} /></span><Meta t={t} />
          </div>
        })}</div>
        {rest('scheduled', scheduled.length)}
        {reviewDue && progress}
        {done.length > 0 && <Head title="Done" n={done.length} k=":done" />}
        <div data-part="done">{done.slice(0, PAGE + mem.more.done).map((t) => <Merged key={t.id} t={t} p={name(t)} menu={show} />)}</div>
        {rest('done', done.length)}
        {away.length > 0 && <Strip k=":away" icon={<span className="dim"><OwnIcon n="hidden" z={14} /></span>} title={`${count(away.length, 'task')} ${away.length === 1 ? 'is' : 'are'} hidden`}
          text={you.length ? `${you.length === 1 ? 'One needs' : `${you.length} need`} you: ${you[0].title}${you.length > 1 ? ` and ${you.length - 1} more` : ''}` : away.length === 1 ? 'It doesn’t need you' : 'None of them needs you'}><B k="gho" h={26} keys="Esc" onClick={() => put({ only: null })}>Show all</B></Strip>}
        {merged.length > 0 && <>
          <button type="button" className="ov-fold" data-row=":merged" aria-expanded={mem.merged} onClick={() => put({ merged: !mem.merged, more: { ...mem.more, merged: 0 } })}>
            <Icon n="chevron-right" z={14} className="tw" /><b data-n>{today.length ? 'Merged today' : 'Merged'}<em>{today.length || merged.length}</em></b><span className="ov-q">{count(files, 'file')} changed</span><span className="ov-time">last at {clock(merged[0].since)}</span></button>
          <div data-part="merged">{mem.merged && list.map((t) => <Merged key={t.id} t={t} p={name(t)} menu={show} />)}</div>
          {mem.merged && merged.length > list.length && <B k="gho" h={26} className="ov-all" onClick={() => put({ more: { ...mem.more, merged: mem.more.merged + PAGE } })}>{list.length === today.length ? 'Show older' : 'Show more'}</B>}
        </>}
        <LaterFold />
      </div>
      {menu && <Menu className="at" label={`More for ${menu.t.title}`} style={{ left: menu.x, top: menu.y }} items={taskItems([world.tasks.get(menu.t.id) ?? menu.t])} close={() => setMenu(null)} />}
    </div>
  )
}
/// Nothing needs you: the planet comes up, and the lists stand quietly below it.
function Calm({ n }: { n: number }) {
  useUi()
  return <div className="ov-calm" data-row=":calm">
    <div className="sky" aria-hidden><div><Planet id="calm" w={3600} h={320} top={186} R={2200} k={1.5} light={isLight()} /></div></div>
    <div className="ov-calm-t"><h2>Nothing needs you</h2>
      <p>{n ? `${count(n, 'task')} ${n === 1 ? 'is' : 'are'} in progress. When one needs you, it comes here.` : 'Start a task. When it needs you, it comes here.'}</p>
      {!n && <B k="pri" h={34} keys={keyOf('new')} onClick={() => go({ at: 'new' })}>New task</B>}</div>
  </div>
}

// ---------- the title bar and the sidebar

const filterOpen: { f?: () => void } = {}
export function OverviewBar() {
  const w = useWorld(); useSignal(sAny); useSignal(sMem); useUi()
  const [open, setOpen] = useState(false), all = [...w.tasks.values()].filter((t) => !t.deleted && !shelved(t)), on = all.filter(busy), p = mem.only ? w.projects.get(mem.only) : undefined, small = narrow(), chats = all.some((t) => !t.project), some = w.projects.size + +chats > 1 && all.length > 0
  useEffect(() => { filterOpen.f = some ? () => setOpen(true) : undefined; return () => { filterOpen.f = undefined } }, [some])
  // Only what this button stopped goes on again, not what you stopped for another reason.
  const halted = all.filter((t) => t.state === 'stopped' && mem.stopped.has(t.id))
  const live = (id?: Id) => all.filter((t) => (!id || groupOf(t) === id) && (firstTime(t) != null || needsYou(t) || (t.state !== 'merged' && t.state !== 'answered' && t.state !== 'done'))).length
  const each = (l: Task[], cmd: 'task.stop' | 'task.continue') => { for (const t of l) void tell({ cmd, args: { task: t.id } }) }
  const Each = (o: { icon: 'pause' | 'play'; lab: string; text: string; do: () => void }) => <B k="gho" className="ov-each" icon={o.icon} lab={o.lab} onClick={o.do}><span>{o.text}</span></B>
  return (
    <TitleBar right={<>
      {small && <><B k="gho" icon="square-pen" lab={`New task, ${keyOf('new')}`} onClick={() => go({ at: 'new' })} /><B k="gho" icon="search" lab={`Search, ${keyOf('search')}`} onClick={openSearch} /></>}
      {some && <span className="drop down ov-filter"><B k="gho" className="only" lab="Filter, F" aria-haspopup="menu" aria-expanded={open} data-opens={open ? 'on' : undefined} onClick={() => setOpen(!open)}><OwnIcon n="filter" /></B>
        {open && <Menu className="end projects" label="Filter" close={() => setOpen(false)} items={[{ t: chats ? 'Everything' : 'All projects', icon: 'layers', radio: true, on: !mem.only, r: live(), do: () => put({ only: null }) }, null, ...byUse(w.projects).map((x): MenuItem => ({ t: x.name, icon: 'folder', radio: true, on: x === p, r: live(x.id) || '', do: () => put({ only: x.id }) })), ...(chats ? [{ t: 'Chats', icon: 'message-square', radio: true, on: mem.only === CHATS, r: live(CHATS) || '', do: () => put({ only: CHATS }) } as const] : [])]} />}</span>}
      {on.length > 0 ? Each({ icon: 'pause', lab: on.length === 1 ? 'Stop all: the task that works now' : `Stop all: ${on.length} tasks that work now`, text: 'Stop all', do: () => { put({ stopped: new Set(on.map((t) => t.id)) }); each(on, 'task.stop') } })
        : halted.length > 0 && Each({ icon: 'play', lab: `Continue all: the ${count(halted.length, 'task')} you stopped here`, text: 'Continue all', do: () => { put({ stopped: new Set() }); each(halted, 'task.continue') } })}
    </>}>
      <Views on="overview" chip={mem.only === CHATS ? 'Chats' : undefined} clear={() => put({ only: null })} />
    </TitleBar>
  )
}

// ---------- the first day: a place to write, and what is set up

function DayOne() {
  useSchedule()
  const w = useWorld(), list = byUse(w.projects)
  const [pid, setPid] = useState(() => mem.only ?? keep.get('project', '')), [works, setWorks] = useState<WorksIn | null>(null), p = w.projects.get(pid)
  const here = w.agents.filter((a) => a.version !== null && !agentPrefs.off.includes(a.kind)), agent = here.find((a) => a.signed_in !== false) ?? here[0]
  const [choice, setChoice] = useState<Choice>(() => lastChoice(agent?.kind ?? 'claude')), [picked, setPicked] = useState(false)
  // This small box has no account picker. Leave existing drafts and unavailable destinations to New task.
  const draft = draftDestination(), [incoming] = useState(draft)
  const was = draft && !picked ? { agent: draft.agent, model: draft.model, effort: draft.effort, setting: choice.setting } : choice
  const kind = picked || draft || here.some((a) => a.kind === was.agent) || !agent ? was.agent : agent.kind
  const selected = modelOf(kind, was.model), missingModel = picked && was.model && !selected, m = (was.model ? selected : undefined) ?? modelOf(kind, agentPrefs.model[kind] ?? null) ?? modelOf(kind, null)
  const ready = here.some((a) => a.kind === kind && a.signed_in !== false)
  const available = draft && here.some((a) => a.kind === draft.agent && a.signed_in !== false && (!draft.model || a.models.some((m) => m.id === draft.model)))
  const resume = incoming ?? (draft && (draft.account || !available || (draft.project && !w.projects.has(draft.project))) ? draft : null)
  const full = resume || accountOf(kind, p?.id)
  const now: Choice = missingModel ? was : { agent: kind, model: m?.id ?? null, effort: was.effort && m?.efforts.includes(was.effort) ? was.effort : startEffort(kind, m), setting: was.setting }
  const open = () => void addProject().then((x) => x && setPid(x.id))
  // One agent is enough. With one that is ready the others are no step anymore: they are in Settings, Agents and models.
  const able = w.agents.filter((a) => a.version !== null && a.signed_in !== false)
  const rows: [boolean, string, string, ReactNode?][] = [
    ...(able.length ? able : w.agents).map((a): [boolean, string, string, ReactNode?] => {
      const ok = a.version !== null && a.signed_in !== false
      return [ok, a.kind === 'claude' ? 'Claude Code' : agentName(a.kind), ok ? (a.signed_in ? 'Signed in' : 'Ready') : a.version === null && (a.found || a.old) ? notThere(a) : `${notThere(a)} yet`, ok ? null : a.version !== null ? <><SignB a={a} h={26} /><SignMore a={a} /></> : a.found ? null : a.kind === 'claude' ? <GetClaude /> : a.kind === 'codex' ? <GetCodex /> : null]
    }),
    ...list.slice(0, 5).map((x): [boolean, string, string, ReactNode?] => [true, x.name, x.folder, x === list[0] && <B k="gho" h={26} onClick={open}>Open another folder</B>]),
  ]
  return (
    <div className="ov-one">
      <header><h2>Nothing here yet</h2><p>Give an agent its first task. This page then shows what every task does, and which one needs you.</p></header>
      {full ? <B k="pri" onClick={() => go({ at: 'new', project: resume?.project ?? p?.id })}>{resume ? 'Continue your draft' : 'New task'}</B> :
      <Composer key="new" id="new" unavailable={!ready || !!missingModel} project={p?.id} draftWorks={p ? works ?? p.works ?? 'folder' : 'alone'} label={p ? `New task in ${p.name}` : 'New chat'} hint={p ? `What should change in ${p.name}?` : 'Ask anything, or say what to make'} run={false} value={now} fixed={false} down set={(c) => { const n = { ...now, ...c }; if (c.agent) setPicked(true); setChoice(n); keep.set('choice', n); if (c.setting) choseMode(c.setting) }}
        lead={<FolderPick p={p} set={setPid} />}
        send={async (text, files, _when, _late, hold, helper, send) => {
          if (!ready) { say('Choose an agent that is ready to start'); return false }
          if (missingModel) { say('This model is unavailable. Choose another model.', { bad: true }); return false }
          const request = navigationRequest()
          // Another window can replace the ordinary draft while Overview waits too.
          const follow = !hold && scheduledVersion() === null ? followStart() : null
          const r = await startMessage({ ...(helper && { subagent_model: helper }), ...(send && { send }), project: p?.id ?? '', text, files, ...now, account: '', after_plan: afterPlan(), works: p ? works ?? p.works ?? 'folder' : 'alone' }, hold)
          follow?.finish(r?.is === 'task' ? r.task.id : undefined)
          if (r?.is !== 'task') return r === undefined ? 'unsure' : false
          if (!world.tasks.has(r.task.id)) world.tasks.set(r.task.id, r.task)
          if (navigationRequest() === request && view().at === 'overview') {
            keep.set('project', p?.id ?? '')
            looked(r.task)
            go({ at: 'chat', task: r.task.id })
          }
          return true
        }} />}
      {!full && <WorksPick agent={now.agent} p={p} works={works ?? p?.works ?? 'folder'} set={setWorks} />}
      <RecoveredStarts />
      <h2 className="ov-h ov-first">{able.length ? <span>Ready</span> : <><span>One of these is enough</span><B k="gho" h={26} onClick={() => void tell({ cmd: 'agents.check', args: {} })}>Check again</B></>}</h2>
      {rows.map(([ok, t, s, b], i) => <div key={i} className="ov-set">{ok ? <Mark s="ready" /> : <svg className="i" role="img" aria-label="Not yet" width="14rem" height="14rem" viewBox="0 0 14 14" fill="none"><circle cx="7" cy="7" r="5.4" stroke="var(--chk)" strokeWidth="1.2" /></svg>}<b title={t}>{t}</b><span title={s}>{s}</span>{b}</div>)}
    </div>
  )
}
