import { lazy, type Dispatch, type SetStateAction, Suspense, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { tell, useOnce } from './ask'
import { editing, editingQueue, firstOf } from './chat'
import { draftState, giveBack } from './composer'
import { B, Icon } from './kit/kit'
import { Gauge } from './kit/gauge'
import { heldWords, planNow, usageTitle } from './usage'
import { asAccount } from './accounts'
import { branchLine } from './stands'
import { shownName } from './shown'
import { agentName, busy, type Chat, world } from './store'
import type { Row } from './rows'
import type { Queued, Task } from './types'
import { act, say, speak } from './ui'

/// Messages that wait stand at the end of the chat as bubbles of yours, in the order they go: first what is read after this step,
/// then what is read when it's done. `q`: none while the engine hasn't answered yet. `among`: the ones it can change places with.
/// `more`: under this one others are folded, so that many of them don't push away what the agent says.
export type Wait = { q: Queued | null; when: string; run: boolean; among: string[]; more?: { n: number; open: boolean } }
type Mine = Row & { k: 'me' }
export const MORE = 'waiting'
/// Until the engine agrees, a new order is only here.
const orders = new WeakMap<Chat, string[]>(), made = new WeakMap<Chat, Map<string, { sig: string; row: Mine }>>()
export function waiting(task: Task, chat: Chat): Mine[] {
  if (chat.helper || task.deleted || (!task.queue.length && !chat.mine.length)) return []
  // The message you just sent, now that it has a name. From here on it is one bubble, whatever happens to its words.
  for (const m of chat.mine) {
    if (m.id || m.failed) continue
    const q = task.queue.find((q) => !m.queued?.includes(q.id) && !chat.mine.some((x) => x.id === q.id) && q.text === m.text && q.files.join('\n') === m.files.join('\n'))
    if (q) { m.id = q.id; chat.keys.set(q.id, m.key) }
  }
  // A message that already stands in the chat isn't waiting anymore. One that couldn't be sent is another message.
  const first = firstOf(task, chat), order = orders.get(chat), run = busy(task) || task.state === 'question'
  let all = task.queue.filter((q) => q !== first && !chat.rows.got.has(q.id) && !chat.mine.some((m) => !m.waits && !m.failed && m.id === q.id))
  if (order) all = [...order.flatMap((id) => all.find((q) => q.id === id) ?? []), ...all.filter((q) => !order.includes(q.id))]
  const soon = chat.mine.filter((m) => m.waits && !m.failed && !m.id), done = (x: { when?: string }) => run && x.when === 'when_done'
  const had = made.get(chat) ?? new Map<string, { sig: string; row: Mine }>(), next = new Map<string, { sig: string; row: Mine }>()
  const list = [false, true].flatMap((late) => {
    const g = all.filter((q) => done(q) === late), among = g.map((q) => q.id), when = !run ? 'Waits' : late ? 'When it’s done' : task.state === 'question' ? 'After the question' : 'After this step'
    return [...g.map((q) => ({ q, key: chat.keys.get(q.id) ?? 'q:' + q.id, x: q as { text: string; files: string[] } })), ...soon.filter((m) => done(m) === late).map((m) => ({ q: null, key: m.key, x: m as { text: string; files: string[] } }))].map((i) => ({ ...i, among, when }))
  })
  // The first two say what comes next, and the one you wrote last always shows.
  const folds = list.length > 4 && !editingQueue(task.id), open = !!chat.open.get(MORE), newest = list.findIndex((x) => (soon.length ? x.key === soon.at(-1)!.key : x.q?.id === task.queue.at(-1)?.id)), third = newest > 1 ? newest : list.length - 1
  return list.flatMap(({ q, key, x, among, when }, i) => {
    if (folds && !open && i > 1 && i !== third) return []
    if (q) chat.keys.set(q.id, key)
    const more = folds && i === 1 ? { n: list.length - 3, open } : undefined
    const sig = JSON.stringify([q, x.text, x.files, among, when, run, more, task.state, task.agent]), was = had.get(key)
    const row: Mine = was?.sig === sig ? was.row : { k: 'me', key, id: q?.id ?? key, text: x.text, files: x.files, at: '', commit: null, waits: { q, when, run, among, more } }
    next.set(key, { sig, row }); made.set(chat, next)
    return [row]
  })
}

const Scheduled = lazy(() => import('./schedule-row'))
/// Beside the bubble of a message that waits, at the middle of it: when it goes, what you can do with it, and Cancel right next to the bubble.
export function Waiting({ w, chat, edit, setEdit }: { w: Wait; chat: Chat; edit: string | null; setEdit: Dispatch<SetStateAction<string | null>> }) {
  const { q, run, among } = w, task = world.tasks.get(chat.task)!
  const [off, once] = useOnce(), left = useRef<string | null>(null), pen = useRef<HTMLDivElement>(null)
  left.current = q && edit !== null && edit.trim() !== q.text ? edit : null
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
      say(q?.schedule ? 'Your unsaved changes are in the box' : 'The agent already has the old message. Your new words are in the box')
    }
    // After the box is gone too, when the whole chat goes: then the words are kept for its next time, also on a full disk.
    if (saving.current) void saving.current.finally(recover)
    else setTimeout(recover)
  }, [])
  const shut = () => { left.current = null; setEdit(null); setTimeout(() => pen.current?.querySelector<HTMLElement>('[data-pen]')?.focus()) }
  const save = () => {
    if (saving.current) return
    const t = edit!.trim()
    if (!t || t === q!.text) return shut()
    setWriting(true)
    saving.current = tell({ cmd: 'queue.edit', args: { task: task.id, queued: q!.id, text: t } }).then(r => {
      saving.current = null
      setWriting(false)
      if (r) shut()
    })
  }
  if (edit !== null) return <div className="q-edit" ref={pen}>
    <textarea autoFocus readOnly={writing} dir="auto" rows={1} aria-label="Change the message that waits" value={edit} onFocus={(e) => e.target.setSelectionRange(edit.length, edit.length)} onChange={(e) => setEdit(e.target.value)} onKeyDown={(e) => {
      if (e.nativeEvent.isComposing) return
      if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); save() } else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); e.nativeEvent.stopImmediatePropagation(); if (!writing) shut() }
    }} />
    <B k="gho" h={26} keys="Enter" off={writing} onClick={save}>Save</B><B k="gho" h={26} icon="x" lab="Leave it as it was, Esc" off={writing} onClick={shut} /></div>
  if (!q) return <div className="me-a"><small className="q-when"><Icon n="clock" z={12} />{w.when}</small><B k="gho" h={24} icon="x" lab="Cancel" off /></div>
  const cancel = () => once(async () => {
    const after = among[among.indexOf(q.id) + 1] ?? null
    if (!await tell({ cmd: 'task.unqueue', args: { task: task.id, queued: q.id } })) return
    const d = draftState.boxes.get(task.id)?.current() ?? draftState.draft(task.id)
    // The words are never gone: they go back in the box, or when you are writing something else, Undo puts the message back.
    if (!d.text.trim() && !d.files.length && giveBack(task.id, q.text, q.files)) { act.focus?.(); speak('Cancelled. Your words are back in the box'); return }
    say('Message cancelled', { as: 'cancel', undo: () => void again(task.id, chat, q, after) }); act.focus?.()
  })
  const send = (before: string | null) => void tell({ cmd: 'queue.move', args: { task: task.id, queued: q.id, before } }).finally(() => { orders.delete(chat); chat.signal.fire() })
  /// Shows the new order. Gives the message that comes after it now.
  const put = (to: number) => {
    const rest = among.filter((id) => id !== q.id), o = rest.toSpliced(to, 0, q.id)
    orders.set(chat, [...o, ...task.queue.flatMap((x) => (among.includes(x.id) ? [] : x.id))]); chat.signal.fire()
    return rest[to] ?? null
  }
  const drag = (e: React.PointerEvent) => {
    e.preventDefault()
    const me = pen.current!.closest<HTMLElement>('.q')!, list = me.closest('.rows')!; let before: string | null | undefined
    me.classList.add('lift')
    const at = (m: PointerEvent) => { before = put([...list.querySelectorAll<HTMLElement>('[data-q]')].filter((r) => r.dataset.q !== q.id && among.includes(r.dataset.q!)).filter((r) => { const b = r.getBoundingClientRect(); return b.top + b.height / 2 < m.clientY }).length) }
    const end = () => { removeEventListener('pointermove', at); removeEventListener('pointerup', end); removeEventListener('pointercancel', end); me.classList.remove('lift'); if (before !== undefined) send(before) }
    addEventListener('pointermove', at); addEventListener('pointerup', end); addEventListener('pointercancel', end)
  }
  const keys = (e: React.KeyboardEvent) => {
    const d = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0, to = among.indexOf(q.id) + d
    if (d) { e.preventDefault(); e.stopPropagation(); if (to >= 0 && to < among.length) { send(put(to)); speak(`Now number ${to + 1} of ${among.length}`) } }
  }
  // A held message says when it goes. Send now lets it go as it was sent.
  const held = heldWords(q)
  return <div className="me-a" ref={pen}>
    <span className="q-acts">
      {among.length > 1 && <button type="button" className="b gho only grab" aria-label="Move, with the arrow up and down" title="Drag to move" onPointerDown={drag} onKeyDown={keys}><svg aria-hidden className="i" width="14rem" height="14rem" viewBox="0 0 14 14" fill="currentColor">{[3.5, 7, 10.5].map((y) => [5, 9].map((x) => <circle key={x + ' ' + y} cx={x} cy={y} r="1" />))}</svg></button>}
      {q.schedule ? null : held ? <B k="gho" h={24} icon="arrow-up" lab={!run ? 'Send now' : q.when === 'when_done' ? 'Send when done' : 'Send after this step'} off={off} onClick={() => once(() => tell({ cmd: 'queue.hold', args: { task: task.id, queued: q.id, until: null, limit: null } }))} />
        : <B k="gho" h={24} icon="arrow-up" lab={busy(task) ? 'Interrupt and send' : 'Send only this'} off={off} onClick={() => once(() => tell({ cmd: 'queue.promote', args: { task: task.id, queued: q.id } }))} />}
      <B k="gho" h={24} icon="pencil" lab="Edit" data-pen off={off} onClick={() => setEdit(q.text)} />
    </span>
    {q.schedule ? <Suspense fallback={null}><Scheduled task={task} q={q} busy={off} /></Suspense> : <small className="q-when" title={held || undefined}><Icon n="clock" z={12} />{held ? held.split(', when')[0] : w.when}</small>}
    <B k="gho" h={24} icon="x" lab="Cancel" off={off} onClick={cancel} /></div>
}
/// A message you cancelled, put back where it was.
async function again(id: string, chat: Chat, q: Queued, after: string | null) {
  if (q.schedule) { giveBack(id, q.text, q.files); act.focus?.(); return }
  const had = new Set(world.tasks.get(id)?.queue.map((x) => x.id)), off = chat.show(q.text, q.files, true, q.when)
  const r = await tell({ cmd: 'task.send', args: { task: id, text: q.text, files: q.files, when: q.when, until: q.limit ? null : q.until ?? null, limit: q.limit ?? null } })
  setTimeout(off, 400)
  if (!r) { giveBack(id, q.text, q.files); return }
  const now = world.tasks.get(id)?.queue, it = now?.find((x) => !had.has(x.id) && x.text === q.text)
  if (it && after && now!.some((x) => x.id === after)) await tell({ cmd: 'queue.move', args: { task: id, queued: it.id, before: after } })
}

/// The quiet line under the box, each with its icon: the folder, the branch it works on, and how much of the agent's plan is used.
export function Under({ task }: { task: Task }) {
  const p = world.projects.get(task.project), b = p ? branchLine(task, p.base ?? null) : null, a = world.agents.find((x) => x.kind === task.agent), seen = a && asAccount(a, task.account ?? undefined), u = seen && planNow(seen)
  return <>{p && <span title={p.folder}><Icon n="folder-git-2" z={14} /><i>{shownName(p.name)}</i></span>}{b?.name && <span title={shownName(b.title)}><Icon n={b.lead === 'copy of' ? 'layers' : 'git-branch'} z={14} /><i>{b.lead === 'copy of' && 'copy of '}<bdi>{shownName(b.name)}</bdi></i></span>}{u && u.state !== 'fresh' && <span title={usageTitle(seen)}><Gauge p={u.pct} z={14} /><i>{agentName(task.agent)} {u.state === 'full' ? u.line : `${u.pct}% used`}</i></span>}</>
}
