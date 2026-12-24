import './checks.css'
import { useEffect, useRef, useState } from 'react'
import { tell, useOnce } from './ask'
import { sendOnce } from './once'
import { openChecks } from './checks-open'
import { B, count, cx, Dialog, Icon, Mark, took } from './kit/kit'
import { readNumber } from './number'
import type { Item } from './rows'
import { checkName, Timer } from './row-tools'
import { Linked } from './linked'
import { shown } from './shown'
import { agentName, ask, busy, chatOf, Signal, useSignal, world } from './store'
import type { Check, CheckKind, CheckList, Id, Problem, Task } from './types'
import { go, say } from './ui'

/// The user's own checks of each project, as the engine last said. Asked once per project while the window is open.
type Lists = { saved: CheckList | null; suggested: CheckList }
const lists = new Map<Id, Lists>(), sLists = new Signal(), asked = new Set<Id>()
const load = (project: Id) => {
  asked.add(project)
  void ask({ cmd: 'project.checks', args: { project } }).then((r) => { if (r.is === 'checks') { lists.set(project, r); sLists.fire() } }, () => asked.delete(project))
}
export function useChecks(project: Id): Lists | undefined {
  useSignal(sLists)
  useEffect(() => { if (!asked.has(project)) load(project) }, [project])
  return lists.get(project)
}

export { openChecks }
const kinds = Object.keys(checkName) as CheckKind[]
type Line = { key: number; kind: CheckKind; command: string }
export function ChecksSetup({ project, close }: { project: Id; close: () => void }) {
  const l = useChecks(project), name = world.projects.get(project)?.name ?? 'this project'
  const [lines, setLines] = useState<Line[] | null>(null), [mins, setMins] = useState(''), [saving, setSaving] = useState(false), n = useRef(0)
  useEffect(() => {
    if (!l || lines) return
    const from = l.saved ?? l.suggested
    setLines(from.checks.map((c) => ({ key: n.current++, ...c }))); setMins(String(Math.max(1, Math.round(from.seconds / 60))))
  }, [l])
  const change = (key: number, to: Partial<Line>) => setLines((x) => x!.map((c) => (c.key === key ? { ...c, ...to } : c)))
  const add = () => { const k = n.current++; setLines((x) => [...x!, { key: k, kind: kinds.find((d) => !x!.some((c) => c.kind === d)) ?? 'test', command: '' }]); requestAnimationFrame(() => document.querySelector<HTMLInputElement>(`[data-line="${k}"]`)?.focus()) }
  const typed = readNumber(mins, 'Type whole minutes'), m = 'n' in typed ? typed.n : 0, ok = m >= 1 && m <= 1440, why = ok || !mins.trim() ? '' : 'why' in typed ? typed.why : 'Type 1 to 1440 minutes'
  const save = async () => {
    if (!lines || !ok || saving) return
    setSaving(true)
    const checks = lines.map((c) => ({ kind: c.kind, command: c.command.trim() })).filter((c) => c.command)
    const r = await tell({ cmd: 'project.checks.set', args: { project, checks: { checks, seconds: m * 60 } } })
    setSaving(false)
    if (r?.is === 'checks') { lists.set(project, r); sLists.fire(); say(checks.length ? `${count(checks.length, 'check')} saved` : 'No checks saved'); close() }
  }
  return <Dialog label={`Checks for ${name}`} close={close} className="own-set">
    <h2>Checks for {name}</h2>
    <p>When you click Run checks, these commands run one after the other in the task’s copy. <b>They run the task’s changed code on this computer, with your rights.</b> Savrion keeps this list itself, not in your project, so an agent can’t change it.</p>
    {!l ? <p className="own-wait">Reading the project…</p> : <>
      {!l.saved && <p className="own-from">{l.suggested.checks.length ? 'Suggested from your project’s files. Nothing has run yet, and nothing runs until you save and click Run checks.' : 'Nothing to suggest was found in your project’s files. Add a command.'}</p>}
      <ol className="own-lines" aria-label="Commands">{lines?.map((c, i) => <li key={c.key}>
        <select aria-label={`Kind of check ${i + 1}`} value={c.kind} onChange={(e) => change(c.key, { kind: e.target.value as CheckKind })}>{kinds.map((k) => <option key={k} value={k}>{checkName[k]}</option>)}</select>
        <input data-line={c.key} aria-label={`Command of check ${i + 1}`} value={c.command} spellCheck={false} placeholder="npm test" onChange={(e) => change(c.key, { command: e.target.value.replace(/[\r\n]+/g, ' ') })}
          onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void save() } }} />
        <B k="gho" h={30} icon="x" lab={`Remove ${c.command.trim() || `check ${i + 1}`}`} onClick={() => setLines((x) => x!.filter((y) => y.key !== c.key))} />
      </li>)}</ol>
      <B k="gho" icon="plus" onClick={add}>Add a check</B>
      <label className="own-time"><span>Each check may take up to</span><input inputMode="numeric" aria-label="Time limit of one check, in minutes" aria-invalid={!ok || undefined} value={mins} maxLength={8} onChange={(e) => setMins(e.target.value)} /><span>minutes. Then it is ended, with everything it started.</span></label>
      {why && <p role="alert" className="own-why">{why}</p>}
    </>}
    <div className="acts"><B data-first h={34} onClick={close}>Cancel</B><B k="pri" h={34} off={!lines || !ok || saving} onClick={() => void save()}>{saving ? 'Saving' : 'Save checks'}</B></div>
  </Dialog>
}

/// Starts the user's checks of a task. The engine says why when it can't.
export const runChecks = (t: Task) => void ask({ cmd: 'task.checks.run', args: { task: t.id } }).catch((p: Problem) => say(p.text, { bad: true }))
export const stopChecks = (t: Task) => void tell({ cmd: 'task.checks.stop', args: { task: t.id } })
/// Why Run checks can't start now, in words. Null: it can.
export const notNow = (t: Task) => (busy(t) ? `Waits until ${agentName(t.agent)} is done` : t.state === 'merging' ? 'The task is merging' : null)

/// The steps of the user's runs, from the chat: they carry the output as it comes.
const ownSteps = (t: Task) => chatOf(t).rows.list.flatMap((r) => (r.k === 'work' && r.own ? r.items.flatMap((x) => (x.k === 'step' && x.check ? [x] : [])) : []))
type StepItem = Extract<Item, { k: 'step' }>

/// Whether you opened the checks of a task, as long as the window is open.
const opened = new Map<string, boolean>()
/// Under the files: your own checks and what the agent ran, how each went. Folded when all passed, open when one failed or runs.
export function Checks({ task }: { task: Task }) {
  const chat = chatOf(task), l = useChecks(task.project); useSignal(chat.signal)
  const list = task.checks ?? [], run = task.running_checks ?? null, mine = l?.saved?.checks ?? []
  const agent = list.filter((c) => c.by !== 'user'), current = list.filter((c) => !c.edited_after)
  const bad = current.filter((c) => !c.ok).length, earlier = list.length - current.length
  const [open, setOpen0] = useState(() => opened.get(task.id) ?? bad > 0)
  const setOpen = (on: boolean) => { opened.set(task.id, on); setOpen0(on) }
  useEffect(() => { if (run) setOpen0(true) }, [!!run])
  // Just saved for the first time: open, so you see the list and Run checks.
  const had = useRef(l?.saved); useEffect(() => { if (had.current === null && l?.saved) setOpen(true); had.current = l?.saved }, [l?.saved])
  const steps = ownSteps(task), began = run ? Date.parse(run.began) - 2000 : 0, now = run ? steps.filter((s) => Date.parse(s.from) >= began) : []
  const head = run ? `Running check ${Math.min(run.at + 1, run.commands.length)} of ${run.commands.length}` : bad ? `${bad} of ${count(current.length, 'check')} failed`
    : current.length === 1 ? `${checkName[current[0].kind]} passed` : current.length ? `${earlier ? '' : 'All '}${current.length} checks passed` : 'Checks'
  const old = !run && earlier > 0, why = notNow(task)
  const failed = current.filter((c) => !c.ok), fixable = failed.length > 0 && !run && !busy(task) && task.state !== 'merging' && task.state !== 'merged' && !task.deleted
  const [fixing, fixOnce] = useOnce(), fix = () => fixOnce(async () => {
    const text = `${failed.length === 1 ? 'This check fails' : 'These checks fail'} on the newest changes:\n${failed.map((c) => `- ${checkName[c.kind]}: \`${c.command.replace(/`/g, "'")}\`${c.code !== null ? `, exit code ${c.code}` : ''}`).join('\n')}\n\nFind out why and fix it, then run ${failed.length === 1 ? 'it' : 'them'} again.`
    const r = await sendOnce({ task: task.id, text, files: [], when: 'after_step' })
    if (r) { say(`Sent to ${agentName(task.agent)}`); go({ at: 'chat', task: task.id }) }
  })
  return <div className={cx('checks', run && 'running')}>
    <button type="button" className="nav quiet" aria-expanded={open} onClick={() => setOpen(!open)}><Icon n="chevron-right" className="tw" /><span title={head}>{head}</span>
      {old && <small title="These checks ran before the last change">{earlier} earlier</small>}{run ? <Mark s="work" /> : list.length > 0 && <Mark s={bad ? 'fail' : old ? 'idle' : 'ready'} />}</button>
    {open && <>
      {run ? <ul aria-label="Your checks, running" className="own-run">{run.commands.map((c, i) => <Running key={i} task={task} command={c} kind={now[i]?.check?.kind ?? mine.find((x) => x.command === c)?.kind} s={now[i]} state={i < run.at ? 'done' : i === run.at ? 'run' : 'wait'} />)}</ul>
        : mine.length > 0 && <ul aria-label="Your checks">{mine.map((c, i) => <Result key={i} task={task} c={list.find((x) => x.by === 'user' && x.command === c.command) ?? null} kind={c.kind} command={c.command} s={steps} />)}</ul>}
      {!run && l?.saved && <div className="own-acts">
        {mine.length > 0 && <p className="own-note">Runs the task’s changed code on this computer.</p>}
        {mine.length > 0 && <B icon="play" off={!!why} title={why ?? undefined} onClick={() => runChecks(task)}>Run checks</B>}
        <B k="gho" icon="pencil" onClick={() => openChecks(task.project)}>{mine.length ? 'Edit' : 'Add checks'}</B></div>}
      {run && <div className="own-acts"><p className="own-note">Merge waits until they are done.</p><B icon="pause" onClick={() => stopChecks(task)}>Stop</B></div>}
      {agent.length > 0 && <ul aria-label={`Checks ${agentName(task.agent)} ran`} className="agent-run">{agent.map((c) => <Result key={c.kind + c.step} task={task} c={c} kind={c.kind} command={c.command} s={steps} by={agentName(task.agent)} />)}</ul>}
    </>}
    {/* What failed goes back to the agent as one message, with each command and its exit code. You see it in the chat. */}
    {fixable && <div className="own-acts own-fix"><B icon="undo-2" off={fixing} onClick={fix}>Ask {agentName(task.agent)} to fix {bad === 1 ? 'it' : 'them'}</B></div>}
    {/* The first time, the offer stands outside the fold: your own checks don't exist until you set them up. */}
    {!run && l && !l.saved && (() => { const why = list.length ? 'Add your own commands, such as your tests, to run on this task’s code when you click.' : 'Choose commands, such as your tests, to run on this task’s code when you click.'; return <div className="own-first"><p>{why}</p><B icon="list-checks" title={why} onClick={() => openChecks(task.project)}>Set up checks</B></div> })()}
  </div>
}
/// One of your checks with its last result, or one the agent ran. The output opens under it, as the engine sent it.
function Result({ task, c, kind, command, s, by }: { task: Task; c: Check | null; kind: CheckKind; command: string; s: StepItem[]; by?: string }) {
  const step = c && s.find((x) => x.id === c.step), [open, setOpen] = useState(false)
  const has = !!step && (!!step.output || !!step.check?.ended), mark = !c ? null : c.edited_after ? 'idle' : c.ok ? 'ready' : 'fail'
  const note = !c ? 'not run yet' : c.edited_after ? `${c.ok ? 'passed' : 'failed'} before the last change` : took(c.ms)
  const tip = `${shown(command)}${c && c.code !== null && !c.ok ? `\nExit code ${c.code}` : ''}${c?.edited_after ? '\nA file changed after it ran' : ''}${has ? '' : c ? '\nOpens the chat' : ''}`
  return <li className={cx(!c && 'never')}>
    <button type="button" className="chk" aria-expanded={has ? open : undefined} title={tip} onClick={() => (has ? setOpen(!open) : c && go({ at: 'chat', task: task.id }))}>
      {mark ? <Mark s={mark} /> : <i className="own-dot" />}<b>{checkName[kind]}</b><code>{shown(command)}</code><small>{by && <i className="by">{by} · </i>}{note}</small></button>
    {open && step && <Out s={step} chat={task.chat} />}
  </li>
}
function Running({ task, command, kind, s, state }: { task: Task; command: string; kind?: CheckKind; s?: StepItem; state: 'done' | 'run' | 'wait' }) {
  const [open, setOpen] = useState(false), has = !!s && (!!s.output || !!s.check?.ended), ok = s?.state === 'ok'
  return <li className={state}>
    <button type="button" className="chk" aria-expanded={has ? open : undefined} title={shown(command)} onClick={() => (has ? setOpen(!open) : go({ at: 'chat', task: task.id }))}>
      {state === 'run' ? <Mark s="work" /> : state === 'wait' || !s ? <i className="own-dot" /> : <Mark s={ok ? 'ready' : 'fail'} />}<b>{kind ? checkName[kind] : 'Check'}</b><code>{shown(command)}</code>
      <small>{state === 'run' ? s ? <Timer from={s.from} /> : 'starting' : state === 'wait' ? 'waits' : s ? `${ok ? 'passed' : 'failed'}, ${took(s.ms)}` : ''}</small></button>
    {open && s && <Out s={s} chat={task.chat} />}
  </li>
}
/// The output of one check, folded under it. As much as the engine sent; all of it on request.
function Out({ s, chat }: { s: StepItem; chat: Id }) {
  const [full, setFull] = useState<string | null>(null), [wait, setWait] = useState(false)
  const all = async () => { if (!s.full) return; setWait(true); const r = await ask({ cmd: 'chat.output', args: { chat, full: s.full } }).catch(() => null); setWait(false); if (r?.is === 'text') setFull(r.text) }
  return <div className={cx('out own-out', s.state === 'run' && 'live')}>
    {(full ?? s.output) && <pre><Linked text={full ?? s.output} /></pre>}
    {s.check?.ended && <div className="out-e"><Mark s="fail" z={12} />{s.check.ended}</div>}
    {s.full && !full && <button type="button" className="more" disabled={wait} onClick={() => void all()}>Show all of it</button>}
  </div>
}
