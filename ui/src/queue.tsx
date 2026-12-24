import { type Dispatch, type SetStateAction, Suspense, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { tell, useOnce } from './ask'
import { editing, editingQueue, firstOf } from './chat'
import { draftState, giveBack } from './composer'
import { B, cx, Icon } from './kit/kit'
import { Gauge } from './kit/gauge'
import { later } from './part'
import { heldWords, planNow, usageTitle } from './usage'
import { asAccount } from './accounts'
import { branchLine } from './stands'
import { shownName } from './shown'
import { agentName, busy, type Chat, world } from './store'
import { keepWords } from './cancelled'
import type { Row } from './rows'
import type { Queued, Task } from './types'
import { act, say, speak, told } from './ui'
import { BranchPick } from './where'
import { baseOf } from './works'

/// Messages that wait stand at the end of the chat as bubbles of yours, in the order they go: first what is read after this step,
/// then what is read when it's done. `q`: none while the engine hasn't answered yet. `among`: the ones it can change places with.
/// `more`: under this one others are folded, so that many of them don't push away what the agent says.
export type Wait = { q: Queued | null; when: string; run: boolean; among: string[]; more?: { n: number; open: boolean } }
type Mine = Row & { k: 'me' }
export const MORE = 'waiting'
/// Until the engine agrees, a new order is only here.
/// While you drag one, the same ones stay shown.
const orders = new WeakMap<Chat, string[]>(), dragged = new WeakMap<Chat, string[]>(), made = new WeakMap<Chat, Map<string, { sig: string; row: Mine }>>()
export function waiting(task: Task, chat: Chat): Mine[] {
  if (chat.helper || task.deleted || (!task.queue.length && !chat.mine.length)) return []
  // The message you just sent, now that it has a name. From here on it is one bubble, whatever happens to its words.
  for (const m of chat.mine) {
    // Sent without internet: it stood there as sent, and now it waits.
    if (m.id && task.queue.some((q) => q.id === m.id && q.offline)) m.waits = true
    if (m.id || m.failed) continue
    const q = m.send && world.once ? task.queue.find((q) => q.id === m.send) : task.queue.find((q) => !m.queued?.includes(q.id) && !chat.mine.some((x) => x.id === q.id) && q.text === m.text && q.files.join('\n') === m.files.join('\n'))
    if (q) { m.id = q.id; chat.keys.set(q.id, m.key); if (q.offline) m.waits = true }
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
  const held = dragged.get(chat), shown = !folds || open ? list : list.filter((x, i) => (held && x.q ? held.includes(x.q.id) : i < 2 || i === third))
  return shown.map(({ q, key, x, among, when }, i) => {
    if (q) chat.keys.set(q.id, key)
    const more = folds && i === 1 ? { n: list.length - 3, open } : undefined
    const sig = JSON.stringify([q, x.text, x.files, among, when, run, more, task.state, task.agent]), was = had.get(key)
    const row: Mine = was?.sig === sig ? was.row : { k: 'me', key, id: q?.id ?? key, text: x.text, files: x.files, at: '', commit: null, waits: { q, when, run, among, more } }
    next.set(key, { sig, row }); made.set(chat, next)
    return row
  })
}

/// It waits for the internet. Once that is back the task starts, and then it's on its way, or waits for what the task does now: an
/// answer that comes first, or your yes at a limit.
export const offline = (t: Task, q: Queued) => q.offline === true && !busy(t) && t.state !== 'question'
const Scheduled = later(() => import('./schedule-row'))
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
      if (!giveBack(task.id, left.current, [], false, true)) {
        say('Couldn’t save your changes. Copy them from this chat before closing the window', { bad: true })
        return
      }
      // You only went to another chat: the old message still waits, and the agent hasn't seen it.
      say(q?.schedule || world.tasks.get(task.id)?.queue.some((x) => x.id === q?.id) ? 'Your unsaved changes are in the box' : 'The agent already has the old message. Your new words are in the box')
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
    if (!await tell({ cmd: 'task.unqueue', args: { task: task.id, queued: q.id } })) return
    cancelled(task.id, q); act.focus?.()
  })
  const send = (before: string | null) => void tell({ cmd: 'queue.move', args: { task: task.id, queued: q.id, before } }).finally(() => { orders.delete(chat); dragged.delete(chat); chat.signal.fire() })
  /// Shows the new order. Gives the message that comes after it now.
  const put = (to: number) => {
    const rest = among.filter((id) => id !== q.id), o = rest.toSpliced(to, 0, q.id)
    orders.set(chat, [...o, ...task.queue.flatMap((x) => (among.includes(x.id) ? [] : x.id))]); chat.signal.fire()
    return rest[to] ?? null
  }
  const drag = (e: React.PointerEvent) => {
    e.preventDefault()
    const me = pen.current!.closest<HTMLElement>('.q')!, list = me.closest<HTMLElement>('.rows')!; let before: string | null | undefined
    const seen = () => [...list.querySelectorAll<HTMLElement>('[data-q]')].filter((r) => among.includes(r.dataset.q!)), was = seen().indexOf(me), rest = among.filter((id) => id !== q.id)
    me.classList.add('lift'); dragged.set(chat, [...list.querySelectorAll<HTMLElement>('[data-q]')].map((r) => r.dataset.q!))
    // Between two that show others can be folded away, so it goes right behind the one above it, and in its own place it stays where it was.
    // A row that still slides counts where it comes to rest: on its way it can be above your mouse while its place is below it.
    const slides = (e: HTMLElement) => new DOMMatrix(getComputedStyle(e).transform).f - new DOMMatrix(e.style.transform).f
    const at = (m: PointerEvent) => {
      const all = slides(list), above = seen().filter((r) => { const b = r.getBoundingClientRect(); return r !== me && b.top + b.height / 2 - all - slides(r.closest<HTMLElement>('.row')!) < m.clientY })
      before = put(above.length === was ? among.indexOf(q.id) : above.length ? rest.indexOf(above.at(-1)!.dataset.q!) + 1 : 0)
    }
    const off = () => { removeEventListener('pointermove', at); removeEventListener('pointerup', end); removeEventListener('pointercancel', back); removeEventListener('keydown', esc, true); me.classList.remove('lift') }
    const end = () => { off(); if (before !== undefined) send(before); else dragged.delete(chat) }
    // The engine heard nothing of it yet, so without the new order it stands where it stood.
    const back = () => { off(); orders.delete(chat); dragged.delete(chat); chat.signal.fire(); speak('It stays where it was') }
    // Before the rest of the page, where Esc stops the agent.
    const esc = (k: KeyboardEvent) => { if (k.key === 'Escape') { k.preventDefault(); k.stopImmediatePropagation(); back() } }
    addEventListener('pointermove', at); addEventListener('pointerup', end); addEventListener('pointercancel', back); addEventListener('keydown', esc, true)
  }
  const keys = (e: React.KeyboardEvent) => {
    const d = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0, to = among.indexOf(q.id) + d
    if (d) { e.preventDefault(); e.stopPropagation(); if (to >= 0 && to < among.length) { if (to > 1 && task.queue.length > 4) chat.open.set(MORE, true); send(put(to)); speak(`Now number ${to + 1} of ${among.length}`) } }
  }
  // A held message says when it goes. Send now lets it go as it was sent.
  const net = offline(task, q), held = net ? 'Goes when you’re online' : heldWords(q)
  return <div className="me-a" ref={pen}>
    <span className={cx('q-acts', net && 'q-own')}>
      {among.length > 1 && <button type="button" className="b gho only grab" aria-label="Move, with the arrow up and down" title="Drag to move" onPointerDown={drag} onKeyDown={keys}><svg aria-hidden className="i" width="14rem" height="14rem" viewBox="0 0 14 14" fill="currentColor">{[3.5, 7, 10.5].map((y) => [5, 9].map((x) => <circle key={x + ' ' + y} cx={x} cy={y} r="1" />))}</svg></button>}
      {q.schedule ? null : net ? <B k="gho" h={24} title="Without waiting for the internet" off={off} onClick={() => once(() => tell({ cmd: 'queue.hold', args: { task: task.id, queued: q.id, until: null, limit: null } }))}>Send anyway</B> : held ? <B k="gho" h={24} icon="arrow-up" lab={!run ? 'Send now' : q.when === 'when_done' ? 'Send when done' : 'Send after this step'} off={off} onClick={() => once(() => tell({ cmd: 'queue.hold', args: { task: task.id, queued: q.id, until: null, limit: null } }))} />
        : <B k="gho" h={24} icon="arrow-up" lab={busy(task) ? 'Interrupt and send' : 'Send only this'} off={off} onClick={() => once(() => tell({ cmd: 'queue.promote', args: { task: task.id, queued: q.id } }))} />}
      <B k="gho" h={24} icon="pencil" lab="Edit" data-pen off={off} onClick={() => setEdit(q.text)} />
    </span>
    {q.schedule ? <Suspense fallback={null}><Scheduled task={task} q={q} busy={off} /></Suspense> : <small className="q-when" title={held || undefined}><Icon n="clock" z={12} />{held ? held.split(', when')[0] : w.when}</small>}
    <B k="gho" h={24} icon="x" lab="Cancel" off={off} onClick={cancel} /></div>
}

/// What you cancelled shortly after each other, the last one last. `boxed`: its words went to the empty box.
type Gone = { q: Queued; boxed: boolean }
const gone = new Map<string, { at: number; list: Gone[] }>()
const inBox = (id: string) => draftState.boxes.get(id)?.current() ?? draftState.draft(id), only = (id: string, q: Queued) => { const d = inBox(id); return d.text === q.text && d.files.join('\n') === q.files.join('\n') }
/// The words of a message are never gone. They go back in an empty box. When you are writing something else one Undo brings back all
/// that you cancelled together, and after that they are still there with the arrow up in the empty box.
function cancelled(id: string, q: Queued) {
  const g = gone.get(id), as = 'cancel ' + id, d = inBox(id)
  const list = g && (Date.now() - g.at < 10_000 || told.some((t) => t.as === as)) ? g.list.filter((x) => !x.boxed || only(id, x.q)) : []
  // With a full disk they stand in the box all the same.
  const free = !d.text.trim() && !d.files.length; if (free) giveBack(id, q.text, q.files, false, true)
  const boxed = free && only(id, q)
  list.push({ q, boxed }); gone.set(id, { at: Date.now(), list })
  if (!boxed) keepWords(id, q)
  if (list.some((x) => !x.boxed)) say(list.length > 1 ? `${list.length} messages cancelled` : 'Message cancelled', { as, undo: () => void again(id) })
  else speak('Cancelled. Your words are back in the box')
}
const empty = (id: string) => { const b = draftState.boxes.get(id); if (b) b.clear(); else draftState.store(id, { ...draftState.draft(id), text: '', files: [], born: null }) }
async function again(id: string) {
  const list = gone.get(id)?.list ?? [], words: Queued[] = []; gone.delete(id)
  // The last one first, so that each finds its place. The engine puts it back as it was and never starts an agent for it.
  for (const { q, boxed } of list.toReversed()) {
    if (boxed && !only(id, q)) continue
    if (!q.schedule && await tell({ cmd: 'queue.back', args: { task: id, queued: q.id } }, undefined, () => {})) { if (boxed && only(id, q)) empty(id); keepWords(id, q, true) }
    else if (!boxed) words.unshift(q)
  }
  // One with a review, or after a restart of the engine.
  if (words.length && giveBack(id, words.reduce((t, q) => (q.text ? draftState.joined(t, q.text) : t), ''), words.flatMap((q) => q.files), false, true)) { for (const q of words) keepWords(id, q, true); say('Your words are in the box') }
  act.focus?.()
}

/// The quiet line under the box, each with its icon: the folder, the branch it works on, and how much of the agent's plan is used.
/// In your own folder the branch is the one that is open there now, and a click opens another one.
export function Under({ task }: { task: Task }) {
  const p = world.projects.get(task.project), own = !!p?.base && task.works === 'folder', b = p && !own ? branchLine(task, baseOf(task)) : null, a = world.agents.find((x) => x.kind === task.agent), seen = a && asAccount(a, task.account ?? undefined), u = seen && planNow(seen)
  return <>{p && <span title={p.folder}><Icon n="folder" z={14} /><i>{shownName(p.name)}</i></span>}{own && <BranchPick project={task.project} task={task} />}{b?.name && <span title={shownName(b.title)}><Icon n={b.lead === 'copy of' ? 'layers' : 'git-branch'} z={14} /><i>{b.lead === 'copy of' && 'copy of '}<bdi>{shownName(b.name)}</bdi></i></span>}{u && u.state !== 'fresh' && <span title={usageTitle(seen)}><Gauge p={u.pct} z={14} /><i>{agentName(task.agent)} {u.state === 'full' ? u.line : `${u.pct}% used`}</i></span>}</>
}
