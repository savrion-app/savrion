import { lazy, Suspense, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { opens } from './md'
import { piece } from './part'
import { ask, busy, pushed, sFiles, useSignal } from './store'
import type { FileChange, Problem, Question, Task } from './types'
import { act, medium, openTab, panelWidth, tabs, useCol } from './ui'

/// The changed files of a task, read again when its lines change. `from` is a snapshot: only what changed after it.
/// `state` names exactly this list. A merge says which list you saw, so that nothing goes in that you didn't see.
type Files = { files: FileChange[] | null; state: string | null; problem: Problem | null }
export function useFiles(task: Task, from: string | null = null): Files & { again: () => void } {
  const id = `${task.id} ${from}`, [n, setN] = useState(0), [r, setR] = useState<Files & { id: string }>({ id, files: null, state: null, problem: null }), again = useRef(() => setN((x) => x + 1)).current
  useSignal(sFiles); const push = pushed.get(task.id)
  // The engine's own count from the start is the list itself. A list from a snapshot is read again.
  const stamp = `${id} ${task.lines.files} ${task.lines.added} ${task.lines.removed} ${task.state} ${n} ${from === null ? '' : push?.n ?? 0}`
  useEffect(() => { if (push && from === null) setR({ id, files: push.files, state: push.state, problem: null }) }, [push?.n, id])
  useEffect(() => {
    let on = true
    const t = setTimeout(() => ask({ cmd: 'task.files', args: { task: task.id, from } }).then((a) => { if (on && a.is === 'files') setR({ id, files: a.files, state: a.state, problem: null }) }, (p: Problem) => { if (on) setR((x) => (x.id === id ? { ...x, problem: p } : { id, files: null, state: null, problem: p })) }), busy(task) ? 250 : 0)
    return () => { on = false; clearTimeout(t) }
  }, [stamp])
  return { ...(r.id === id ? r : { files: null, state: null, problem: null }), again }
}
/// Most things are there at once. Only what takes longer than 0.3 seconds gets grey lines in its place, so that nothing flashes.
export function Ghost({ n = 4 }: { n?: number }) {
  const [on, setOn] = useState(false)
  useEffect(() => { const t = setTimeout(() => setOn(true), 300); return () => clearTimeout(t) }, [])
  return on ? <div className="ghost" role="img" aria-label="Loading">{Array.from({ length: n }, (_, i) => <i key={i} style={{ width: [72, 88, 54, 80, 38, 66][i % 6] + '%' }} />)}</div> : null
}

/// A changed file that was named in the chat, and the line.
export type Opened = { path: string; line?: number; n: number }
/// Opens the files that the text of the open chat names, in the panel next to it: what changed in it, or else the file itself.
export function useOpened(task: Task): Opened | null {
  const [open, setOpen] = useState<Opened | null>(null), now = useRef(task), { on } = useCol(); now.current = task
  useLayoutEffect(() => {
    if (!on) return
    let last = 0
    const change = (o: Opened) => { setOpen(o); openTab('changes', false) }
    act.change = (path) => change({ path, n: (last = performance.now()) })
    opens.at = () => now.current
    opens.file = (named, line) => { const n = (last = performance.now()); void import('./changes').then((m) => m.openNamed(now.current, named, line, n, () => n === last, change)) }
    return () => { last = 0; opens.file = null; opens.at = () => null; act.change = undefined }
  }, [on])
  return open
}

/// The panel itself stands in panelview.tsx. Its place is there before it, so that the chat doesn't become narrower when it comes.
export const Panel = piece(() => import('./panelview').then((m) => m.Panel), ({ task }) => (!medium() && (task.lines.files > 0 || tabs.of.has(task.id)) ? <aside className="panel" style={{ width: panelWidth() }} /> : null))

/// What an agent wants to do, in plain words. It stands in details.tsx, which is only read when you ask for it.
const More = lazy(() => import('./details'))
export const Details = (p: { task: Task; q: Question; close: () => void }) => <Suspense fallback={null}><More {...p} /></Suspense>
