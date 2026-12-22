import { lazy, type ReactNode, Suspense, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { tell, useOnce } from './ask'
import { editing, editingQueue, firstOf } from './chat'
import { giveBack } from './composer'
import { B, count, cx, Icon, usePop } from './kit/kit'
import { Gauge } from './kit/gauge'
import { heldWords, planNow, usageTitle } from './usage'
import { asAccount } from './accounts'
import { branchLine } from './stands'
import { shownName } from './shown'
import { agentName, busy, type Chat, useSignal, world } from './store'
import type { Queued, Task } from './types'
import { say, speak } from './ui'
import { BranchPick } from './where'
import { baseOf } from './works'

/// The messages that wait: in order, each with what you can do with it. Two or more are one quiet line above the box, which
/// opens them in a small popover. The tasks whose waiting messages you opened. They fold again once fewer than two wait.
const opened = new Set<string>()
export function Queue({ task, chat }: { task: Task; chat: Chat }) {
  useSignal(chat.signal)
  const [open, setOpen] = useState(() => opened.has(task.id))
  // Until the engine agrees, the new order is only here.
  const [order, setOrder] = useState<string[] | null>(null), [lift, setLift] = useState<string | null>(null), list = useRef<HTMLDivElement>(null)
  const all = order ? order.flatMap((id) => task.queue.find((q) => q.id === id) ?? []).concat(task.queue.filter((q) => !order.includes(q.id))) : task.queue
  // A message that already stands in the chat isn't waiting anymore. One that couldn't be sent is another message.
  const first = firstOf(task, chat), queue = all.filter((q) => q !== first && !chat.mine.some((m) => !m.waits && !m.failed && m.text === q.text)), soonest = chat.mine.filter((m) => m.waits && !m.failed && !queue.some((q) => q.text === m.text))
  const n = queue.length + soonest.length, run = busy(task) || task.state === 'question'
  if (n < 2 && open) { opened.delete(task.id); setOpen(false) }
  if (!n) return null
  const show = (on: boolean) => { if (on) opened.add(task.id); else opened.delete(task.id); setOpen(on); speak(on ? count(n, 'waiting message') + ' shown' : 'Folded') }
  // Two or more waiting messages are one line, so the chat keeps its room. A message you edit keeps them open.
  const folds = n > 1, shown = open || (folds && editingQueue(task.id))
  const next = queue[0], words = next ? next.text || count(next.files.length, 'file') : soonest[0].text || count(soonest[0].files.length, 'file')
  const when = !run ? 'when you send it' : next?.when === 'when_done' ? 'when it’s done' : task.state === 'question' ? 'after the question' : 'after this step'
  const line = folds && <button type="button" className="q q-all" aria-expanded={shown} data-opens={shown ? 'on' : undefined} onClick={() => show(!shown)} title={`Show the messages that wait. The next goes ${when}`}>
    <Icon n="layers" z={14} /><b key={n}>{n} waiting</b><span dir="auto">{words}</span><Icon n="chevron-right" z={14} className="q-tw" /></button>
  if (folds && !shown) return <div className="queue shut" ref={list}>{line}</div>
  const groups = run ? [queue.filter((q) => q.when !== 'when_done'), queue.filter((q) => q.when === 'when_done')] : [queue]
  const tells = (id: string, g: Queued[], to: number) => {
    const rest = g.filter((q) => q.id !== id), o = [...rest.slice(0, to).map((q) => q.id), id, ...rest.slice(to).map((q) => q.id)]
    setOrder([...o, ...queue.filter((q) => !g.includes(q)).map((q) => q.id)])
    return rest[to]?.id ?? null
  }
  const send = (id: string, before: string | null) => void tell({ cmd: 'queue.move', args: { task: task.id, queued: id, before } }).finally(() => setOrder(null))
  const drag = (q: Queued, g: Queued[]) => (e: React.PointerEvent) => {
    e.preventDefault(); setLift(q.id)
    let before: string | null | undefined
    const at = (m: PointerEvent) => {
      const rows = [...list.current!.querySelectorAll<HTMLElement>('[data-q]')].filter((r) => r.dataset.q !== q.id && g.some((x) => x.id === r.dataset.q))
      before = tells(q.id, g, rows.filter((r) => { const b = r.getBoundingClientRect(); return b.top + b.height / 2 < m.clientY }).length)
    }
    const end = () => { removeEventListener('pointermove', at); removeEventListener('pointerup', end); removeEventListener('pointercancel', end); setLift(null); if (before !== undefined) send(q.id, before) }
    addEventListener('pointermove', at); addEventListener('pointerup', end); addEventListener('pointercancel', end)
  }
  // One message that waits is one row; while the agent works it says when it goes, in front of its words.
  const row = (q: Queued, g: Queued[]) => <Waiting key={q.id} task={task} q={q} run={busy(task)} lift={lift === q.id} when={!folds && run ? name(q.when === 'when_done' ? 1 : 0) : undefined} grip={g.length > 1 ? <button type="button" className="b gho only grab" aria-label="Move, with the arrow up and down" title="Drag to move" onPointerDown={drag(q, g)} onKeyDown={(e) => {
    const d = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0, to = g.indexOf(q) + d
    if (d) { e.preventDefault(); e.stopPropagation(); if (to >= 0 && to < g.length) { send(q.id, tells(q.id, g, to)); speak(`Now number ${to + 1} of ${g.length}`) } }
  }}><svg aria-hidden className="i" width="14rem" height="14rem" viewBox="0 0 14 14" fill="currentColor">{[3.5, 7, 10.5].map((y) => [5, 9].map((x) => <circle key={x + ' ' + y} cx={x} cy={y} r="1" />))}</svg></button> : null} />
  const name = (n: number) => (!run ? count(queue.length + soonest.length, 'queued message') : n ? 'When it’s done' : task.state === 'question' ? 'After the question' : 'After this step')
  // While nothing runs, these messages are what happens next, so what you can do with them stays in view.
  const fold = folds && <B k="gho" h={22} icon="chevron-down" className="q-fold" lab="Fold the waiting messages" onClick={() => show(false)} />
  const body = groups.map((g, n) => (g.length > 0 || (!n && soonest.length > 0)) && <section key={n}>{folds && <h3>{name(n)}{fold && (n === 0 || !groups[0].length) && fold}</h3>}{g.map((q) => row(q, g))}{!n && soonest.map((m) => <div className="q soon" key={m.key}><span dir="auto">{m.text || count(m.files.length, 'file')}</span></div>)}</section>)
  if (folds) return <div className="queue shut">{line}<Pop list={list} close={() => { if (!editingQueue(task.id)) show(false) }}>{body}</Pop></div>
  return <div className={cx('queue', !run && 'still')} ref={list}>{body}</div>
}
/// The waiting messages, opened: a small popover above their line.
function Pop({ list, close, children }: { list: React.RefObject<HTMLDivElement | null>; close: () => void; children: ReactNode }) {
  const box = usePop(close)
  return <div ref={(e) => { box.current = e; list.current = e }} className="menu q-pop" role="dialog" aria-label="Messages that wait">{children}</div>
}
const Scheduled = lazy(() => import('./schedule-row'))
function Waiting({ task, q, run, grip, lift, when }: { task: Task; q: Queued; run: boolean; grip: ReactNode; lift: boolean; when?: string }) {
  const [edit, setEdit] = useState<string | null>(null), [busy, once] = useOnce(), left = useRef<string | null>(null), pen = useRef<HTMLDivElement>(null)
  left.current = edit !== null && edit.trim() !== q.text ? edit : null
  // A scheduled edit changes the row id. Its replacement can arrive before our save reply.
  // Unlike Remove and Send, a second edit can begin as soon as the first save succeeds.
  const saving = useRef<Promise<void> | null>(null), [writing, setWriting] = useState(false)
  const dirty = writing || left.current !== null
  useLayoutEffect(() => {
    if (dirty) editing.set(left, task.id)
    else editing.delete(left)
  }, [dirty, task.id])
  useEffect(() => () => {
    const recover = () => {
      editing.delete(left)
      if (!left.current) return
      if (!giveBack(task.id, left.current, [])) {
        say('Couldn’t save your changes. Copy them from this chat before closing the window', { bad: true })
        return
      }
      say(q.schedule ? 'Your unsaved changes are in the box' : 'The agent already has the old message. Your new words are in the box')
    }
    if (saving.current) void saving.current.finally(recover)
    else recover()
  }, [])
  const off = () => tell({ cmd: 'task.unqueue', args: { task: task.id, queued: q.id } })
  const shut = () => { left.current = null; setEdit(null); setTimeout(() => pen.current?.querySelector<HTMLElement>('[data-pen]')?.focus()) }
  const save = () => {
    if (saving.current) return
    const t = edit!.trim()
    if (!t || t === q.text) return shut()
    setWriting(true)
    saving.current = tell({ cmd: 'queue.edit', args: { task: task.id, queued: q.id, text: t } }).then(r => {
      saving.current = null
      setWriting(false)
      if (r) shut()
    })
  }
  if (edit !== null) return <div className="q edit" data-q={q.id} ref={pen}>
    <textarea autoFocus readOnly={writing} dir="auto" rows={1} aria-label="Change the message that waits" value={edit} onFocus={(e) => e.target.setSelectionRange(edit.length, edit.length)} onChange={(e) => setEdit(e.target.value)} onKeyDown={(e) => {
      if (e.nativeEvent.isComposing) return
      if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); save() } else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); e.nativeEvent.stopImmediatePropagation(); if (!writing) shut() }
    }} />
    <B k="gho" h={26} keys="Enter" off={writing} onClick={save}>Save</B><B k="gho" h={26} icon="x" lab="Leave it as it was, Esc" off={writing} onClick={shut} /></div>
  // A held message says when it goes. Send now lets it go as it was sent; the cross takes it away.
  const held = heldWords(q)
  const release = () => once(() => tell({ cmd: 'queue.hold', args: { task: task.id, queued: q.id, until: null, limit: null } }))
  return <div className={cx('q', lift && 'lift', (held || q.schedule) && 'held')} data-q={q.id} ref={pen}>{grip}{when && <small className="q-w">{when}</small>}<span title={q.text} dir="auto">{q.text || count(q.files.length, 'file')}</span>{q.text && q.files.length > 0 && <small>{count(q.files.length, 'file')}</small>}
    {held && <small className="q-when" title={held}><Icon n="clock" z={12} />{held.split(', when')[0]}</small>}
    {q.schedule ? <Suspense fallback={null}><Scheduled task={task} q={q} busy={busy} /></Suspense> : held ? <B k="gho" h={24} icon="arrow-up" lab={!run ? 'Send now' : q.when === 'when_done' ? 'Send when done' : 'Send after this step'} off={busy} onClick={release} /> : <B k="gho" h={24} icon="arrow-up" lab={run ? 'Interrupt and send' : 'Send only this'} off={busy} onClick={() => once(() => tell({ cmd: 'queue.promote', args: { task: task.id, queued: q.id } }))} />}
    <B k="gho" h={24} icon="pencil" lab="Edit" data-pen off={busy} onClick={() => setEdit(q.text)} /><B k="gho" h={24} icon="x" lab="Remove" off={busy} onClick={() => once(off)} /></div>
}

/// The quiet line under the box, each with its icon: the folder, the branch it works on, and how much of the agent's plan is used.
/// In your own folder the branch is the one that is open there now, and a click opens another one.
export function Under({ task }: { task: Task }) {
  const p = world.projects.get(task.project), own = !!p?.base && task.works === 'folder', b = p && !own ? branchLine(task, baseOf(task)) : null, a = world.agents.find((x) => x.kind === task.agent), seen = a && asAccount(a, task.account ?? undefined), u = seen && planNow(seen)
  return <>{p && <span title={p.folder}><Icon n="folder-git-2" z={14} /><i>{shownName(p.name)}</i></span>}{own && <BranchPick project={task.project} task={task} />}{b?.name && <span title={shownName(b.title)}><Icon n={b.lead === 'copy of' ? 'layers' : 'git-branch'} z={14} /><i>{b.lead === 'copy of' && 'copy of '}<bdi>{shownName(b.name)}</bdi></i></span>}{u && u.state !== 'fresh' && <span title={usageTitle(seen)}><Gauge p={u.pct} z={14} /><i>{agentName(task.agent)} {u.state === 'full' ? u.line : `${u.pct}% used`}</i></span>}</>
}
