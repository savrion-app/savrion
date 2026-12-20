import { lazy, type ReactNode, Suspense, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { SetupCard } from './setup-open'
import { type Asking, canUndo, doingOf, HaltCard, inline, NextStep, partOf, QuestionCard, tell, useGiven, useLeft, useOnce } from './ask'
import { type Choice, Composer, giveBack } from './composer'
import { B, count, cx, Dialog, Icon, Mark, Ring, took } from './kit/kit'
import { Details, Panel, useOpened } from './panel'
import { noteOf } from './rows'
import { Timer } from './row-tools'
import { heldWords, movingWhen } from './usage'
import { agentName, busy, type Chat, chatOf, stoppable, drop, useSignal, useTask } from './store'
import { intoOf } from './tasks'
import { useSettings } from './theme'
import { Beside } from './where'
import { giveDropped, moving } from './works'
import { Runs } from './runs-open'
import { part, useThere } from './part'
import { hideSubs, openOf } from './subagents-open'
import type { Question, Queued, Task } from './types'
import { going } from './goopen'
import { Checking } from './start-recovery'
import { looked, medium, move, readTo, say, scale, speak, tabs, useCol, useUi } from './ui'

// What shows the subagents comes when there are any.
const Clash = part(() => import('./clash').then((m) => m.ClashCard))
const PutLine = part(() => import('./later').then((m) => m.PutLine)), SubLine = part(() => import('./subagents-line').then((m) => m.SubLine)), Subs = part(() => import('./subagents-panel').then((m) => m.SubsPanel)), SubView = part(() => import('./subagents-panel').then((m) => m.SubView))

/// Set by the list of the open chat for Find: goes to a row, opens what is folded without moving your place, and says how far down a row is.
export const finds: { chat: { to: (i: number) => void; open: (f: () => void) => void; at: (i: number) => number } | null } = { chat: null }

// Keep the box live on a slow or failed import. Only cache success so retry makes a fresh request.
let historyList: typeof import('./chat-history').List | undefined
export const History = { read: () => import('./chat-history').then(m => (historyList = m.List)) }
function List(props: { chat: Chat; task: Task }) {
  const [Content, show] = useState(() => historyList)
  const [failed, fail] = useState(false)
  useLayoutEffect(() => {
    if (Content || failed) return
    let active = true
    void History.read().then(c => { if (active) show(() => c) }, () => { if (active) fail(true) })
    return () => { active = false }
  }, [Content, failed])
  if (failed) return <div className="chat-mid"><div className="empty" role="alert"><p>Couldn’t load the chat history.</p><B onClick={() => fail(false)}>Try again</B></div></div>
  const loading = <div className="chat-mid loading" role="status" aria-label="Loading chat" />
  return Content ? <Suspense fallback={loading}><Content {...props} /></Suspense> : loading
}
/// The message a new task begins with, while its copy is being made ready.
const Brings = lazy(() => import('./brought').then((m) => ({ default: m.BroughtLine })))
export const firstOf = (t: Task, c: Chat) => (t.setup && c.state === 'ready' && (t.setup.running || t.setup.ask) && !c.rows.list.some((r) => r.k === 'me') ? t.queue[0] ?? null : null)
/// Between two steps nothing else moves, so this says that the agent is busy.
function Busy({ task, chat }: { task: Task; chat: Chat }) {
  useSignal(chat.signal)
  const left = useLeft(chat.rows.wait?.next ?? undefined)
  // The steps that get the copy ready tell it themselves.
  if (!busy(task) || task.setup?.running) return null
  const l = chat.rows.list.at(-1), it = l?.k === 'work' && l.run ? l.items.at(-1) : null, who = agentName(task.agent), w = chat.rows.wait
  if (w) return <div className="busy"><Mark s="work" /><span>{who}’s servers don’t answer</span><small>{left > 900 ? `tries again in ${took(left)}` : 'tries again now'}</small></div>
  // A command that can write waits for this.
  const k = task.keeping
  if (k) return <div className="busy"><Mark s="work" /><span>Keeping a copy of your files first{k.of > 0 && `, ${k.done.toLocaleString('en')} of ${k.of.toLocaleString('en')}`}</span></div>
  if (chat.rows.sums) return <div className="busy"><Mark s="work" /><span>{who} sums up older messages, to make room</span><small><Timer from={task.since} /></small></div>
  // The agent waits for its subagents, or has answered while they go on: the line about them says it.
  if (task.subagents > 0 && (l?.k === 'foot' || it?.k === 'helper')) return null
  const shown = (l?.k === 'say' && l.live) || (it && ((it.k === 'step' || it.k === 'helper') ? it.state === 'run' : it.k === 'think' && it.live))
  // What it last said it does. A step that runs has its own mark and its own time, so then it's only the words. It stays while the steps of it run, and goes when the turn ends. All of it is in the folded work.
  const said = task.agent === 'claude' ? noteOf(chat.rows.list) : null
  if (said) return <div className="busy said">{shown ? <i /> : <Mark s="work" />}<span key={said} dir="auto" title={said}>{inline(said)}</span>{!shown && <small><Timer from={task.since} /></small>}</div>
  return <div className="busy">{!shown && <><Mark s="work" /><span>{task.state === 'starting' ? `Starting ${who}` : `${who} is thinking`}</span><small><Timer from={task.since} /></small></>}</div>
}
/// The list the agent made for itself. One line, and all of it after a click.
function Todo({ task, chat }: { task: Task; chat: Chat }) {
  useSignal(chat.signal)
  const [open, setOpen] = useState(false), all = chat.rows.todo, n = all.filter((x) => x.state === 'done').length
  if (!busy(task) || all.length < 2 || n === all.length) return null
  const at = all.find((x) => x.state === 'doing') ?? all.find((x) => x.state === 'open')
  return <div className="todo">
    <button type="button" className="line" aria-expanded={open} title={at?.text} onClick={() => setOpen(!open)}><Ring p={(n / all.length) * 100} /><span className="line-t" dir="auto">{at?.text}</span><span className="line-r">{n} of {all.length} done</span><Icon n="chevron-right" z={14} className="tw" /></button>
    {open && <ol>{all.map((x, i) => <li key={i} className={x.state}>{x.state === 'done' ? <Icon n="check" z={14} /> : x.state === 'doing' ? <Mark s="work" /> : <i />}<span dir="auto">{x.text}</span></li>)}</ol>}
  </div>
}

/// A move to another agent that waits: when it happens, and a way to take it back.
function Moving({ task }: { task: Task }) {
  const [busy, once] = useOnce(), m = task.moving
  if (!m) return null
  const words = `Moves to ${agentName(m.agent)} ${movingWhen(m, task.agent)}`
  return <div className="queue still"><div className="q held moving"><Icon n="clock" z={13} /><span title={words}>{words}</span><B k="gho" h={24} off={busy} onClick={() => once(() => tell({ cmd: 'task.move.cancel', args: { task: task.id } }))}>Don’t move</B></div></div>
}
function Queue({ task, chat }: { task: Task; chat: Chat }) {
  useSignal(chat.signal)
  // Until the engine agrees, the new order is only here.
  const [order, setOrder] = useState<string[] | null>(null), [lift, setLift] = useState<string | null>(null), list = useRef<HTMLDivElement>(null)
  const all = order ? order.flatMap((id) => task.queue.find((q) => q.id === id) ?? []).concat(task.queue.filter((q) => !order.includes(q.id))) : task.queue
  // A message that already stands in the chat isn't waiting anymore.
  const first = firstOf(task, chat), queue = all.filter((q) => q !== first && !chat.mine.some((m) => !m.waits && m.text === q.text)), soonest = chat.mine.filter((m) => m.waits && !queue.some((q) => q.text === m.text))
  if (!queue.length && !soonest.length) return null
  const run = busy(task) || task.state === 'question', groups = run ? [queue.filter((q) => q.when !== 'when_done'), queue.filter((q) => q.when === 'when_done')] : [queue]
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
  const row = (q: Queued, g: Queued[]) => <Waiting key={q.id} task={task} q={q} run={busy(task)} lift={lift === q.id} grip={g.length > 1 ? <button type="button" className="b gho only grab" aria-label="Move, with the arrow up and down" title="Drag to move" onPointerDown={drag(q, g)} onKeyDown={(e) => {
    const d = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0, to = g.indexOf(q) + d
    if (d) { e.preventDefault(); e.stopPropagation(); if (to >= 0 && to < g.length) { send(q.id, tells(q.id, g, to)); speak(`Now number ${to + 1} of ${g.length}`) } }
  }}><svg aria-hidden className="i" width="14rem" height="14rem" viewBox="0 0 14 14" fill="currentColor">{[3.5, 7, 10.5].map((y) => [5, 9].map((x) => <circle key={x + ' ' + y} cx={x} cy={y} r="1" />))}</svg></button> : null} />
  const name = (n: number) => (!run ? count(queue.length + soonest.length, 'queued message') : n ? 'When it’s done' : task.state === 'question' ? 'After the question' : 'After this step')
  // While nothing runs, these messages are what happens next, so what you can do with them stays in view.
  return <div className={cx('queue', !run && 'still')} ref={list}>{groups.map((g, n) => (g.length > 0 || (!n && soonest.length > 0)) && <section key={n}><h3>{name(n)}</h3>{g.map((q) => row(q, g))}{!n && soonest.map((m) => <div className="q soon" key={m.key}><span dir="auto">{m.text || count(m.files.length, 'file')}</span></div>)}</section>)}</div>
}
const Scheduled = lazy(() => import('./schedule-row'))
// A window handover only copies the composer. Keep dirty rows here until their
// edits are saved, explicitly discarded or recovered after a row replacement.
const editing = new Map<object, string>()
export const editingQueue = (id: string) => {
  for (const task of editing.values()) if (task === id) return true
  return false
}
function Waiting({ task, q, run, grip, lift }: { task: Task; q: Queued; run: boolean; grip: ReactNode; lift: boolean }) {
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
        say('Couldn’t save your changes. Copy them from this chat before closing the window')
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
  return <div className={cx('q', lift && 'lift', (held || q.schedule) && 'held')} data-q={q.id} ref={pen}>{grip}<span title={q.text} dir="auto">{q.text || count(q.files.length, 'file')}</span>{q.text && q.files.length > 0 && <small>{count(q.files.length, 'file')}</small>}
    {held && <small className="q-when" title={held}><Icon n="clock" z={12} />{held.split(', when')[0]}</small>}
    {q.schedule ? <Suspense fallback={null}><Scheduled task={task} q={q} busy={busy} /></Suspense> : held ? <B k="gho" h={24} off={busy} onClick={release}>{!run ? 'Send now' : q.when === 'when_done' ? 'Send when done' : 'Send after this step'}</B> : <B k="gho" h={24} off={busy} onClick={() => once(() => tell({ cmd: 'queue.promote', args: { task: task.id, queued: q.id } }))}>{run ? 'Interrupt and send' : 'Send only this'}</B>}
    <B k="gho" h={24} icon="pencil" lab="Edit" data-pen off={busy} onClick={() => setEdit(q.text)} /><B k="gho" h={24} icon="x" lab="Remove" off={busy} onClick={() => once(off)} /></div>
}

export function ChatView({ id }: { id: string }) {
  const now = useTask(id), kept = useRef<Task | null>(null)
  // A card whose file isn't there yet, in the first second or on a slow disk: the chat stays as it was, and then moves once.
  const there = useThere(now?.question ? QuestionCard : now?.state === 'stopped' || now?.state === 'failed' ? HaltCard : null)
  if (there || !now || kept.current?.id !== id) kept.current = there ? now ?? null : null
  const task = kept.current
  if (now && !task) return <div className="chat"><div className="chat-mid loading" /></div>
  return task ? <Open key={task.chat} task={task} /> : <div className="empty">This task is gone.</div>
}
function Open({ task }: { task: Task }) {
  const chat = chatOf(task), turn = useRef(0), u = useUi(), { on } = useCol(), api = useRef<Asking | null>(null)
  const [sheet, setSheet] = useState(false), [slow, setSlow] = useState(false), file = useOpened(task)
  // A changed setting shows at once. When the engine says no, the old one is back.
  const [want, setWant] = useState<Partial<Choice>>({}), [backing, once] = useOnce()
  useSignal(chat.signal)
  useEffect(() => { void chat.load(); const t = setTimeout(() => setSlow(true), 300); return () => clearTimeout(t) }, [chat])
  useEffect(() => { const f = () => { if (document.hasFocus()) { readTo(task); if (task.state === 'ready') looked(task) } }; f(); addEventListener('focus', f); return () => removeEventListener('focus', f) }, [task.seq, task.state])
  useEffect(() => setSheet(false), [task.question?.id])
  useEffect(() => { if (!on || task.works !== 'alone' || task.deleted) return; const f = (p: string) => { giveDropped(task, p); return true }; drop.folder = f; return () => { if (drop.folder === f) drop.folder = undefined } }, [on, task.id, task.works, task.deleted])
  const panel = on && (medium() ? u.over === 'panel' : u.panel), beside = panel && (tabs.of.get(task.id) ?? 'changes') === 'changes', run = busy(task), q = task.question, halted = task.state === 'stopped' || task.state === 'failed'
  const list = chat.rows.list, last = list.findLast((r) => r.k === 'me'), cut = list.findLast((r) => r.k === 'work')
  const it = cut?.k === 'work' ? cut.items.findLast((x) => x.k === 'step') : null, doing = it?.k === 'step' && it.state === 'cut' ? doingOf(it.step.kind, it.step.file) : null
  const who = agentName(task.agent), asks = q && task.setup?.ask?.question === q.id ? task.setup.ask : null; useGivenOf(q)
  // Right after an answer the card goes, and the chat above would slide down under your mouse, Undo with it.
  // The box keeps the card's height for a moment, so Undo stays where you saw it, and a next card takes that place.
  const dock = useRef<HTMLDivElement>(null), tall = useRef(0), hold = useRef(0), askedRef = useRef('')
  useLayoutEffect(() => {
    const d = dock.current; if (!d) return
    const was = tall.current, now = d.offsetHeight
    // In a short window the question can fill the chat. Release its space so the answer and Undo can appear.
    if (q?.id !== askedRef.current && askedRef.current && !q && was > now && canUndo() && d.parentElement!.clientHeight - was >= 120 * scale()) {
      d.style.minHeight = `${was}px`; clearTimeout(hold.current)
      hold.current = window.setTimeout(() => { d.style.minHeight = ''; tall.current = d.offsetHeight }, 1200)
    } else if (q && d.style.minHeight) { clearTimeout(hold.current); d.style.minHeight = '' }
    askedRef.current = q?.id ?? ''; if (!d.style.minHeight) tall.current = d.offsetHeight
  })
  useEffect(() => () => clearTimeout(hold.current), [])
  const hint = asks ? `Say more, ${who} reads it when it starts` : q ? (q.kind === 'plan' ? 'Or say what should be different' : q.kind === 'choice' && q.parts[partOf(q)]?.free ? (q.parts[partOf(q)].answers.some((a) => a.id !== 'decline' && a.id !== 'skip') ? 'Or type your own answer' : 'Type your answer') : 'Or say something else') : run ? `Say more while ${who} works` : task.state === 'merging' ? 'Go on as soon as it’s merged' : task.state === 'merged' ? `What’s next? ${who} goes on from the newest ${intoOf(task)}` : `Message ${who}, @ for a file, / for a command`
  // With the sidebar on the right the changes stand on the left, also in the page, so that Tab goes the way you see.
  const right = useSettings().sidebar === 'right', side = panel && <Panel task={task} open={file}>{sheet && q ? <Sheet><Details task={task} q={q} close={() => setSheet(false)} /></Sheet> : openOf(task.id).list && <Sheet key="subs"><Suspense fallback={null}><Subs task={task} close={() => hideSubs(task.id)} /></Suspense></Sheet>}</Panel>
  const sub = openOf(task.id).chat
  return (
    <>
      {right && side}
      {sub ? <div className="chat" data-part="chat"><Suspense fallback={null}><SubView key={sub} task={task} id={sub} List={List} /></Suspense></div> : <div className="chat" data-part="chat">
        {chat.state === 'ready' ? <List key={chat.id + scale()} chat={chat} task={task} /> : <div className="chat-mid loading">{chat.problem ? <div className="empty"><p>{chat.problem.text}</p><B onClick={() => void chat.load()}>Try again</B></div> : slow && <div className="ghosts" role="img" aria-label="Loading"><i /><i /><i /></div>}</div>}
        <div className="dock" data-part="box" ref={dock}>
          {chat.state === 'ready' && <><Todo task={task} chat={chat} /><Busy task={task} chat={chat} /></>}
          {!!task.programs?.length && !task.deleted && !task.put.archived && <Suspense fallback={null}><Runs task={task} /></Suspense>}
          {task.subagents > 0 && !task.deleted && <Suspense fallback={null}><SubLine task={task} /></Suspense>}
          {/* With the changes open, the next step stands there. */}
          <Beside task={task} />
          {task.solve && !task.deleted && task.state !== 'merging' && task.state !== 'merged' && task.state !== 'question' ? <Suspense fallback={null}><Clash task={task} beside={beside} /></Suspense> : <NextStep task={task} beside={beside} />}
          {asks && q ? <Suspense fallback={null}><SetupCard key={q.id} task={task} ask={asks} /></Suspense> : q && <QuestionCard key={q.id} task={task} q={q} api={api} details={() => setSheet(!sheet)} />}
          {halted && !moving.has(task.id) && chat.state === 'ready' && <HaltCard key={task.since} task={task} undo={last?.k === 'me' ? last.commit : null} doing={doing} why={chat.rows.stopped} />}
          {!task.deleted && <Checking task={task.id} />}
          {task.deleted ? <div className="strip"><Icon n="trash" z={15} /><span>You deleted this task. It stays for 30 days.</span><span className="gap" /><B off={backing} onClick={() => once(() => tell({ cmd: 'task.bring_back', args: { task: task.id } }))}>Bring it back</B></div> : <Composer key={task.id} id={task.id} project={task.project} task={task.id} label={`Message ${who}`} hint={hint} run={run} halts={stoppable(task)} fixed context={task.context} accounts={{ of: (k) => (k === task.agent ? task.account ?? '' : ''), set: (_, account) => going.set({ is: 'hand', task: task.id, account }) }} above={<>{task.project && !task.deleted && !q && <Suspense fallback={null}><Brings project={task.project} task={task.id} /></Suspense>}{!run && (task.put.later || task.put.archived || (task.put.from && !task.put.from.on)) && <Suspense fallback={null}><PutLine task={task} /></Suspense>}<Moving task={task} /><Queue task={task} chat={chat} /></>}
            value={{ agent: task.agent, model: task.model, effort: task.effort, setting: task.setting, ...want }} asks={q && !asks ? { key: `${q.id} ${partOf(q)}`, free: q.kind !== 'permission' && !!q.parts[partOf(q)]?.free } : null}
            set={(c) => {
              const n = ++turn.current; setWant((w) => ({ ...w, ...c }))
              void tell({ cmd: 'task.set', args: { task: task.id, title: null, setting: c.setting ?? null, model: c.model ?? null, effort: c.effort ?? null } }).then((r) => setTimeout(() => { if (n === turn.current) setWant({}) }, r ? 300 : 0))
            }}
            send={async (text, f, when, late, hold) => {
              // An answer is only text. The agent reads a file by its path.
              if (q && api.current && !late && (q.kind !== 'choice' || q.parts[partOf(q)]?.free)) return api.current.words([text, ...f].filter(Boolean).join('\n'))
              const waits = !!hold || (when !== 'now' && (run || !!q)), off = chat.show(text, f, waits), r = await tell({ cmd: 'task.send', args: { task: task.id, text, files: f, when, until: hold?.until ?? null, limit: hold?.limit ?? null } })
              if (r) setTimeout(off, waits ? 400 : 5000); else off()
              return !!r
            }}
            stop={() => void tell({ cmd: 'task.stop', args: { task: task.id } })}
            empty={() => api.current?.enter()} arrows={(d) => api.current?.arrows(d) ?? false}
            last={() => (last?.k === 'me' ? last.text : undefined)} />}
        </div>
      </div>}
      {!right && side}
      {!panel && sheet && q && <Dialog label="Details" close={() => setSheet(false)} className="facts"><Details task={task} q={q} close={() => setSheet(false)} /></Dialog>}
    </>
  )
}
/// A question with several parts: which one is open changes what typed words mean.
const none: Question = { id: '', kind: 'choice', asked: '', parts: [], step: null, steps: [] }
const useGivenOf = (q: Question | null) => void useGiven(q ?? none)
function Sheet({ children }: { children: ReactNode }) {
  const el = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => { move(el.current, [{ opacity: 0, transform: 'translateY(24px)' }, {}], 260) }, [])
  // It starts right under the head of the panel, so that no half line of the changes peeks out above it.
  useLayoutEffect(() => {
    const s = el.current, p = s?.parentElement, h = p?.querySelector<HTMLElement>(':scope > .panel-h')
    if (!s || !h || p!.classList.contains('bare-p')) return
    const fit = () => { s.style.top = `${h.offsetTop + h.offsetHeight + 4}px` }
    fit(); const o = new ResizeObserver(fit); o.observe(h); return () => o.disconnect()
  }, [])
  return <div className="sheet" ref={el}>{children}</div>
}
