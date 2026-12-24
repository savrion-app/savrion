/// What stands in the Changes part of the panel: the files that changed, with their lines, and the goal of a plan.
import { Suspense, useEffect, useMemo, useRef, useState } from 'react'
import { Diff, flowOf, Lines } from './diff'
import { Ghost, type Opened } from './panel'
import { count, cx, Icon, Mark } from './kit/kit'
import { fileIcon, Pm } from './kit/more'
import { checkName, Path } from './row-tools'
import { Linked } from './linked'
import { shown, shownName } from './shown'
import { agentName, ask, chatOf, useSignal, useWorld, world } from './store'
import { part } from './part'
import { baseOf, direct } from './works'
import type { FileChange, PlanParts, Problem, Task } from './types'
import { calm, go, openTab, openTask, say, scale, showFile } from './ui'
import { behindLine, mergeLine } from './stands'
import './changes.css'

/// Read-only hint above the diff. The page with the changes still owns the commands and their output.
export function CheckSummary({ task }: { task: Task }) {
  const checks = task.checks ?? [], run = task.running_checks
  const current = checks.filter(c => !c.edited_after), failed = current.filter(c => !c.ok).length
  const earlier = checks.length - current.length
  const state = run ? 'work' : failed ? 'fail' : current.length ? 'ready' : 'idle'
  const label = run ? `Running check ${Math.min(run.at + 1, run.commands.length)} of ${run.commands.length}`
    : !current.length ? `${count(earlier, 'check')} before the last change`
    : failed ? `${failed} of ${count(current.length, 'check')} failed`
    : current.length === 1 ? `${checkName[current[0].kind]} passed` : `${current.length} checks passed`
  return <button type="button" className="nav change-checks" data-state={state} title="See the checks beside the changes" onClick={() => go({ at: 'review', task: task.id })}>
    {state === 'idle' ? <Icon n="list-checks" /> : <Mark s={state} />}
    <span>{label}</span>
    {!run && !!current.length && earlier > 0 && <small title="These checks ran before the last change">{earlier} earlier</small>}
    <Icon n="chevron-right" z={14} />
  </button>
}

export const readDiff = async (task: Task, f: FileChange, from: string | null) => { const a = await ask({ cmd: 'task.diff', args: { task: task.id, file: f.path, from } }); return new Diff(a.is === 'text' ? a.text : '', f.path) }
/// One diff. Is read when it's opened, and again when the file changed.
export function useDiff(task: Task, f: FileChange, on: boolean, from: string | null = null, state: string | null = null): { d: Diff | null; problem: Problem | null } {
  const [r, setR] = useState<{ d: Diff | null; problem: Problem | null }>({ d: null, problem: null })
  useEffect(() => {
    if (!on || f.binary) return
    let live = true
    readDiff(task, f, from).then((d) => { if (live) setR({ d, problem: null }) }, (p: Problem) => { if (live) setR({ d: null, problem: p }) })
    return () => { live = false }
  }, [task.id, f.path, f.added, f.removed, on, from, state])
  return r
}
export const noDiff = (f: FileChange) => f.path.endsWith('/') ? 'So many files changed in this folder that they aren’t shown one by one.' : f.binary ? 'This file isn’t text, so its lines can’t be shown.' : f.state === 'renamed' && !f.added && !f.removed ? `Was called ${shownName(f.from ?? '')}. Nothing else changed.` : null
/// Opens a file that the chat names: what changed in it, or else the file itself. `still`: nothing else was opened in the meantime.
export async function openNamed(task: Task, named: string, line: number | undefined, n: number, still: () => boolean, change: (o: Opened) => void) {
  const files = await ask({ cmd: 'task.files', args: { task: task.id, from: null } }).then((a) => (a.is === 'files' ? a.files : []), () => [])
  const p = named.replace(/\\/g, '/').replace(/^\.\//, ''), same = files.filter((f) => f.path === p || f.path.endsWith('/' + p)), f = same.find((x) => x.path === p) ?? (same.length === 1 ? same[0] : undefined), path = f?.path ?? p
  const show = (o: Opened) => { if (still()) change(o) }, whole = () => { if (still()) { showFile(task.id, path, line); openTab('files', false) } }
  // A drawing is text too, but it's there to be looked at.
  if (/\.svg$/i.test(path) && !line && f?.state !== 'removed') return whole()
  // A change shows more than the file itself, so that comes first. But not when the line stands in another part of the file.
  if (f && (!line || noDiff(f) || (await readDiff(task, f, null).then((d) => d.find(line) >= 0, () => true)))) return show({ path, line, n })
  if (fileIcon(path) === 'image') return whole()
  await ask({ cmd: 'task.read', args: { task: task.id, path } }).then(whole, (x: Problem) => say(same.length > 1 ? `${count(same.length, 'file')} are called ${shownName(p)}` : x.text, { bad: true }))
}

/// That many lines of a file that opened by itself.
// For a task in your own folder, or without one.
const FileUndo = part(() => import('./folder').then((m) => m.FileUndo)), FileWords = part(() => import('./folder').then((m) => m.FileWords))
/// Closed until you open it: the list says what changed, the lines are one click away.
export function File({ task, f, open }: { task: Task; f: FileChange; open: Opened | null }) {
  const [on, setOn] = useState(!!open), { d, problem } = useDiff(task, f, on), el = useRef<HTMLDivElement>(null), done = useRef(0)
  useEffect(() => { if (open) setOn(true) }, [open])
  const none = noDiff(f), i = d && open?.line ? d.find(open.line) : -1
  // Waits for the diff, so that it can go to the line.
  useEffect(() => {
    if (!open || done.current === open.n || !on || (!none && !problem && !d)) return
    done.current = open.n
    const lines = el.current!.querySelector<HTMLElement>('.lines')
    if (i >= 0 && lines) toLine(lines, flowOf(d!, 20 * scale(), 28 * scale()).pos[i]); else el.current!.scrollIntoView({ block: 'nearest' })
  })
  return (
    <div ref={el} className="file">
      <button type="button" className="file-h" aria-expanded={on} onClick={() => setOn(!on)} data-path={f.path}><Icon n="chevron-right" z={16} className="tw" /><Icon n={fileIcon(f.path)} z={16} /><Path p={f.path} />
        {f.state !== 'changed' && <small>{f.state === 'added' ? 'new' : f.state === 'removed' ? 'deleted' : 'renamed'}</small>}<Pm a={f.added} d={f.removed} /></button>{direct(task) && <><Suspense fallback={null}><FileUndo task={task} f={f} /><FileWords task={task} f={f} /></Suspense></>}
      {on && (none || problem ? <p className="file-n">{none ?? problem!.text}</p> : d ? <div className="file-d" tabIndex={0} data-path={f.path}><Lines d={d} from={0} to={d.length} mark={i >= 0 ? { a: i, b: i } : null} /></div> : <Ghost n={Math.min(8, f.added + f.removed)} />)}
    </div>
  )
}
/// Puts a line a third below the top of what scrolls around it.
function toLine(lines: HTMLElement, y: number) { const b = lines.closest('.scroll')!; b.scrollTo({ top: b.scrollTop + lines.getBoundingClientRect().top - b.getBoundingClientRect().top + y - b.clientHeight * 0.3, behavior: calm() ? 'auto' : 'smooth' }) }

const doneLines = (s: string | null) => (s ?? '').split('\n').map((x) => x.replace(/^\s*(?:[-*+]|\d+[.)])?\s*(?:\[[ xX]\]\s*)?/, '').trim()).filter(Boolean)
/// `code` as code and **bold** as bold, like the plan's own steps. Nothing else of Markdown.
const inline = (t: string) => t.split(/(`[^`]+`|\*\*[^*]+\*\*)/).map((x, i) => x.startsWith('`') && x.length > 2 && x.endsWith('`') ? <code key={i}>{shown(x.slice(1, -1))}</code> : x.startsWith('**') && x.endsWith('**') && x.length > 4 ? <b key={i}>{shown(x.slice(2, -2))}</b> : <Linked key={i} text={shown(x)} />)
export function Goal({ p }: { p: PlanParts }) {
  const done = doneLines(p.done_when), n = p.will_change.length
  return <div className="goal">
    {done.length > 0 && <section aria-label="Done when"><h3>Done when</h3><ul>{done.map((d, i) => <li key={i}><i className="goal-o" aria-hidden /><span dir="auto">{inline(d)}</span></li>)}</ul></section>}
    {n > 0 && <section aria-label="Will change"><h3>Will change<small>{count(n, 'file')}</small></h3><ul>{p.will_change.map((f) => <li key={f}><Icon n={fileIcon(f)} z={16} /><Path p={f} /></li>)}</ul></section>}
  </div>
}

/// The user's own choice, open or shut, for each task. Until then it's open when nothing has changed yet, so the panel isn't empty.
const dwOpen = new Map<string, boolean>()
/// "Done when" of the plan the agent began with, and its own list of steps. Which of the points are met isn't known: the engine
/// doesn't say it yet, so they have no tick. How far the work is comes from the steps.
export function DoneWhen({ task, files }: { task: Task; files: boolean }) {
  const chat = chatOf(task); useSignal(chat.signal)
  const [, again] = useState(0), ev = chat.events
  // Only looked through again when events came, not on every word that streams in.
  const q = useMemo(() => ev.findLast((e) => e.type === 'question.asked' && e.data.question.kind === 'plan' && !!e.data.question.plan?.done_when?.trim()), [ev, ev.length])
  const goals = q?.type === 'question.asked' ? doneLines(q.data.question.plan!.done_when) : [], steps = chat.rows.todo.length > 1 ? chat.rows.todo : [], n = steps.filter((x) => x.state === 'done').length
  if (!goals.length && !steps.length) return null
  const open = dwOpen.get(task.id) ?? !files, name = goals.length ? 'Done when' : 'Steps'
  return <section className={cx('dw', open && 'on')} aria-label={name}>
    <button type="button" className="dw-h" aria-expanded={open} onClick={() => { dwOpen.set(task.id, !open); again((x) => x + 1) }}><Icon n="chevron-right" z={16} className="tw" /><b>{name}</b>
      {steps.length > 0 ? <><span className="dw-bar" role="img" aria-label={`${n} of ${count(steps.length, 'step')} done`}>{steps.map((x, i) => <i key={i} className={x.state} />)}</span><small title={goals.length ? `How far ${agentName(task.agent)}’s own steps are. Which points are met isn’t known yet` : undefined}>{n} of {goals.length ? count(steps.length, 'step') : steps.length}</small></> : <small className="dw-n">{count(goals.length, 'point')}</small>}</button>
    {open && <div className="dw-b">
      {goals.length > 0 && <ul className="dw-g" aria-label="Done when">{goals.map((d, i) => <li key={i}><i className="goal-o" aria-hidden /><span dir="auto">{inline(d)}</span></li>)}</ul>}
      {steps.length > 0 && <>{goals.length > 0 && <h4>Steps of {agentName(task.agent)}</h4>}<ol className="dw-s" aria-label={`Steps of ${agentName(task.agent)}`}>{steps.map((x, i) => <li key={i} className={x.state}>{x.state === 'done' ? <Icon n="check" z={13} /> : x.state === 'doing' ? <Mark s="work" z={13} /> : <i aria-hidden />}<span dir="auto">{inline(x.text)}</span></li>)}</ol></>}
    </div>}
  </section>
}

/// At the top of the changes of a copy: how far it is behind the branch it goes into, whether it merges, and whether it fits with
/// the other tasks. Only what the engine knows (see `stands.ts`): other tasks are compared after every turn and every 30 seconds.
export function Fits({ task, state }: { task: Task; state: string | null }) {
  useWorld()
  const pair = world.clashes?.find((c) => c.tasks.includes(task.id)), other = pair && world.tasks.get(pair.tasks.find((x) => x !== task.id) ?? '')
  const base = baseOf(task), g = task.github, pull = g?.pull && !g.merged ? g.pull : null
  const lines = [behindLine(task, base), mergeLine(task, base, agentName(task.agent))].filter((x) => x !== null)
  // One fact at rest: a warning if there is one, else the first. The pull request shows too, because you can open it. The others stay for screen readers, and all are in the tooltip.
  const warn = lines.findIndex((x) => x.tone === 'warn'), lead = warn >= 0 ? warn : other ? lines.length : 0, rest = (i: number) => (i === lead ? undefined : 'rest')
  const all = [...lines.map((x) => x.text + (x.see ? '. See how' : '')), other ? `Clashes with ${shown(other.title)}` : 'No clash with your other tasks', ...(pull !== null ? [`Pull request #${pull}`] : [])]
  // The fact you see explains itself in its tooltip, and lists the others under it.
  const tip = (i: number, own: string | undefined) => (i === lead ? [own, ...all.filter((_, k) => k !== i)].filter(Boolean).join('\n') : own)
  return <ul className="fits" aria-label="Does it fit" title={all.join('\n')}>
    {lines.map((x, i) => <li key={x.icon + x.text} className={cx(x.tone, rest(i))} title={tip(i, x.title)}>{x.tone === 'warn' && <Mark s="warn" z={14} />}<span>{x.text}{x.see && <>. <button type="button" onClick={() => go({ at: 'chat', task: task.id })}>See how</button></>}</span></li>)}
    {other ? <li className={cx('warn', rest(lines.length))} title={tip(lines.length, undefined)}><Mark s="warn" z={14} /><span>Clashes with <button type="button" title={other.title} onClick={() => openTask(other)}><bdi>{shown(other.title)}</bdi></button></span></li>
      : <li className="ok rest" title="Checked after every turn and every 30 seconds"><span>No clash with your other tasks</span></li>}
    {pull !== null && <li><span><button type="button" onClick={() => go({ at: 'pull', project: task.project, number: pull })}>Pull request #{pull}</button>{state && (g!.state === state ? ' has everything' : ', with newer changes to push')}</span></li>}
  </ul>
}
