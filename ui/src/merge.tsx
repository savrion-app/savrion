import { appShortcut, shortcutLabel } from './command'
import { useEffect, useLayoutEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { piece } from './part'
import { tell, undoMerge, useLeft, useOnce } from './ask'
import { B, count, cx, Icon, Mark } from './kit/kit'
import { Pm, Ring } from './kit/more'
import { hold, late as rested } from './nav-more'
import { useFiles } from './panel'
import { agentName, ask, chatOf, useSignal, world } from './store'
import { clashing } from './tasks'
import { intoOf, mergeNow } from './tasks-more'
import { keyOf } from './theme'
import type { Problem, Task } from './types'
import { act, go, layerOpen, looked, medium, say, speak, tight, useCol } from './ui'

/// The 10 seconds, the checks and the merge itself, in one line. Only steps that really happen are shown: deploys and tests on
/// main come in when the engine reports them.
/// `chat`: next to the message box, where a plain Z is a letter.
export function MergeLine({ task, chat }: { task: Task; chat?: boolean }) {
  const m = task.merge, left = useLeft(m?.until), s = Math.ceil(left / 1000), done = task.state === 'merged', counting = !done && !!m && !m.started && s > 0
  const phase = done ? 3 : counting ? 0 : m && !m.started ? 1 : 2, into = m?.into ?? intoOf(task)
  useEffect(() => { if (!done) speak(m ? `Merging into ${m.into} in 10 seconds. Press ${chat ? shortcutLabel('Ctrl Z') : 'Z'} to undo` : 'Merging') }, [])
  const steps = [['Checks', 1], [`Merge into ${into}`, 2]] as const
  // Undo and Merge now come where Merge was, and after Undo the buttons of before come back there. A second press is not meant for them.
  useLayoutEffect(() => () => { if (world.tasks.get(task.id)?.state === 'ready') hold() }, [])
  return <div className={cx('merging', done && 'done')}>
    {done ? <Mark s="merged" z={22} /> : counting ? <span className="mring" role="timer"><Ring p={(left / 10000) * 100} z={30} w={2.4}>{s}</Ring></span> : <Mark s="work" z={22} />}
    <span><b>{done ? `Merged into ${into}` : counting ? `Merging in ${s} ${s === 1 ? 'second' : 'seconds'}` : mergeNow(task)}</b><small>{done ? (task.lines.files ? `${count(task.lines.files, 'changed file')} ${task.lines.files === 1 ? 'is' : 'are'} in ${into} now` : null) : counting ? 'Nothing is merged yet' : 'This can’t be undone here anymore'}</small></span>
    <ol className="msteps" aria-label="Steps of the merge">{steps.map(([t, at]) => <li key={at} className={phase > at ? 'ok' : phase === at ? 'run' : undefined}><i>{phase > at ? <Icon n="check" z={10} /> : null}</i>{t}</li>)}</ol>
    {counting && <span className="macts"><B k="pri" icon="undo-2" keys={chat ? 'Ctrl Z' : keyOf('undo-merge')} onClick={rested(() => undoMerge(task))}>Undo</B><B k="gho" onClick={rested(() => void tell({ cmd: 'task.merge.now', args: { task: task.id } }))}>Merge now</B></span>}
  </div>
}

const MergeName = piece(() => import('./folder').then((m) => m.MergeName))
/// Git may ask for the author during the merge checks. Keep the exact file list the user approved.
/// `named`: the engine asked for a Git name first. The window for it opens, and the merge waits for it, not for the press.
export function useMerge(task: Task, failed: (p: Problem) => void, done?: () => void, named?: () => void) {
  const [seen, setSeen] = useState<string | null>(null), needsName = task.problem?.kind === 'git_name'
  const send = (state: string) => ask({ cmd: 'task.merge', args: { task: task.id, seen: state, message: null } }).then(done, (p: Problem) => {
    if (p.kind === 'git_name') { setSeen(state); named?.() }
    else failed(p)
  })
  const merge = (state: string) => needsName ? setSeen(state) : send(state)
  const dialog = seen && task.state === 'ready' && createPortal(<MergeName key={task.id} project={task.project} close={() => setSeen(null)} saved={() => { setSeen(null); void send(seen) }} />, document.body)
  return { needsName, merge, dialog }
}
/// The changes as you were shown them when the agent was done with a turn, by the name the engine gave them. A merge from the chat is
/// only ever of those. What changed later on its own, you see in Review first.
const offers = new Map<string, { turn: string; state: string }>()
const turnOf = (task: Task) => chatOf(task).rows.list.findLast((r) => r.k === 'foot')?.key ?? ''
export const offer = (task: Task, state: string) => offers.set(task.id, { turn: turnOf(task), state })
/// Read the changes and Merge of a task that is ready, next to each other: reading the changes is up to you. There is one at a time on the screen.
export function ReadyActs({ task }: { task: Task }) {
  const chat = chatOf(task), { files, state } = useFiles(task), [going, once] = useOnce(), [late, setLate] = useState(false)
  useSignal(chat.signal)
  const here = chat.state === 'ready' && !!files && !!state, was = offers.get(task.id), mine = was?.turn === turnOf(task) ? was : undefined
  useEffect(() => { if (here && !mine) offer(task, state!) })
  const git = useMerge(task, (p) => { if (p.detail) setLate(true); say(p.text, { bad: true }) }, () => act.focus?.())
  const newer = late || (!!task.problem && !git.needsName) || (here && !!mine && mine.state !== state), run = !!task.running_checks, off = !here || run || going, into = intoOf(task)
  const stuck = clashing(task), merge = () => {
    if (stuck) return go({ at: 'chat', task: task.id })
    if (run) return say('Merge waits until your checks are done')
    if (newer) return go({ at: 'review', task: task.id })
    if (off) return
    looked(task)
    once(async () => git.merge((mine?.state ?? state)!))
  }
  const { on } = useCol()
  useLayoutEffect(() => { if (!on) return; act.merge = merge; return () => { act.merge = undefined } })
  useEffect(() => {
    const on = (e: KeyboardEvent) => { if (!appShortcut(e) || e.repeat || layerOpen() || !e.ctrlKey || !e.shiftKey || e.altKey || e.key.toLowerCase() !== 'm') return; e.preventDefault(); act.merge?.() }
    addEventListener('keydown', on); return () => removeEventListener('keydown', on)
  }, [])
  return <><B k="pri" icon="eye" onClick={rested(() => go({ at: 'review', task: task.id }))}>Read the changes</B>
    {stuck ? <small className="late">It clashes with {task.solve!.into}</small> : newer ? <small className="late">Files changed since {agentName(task.agent)} was done. Look at them before you merge.</small>
      : <B icon="git-merge" className="to-main" off={off} title={run ? 'Waits until your checks are done' : git.needsName ? undefined : `Without reading the changes first. You have 10 seconds to undo it`} keys={off || medium() ? undefined : keyOf('merge')} onClick={rested(merge)}>{git.needsName ? 'Set Git name' : tight() ? 'Merge' : `Merge into ${into}`}</B>}{git.dialog}</>
}
/// Above the message box of a task that is ready or merged, so that the next step is always in sight. `beside`: the changes are open
/// next to the chat, and what you can do with them stands there.
export function NextStep({ task, beside }: { task: Task; beside: boolean }) {
  const n = task.lines.files
  if (task.state === 'merged') return <div className="strip quiet"><Mark s="merged" z={15} /><span>It’s in <bdi>{intoOf(task)}</bdi> now. Go on here whenever you like.</span></div>
  if (beside) return null
  if (task.state === 'merging') return <div className="strip"><MergeLine task={task} chat /></div>
  if (task.state === 'ready') return <div className="strip"><Mark s="ready" z={15} /><b>{count(n, 'file')} ready</b><Pm a={task.lines.added} d={task.lines.removed} /><span className="gap" /><ReadyActs task={task} /></div>
  return null
}
