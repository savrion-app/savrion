import { lazy, Suspense, useState } from 'react'
import { B, count, cx, Icon } from './kit/kit'
import { Pm } from './kit/more'
import { useFiles } from './panel'
import { shownName } from './shown'
import { ask, busy, chatOf, sAny, useSignal, world } from './store'
import type { Problem, Task } from './types'
import { openTab, say } from './ui'
import { moving, openCommit, undoWork } from './works'

/// What a chat shows of a task without a copy: the line under its last answer, and its place next to the title. Read right after
/// the start, because the first screen has no chat yet.

const Made = lazy(() => import('./folder').then((m) => ({ default: m.MadeHere })))
/// Under the last answer of a task without a copy. It isn't a question: the work is there already.
export function DoneLine({ task, commit, last }: { task: Task; commit: string | null; last: boolean }) {
  const chat = chatOf(task), { files } = useFiles(task, commit), n = files?.length ?? 0, l = (files ?? []).reduce((s, f) => [s[0] + f.added, s[1] + f.removed], [0, 0])
  useSignal(chat.signal)
  if (!n) return null
  // Committed, or taken back, after this answer: then that isn't offered again.
  const now = chat.events.findLastIndex((e) => e.type === 'turn.done'), after = chat.events.slice(now), gone = after.some((e) => e.type === 'commit.done'), git = world.projects.get(task.project)?.base
  return <>
    {last && task.works === 'alone' && <Suspense fallback={null}><Made task={task} files={files!} /></Suspense>}
    <div className="done-l"><button type="button" className="done-n" onClick={() => openTab('changes')}><Icon n="file-diff" z={14} /><span>{task.works === 'alone' ? count(n, 'file') : `${count(n, 'file')} changed`}</span>{task.works !== 'alone' && <Pm a={l[0]} d={l[1]} />}</button>
      {commit && <B k="gho" h={26} icon="undo-2" title="Puts back what this message changed" onClick={() => undoWork(task, commit)}>Undo</B>}
      {last && git && !gone && <B k="gho" h={26} icon="git-branch" title="Keeps this as one step in Git, if you like" onClick={() => openCommit(task)}>Commit</B>}</div></>
}

const works = (t?: Task) => !!t && !t.deleted && (busy(t) || t.state === 'question')
/// Another task was working in this folder already. Only said, above the box, as long as both work. Nothing waits for it.
export function Beside({ task }: { task: Task }) {
  useSignal(sAny)
  const other = task.works === 'folder' && works(task) ? task.beside?.map((id) => world.tasks.get(id)).find((t) => works(t) && t!.works === 'folder' && t!.project === task.project) : undefined, on = moving.has(task.id)
  if (!on && !other) return null
  return <div className="where-o beside" role="status">{on ? <small>Getting its own copy ready. It goes on by itself</small> : <><small title={other!.title}><b dir="auto">{other!.title}</b> works in this folder too</small><B k="gho" h={26} onClick={() => void ownCopy(task.id)}>Use its own copy</B></>}</div>
}
/// A task can only move while it stands still. So it stops, moves with what it has changed, and goes on, also when the move failed.
async function ownCopy(id: string) {
  if (moving.has(id)) return
  moving.add(id); sAny.fire()
  const now = () => world.tasks.get(id), t = now()!, ran = works(t)
  try {
    if (ran) {
      await ask({ cmd: 'task.stop', args: { task: id } })
      for (let i = 0; i < 300 && works(now()); i++) await new Promise((r) => setTimeout(r, 100))
    }
    await ask({ cmd: 'task.place', args: { task: id, project: t.project, works: 'copy', bring: true } })
    say('This task now has its own copy', { as: 'place:' + id })
  } catch (e) { say((e as Problem).text ?? 'It couldn’t get its own copy. It goes on in the folder', { bad: true }) }
  try { if (ran && now()?.state === 'stopped') await ask({ cmd: 'task.continue', args: { task: id } }) } catch (e) { say((e as Problem).text ?? 'Press Continue to go on', { bad: true }) }
  moving.delete(id); sAny.fire()
}

const Where = lazy(() => import('./folder').then((m) => ({ default: m.WhereMenu })))
/// Next to the title: the folder a task works in, or the way to give a chat one.
export function Place({ task }: { task: Task }) {
  const [on, setOn] = useState(false), p = world.projects.get(task.project), name = shownName(p?.name ?? '')
  return <span className="drop down place">{p ? <button type="button" className={cx('place-b', on && 'on')} title={shownName(p.folder)} aria-label={`Folder: ${name}`} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}><span className="place-n">{name}</span><Icon n="chevron-down" z={11} /></button>
    : <B k="gho" h={26} icon="folder" data-folder aria-label="Add a folder" title="Give this chat a folder to work in" aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}><span className="place-t">Add a folder</span></B>}
    {on && <Suspense fallback={null}><Where task={task} close={() => setOn(false)} /></Suspense>}</span>
}
