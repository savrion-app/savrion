/// What stands in the Changes part of the panel: the files that changed, with their lines, and the goal of a plan.
import { Suspense, useEffect, useRef, useState } from 'react'
import { Diff, flowOf, Lines } from './diff'
import { Ghost, type Opened } from './panel'
import { count, fileIcon, Icon, Mark, Pm } from './kit/kit'
import { checkName, Path } from './row-tools'
import { shown, shownName } from './shown'
import { ask } from './store'
import { part } from './part'
import { direct } from './works'
import type { FileChange, PlanParts, Problem, Task } from './types'
import { calm, go, openTab, say, scale, showFile } from './ui'
import './changes.css'

/// Read-only hint above the diff. Review still owns the commands and their output.
export function CheckSummary({ task }: { task: Task }) {
  const checks = task.checks ?? [], run = task.running_checks
  const current = checks.filter(c => !c.edited_after), failed = current.filter(c => !c.ok).length
  const earlier = checks.length - current.length
  const state = run ? 'work' : failed ? 'fail' : current.length ? 'ready' : 'idle'
  const label = run ? `Running check ${Math.min(run.at + 1, run.commands.length)} of ${run.commands.length}`
    : !current.length ? `${count(earlier, 'check')} before the last change`
    : failed ? `${failed} of ${count(current.length, 'check')} failed`
    : current.length === 1 ? `${checkName[current[0].kind]} passed` : `${current.length} checks passed`
  return <button type="button" className="nav change-checks" data-state={state} title="See checks in Review" onClick={() => go({ at: 'review', task: task.id })}>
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
  // A change shows more than the file itself, so that comes first. But not when the line stands in another part of the file.
  if (f && (!line || noDiff(f) || (await readDiff(task, f, null).then((d) => d.find(line) >= 0, () => true)))) return show({ path, line, n })
  if (fileIcon(path) === 'image') return whole()
  await ask({ cmd: 'task.read', args: { task: task.id, path } }).then(whole, (x: Problem) => say(same.length > 1 ? `${count(same.length, 'file')} are called ${shownName(p)}` : x.text))
}

/// That many lines of a file that opened by itself.
const PEEK = 14
// For a task in your own folder, or without one.
const FileUndo = part(() => import('./folder').then((m) => m.FileUndo)), FileWords = part(() => import('./folder').then((m) => m.FileWords))
export function File({ task, f, open, peek }: { task: Task; f: FileChange; open: Opened | null; peek: boolean }) {
  // Null: not chosen by you yet.
  const [mine, setOn] = useState<boolean | null>(open ? true : null), on = mine ?? peek, [all, setAll] = useState(false), { d, problem } = useDiff(task, f, on), el = useRef<HTMLDivElement>(null), done = useRef(0)
  useEffect(() => { if (open) setOn(true) }, [open])
  const none = noDiff(f), i = d && open?.line ? d.find(open.line) : -1
  // Waits for the diff, so that it can go to the line.
  useEffect(() => {
    if (!open || done.current === open.n || !on || (!none && !problem && !d)) return
    done.current = open.n
    const lines = el.current!.querySelector<HTMLElement>('.lines')
    if (i >= 0 && lines) toLine(lines, flowOf(d!, 20 * scale(), 28 * scale()).pos[i]); else el.current!.scrollIntoView({ block: 'nearest' })
  })
  const short = d && mine === null && !all, from = short ? Math.max(0, d.sign.findIndex((s) => s === '+' || s === '-') - 1) : 0, to = d ? (short ? Math.min(d.length, from + PEEK) : d.length) : 0
  const more = short ? d.sign.slice(to).filter((s) => s === '+' || s === '-').length : 0
  return (
    <div ref={el} className="file">
      <button type="button" className="file-h" aria-expanded={on} onClick={() => setOn(!on)} data-path={f.path}><Icon n="chevron-right" z={13} className="tw" /><Icon n={fileIcon(f.path)} z={14} /><Path p={f.path} />
        {f.state !== 'changed' && <small>{f.state === 'added' ? 'new' : f.state === 'removed' ? 'deleted' : 'renamed'}</small>}<Pm a={f.added} d={f.removed} /></button>{direct(task) && <><Suspense fallback={null}><FileUndo task={task} f={f} /><FileWords task={task} f={f} /></Suspense></>}
      {on && (none || problem ? <p className="file-n">{none ?? problem!.text}</p> : d ? <div className="file-d" tabIndex={0} data-path={f.path}><Lines d={d} from={from} to={to} mark={i >= 0 ? { a: i, b: i } : null} />{more > 0 && <button type="button" className="more rest" onClick={() => setAll(true)}>{count(more, 'more changed line')}</button>}</div> : <Ghost n={Math.min(8, f.added + f.removed)} />)}
    </div>
  )
}
/// Puts a line a third below the top of what scrolls around it.
function toLine(lines: HTMLElement, y: number) { const b = lines.closest('.scroll')!; b.scrollTo({ top: b.scrollTop + lines.getBoundingClientRect().top - b.getBoundingClientRect().top + y - b.clientHeight * 0.3, behavior: calm() ? 'auto' : 'smooth' }) }

const doneLines = (s: string | null) => (s ?? '').split('\n').map((x) => x.replace(/^\s*(?:[-*+]|\d+[.)])?\s*(?:\[[ xX]\]\s*)?/, '').trim()).filter(Boolean)
/// `code` as code and **bold** as bold, like the plan's own steps. Nothing else of Markdown.
const inline = (t: string) => t.split(/(`[^`]+`|\*\*[^*]+\*\*)/).map((x, i) => x.startsWith('`') && x.length > 2 && x.endsWith('`') ? <code key={i}>{shown(x.slice(1, -1))}</code> : x.startsWith('**') && x.endsWith('**') && x.length > 4 ? <b key={i}>{shown(x.slice(2, -2))}</b> : shown(x))
export function Goal({ p }: { p: PlanParts }) {
  const done = doneLines(p.done_when), n = p.will_change.length
  return <div className="goal">
    {done.length > 0 && <section aria-label="Done when"><h3>Done when</h3><ul>{done.map((d, i) => <li key={i}><i className="goal-o" aria-hidden /><span dir="auto">{inline(d)}</span></li>)}</ul></section>}
    {n > 0 && <section aria-label="Will change"><h3>Will change<small>{count(n, 'file')}</small></h3><ul>{p.will_change.map((f) => <li key={f}><Icon n={fileIcon(f)} z={14} /><Path p={f} /></li>)}</ul></section>}
  </div>
}
