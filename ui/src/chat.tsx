import { Suspense, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import { SetupCard } from './setup-open'
import { type Asking, canUndo, doingOf, HaltCard, NextStep, partOf, QuestionCard, tell, unanswered, useGiven, useOnce } from './ask'
import { number, sendOnce } from './once'
import { Busy, Ghosts, History, Moving, Panel, Sheet, Todo, Under } from './chat-parts'
export { Busy, editing, editingQueue, History, Todo, Under } from './chat-parts'
import { lastOf } from './cancelled'
import { agentTerm } from './interm-open'
import { type Choice, Composer } from './composer'
import { B, Dialog, Icon } from './kit/kit'
import { Details, useOpened } from './panel'
import { type Row, stopLines } from './rows'
import { agentName, busy, type Chat, chatOf, isEarly, notSuggested, stoppable, drop, sTerms, suggested, useSignal, useTask } from './store'
import { intoOf } from './tasks'
import { useSettings } from './theme'
import { Beside } from './where'
import { giveDropped, moving } from './works'
import { Runs } from './runs-open'
import { later, part, piece, useThere } from './part'
import { hideSubs, openOf, showAside } from './subagents-open'
import type { Problem, Question, Task } from './types'
import { going } from './going'
import { Checking } from './start-recovery'
import { ToastSlot } from './frame'
import { looked, medium, readTo, scale, speak, tabs, useCol, useUi } from './ui'

// What shows the subagents comes when there are any.
const Clash = part(() => import('./clash').then((m) => m.ClashCard))
// The chat in the agent's own terminal, when you chose that.
const InTerm = part(() => import('./interm').then((m) => m.InTerm))
const Aside = part(() => import('./aside').then((m) => m.Aside))
const PutLine = part(() => import('./later').then((m) => m.PutLine)), SubLine = part(() => import('./subagents-line').then((m) => m.SubLine)), Subs = part(() => import('./subagents-panel').then((m) => m.SubsPanel)), SubView = part(() => import('./subagents-panel').then((m) => m.SubView))

/// Set by the list of the open chat for Find: goes to a row, opens what is folded without moving your place, and says how far down a row is.
export const finds: { chat: { to: (i: number) => void; open: (f: () => void) => void; at: (i: number) => number } | null } = { chat: null }

function List(props: { chat: Chat; task: Task }) {
  const [Content, show] = useState(() => History.list)
  const [failed, fail] = useState(false)
  useLayoutEffect(() => {
    if (Content || failed) return
    let active = true
    void History.read().then(c => { if (active) show(() => c) }, () => { if (active) fail(true) })
    return () => { active = false }
  }, [Content, failed])
  if (failed) return <div className="chat-mid"><div className="empty" role="alert"><p>Couldn’t load the chat history.</p><B onClick={() => fail(false)}>Try again</B></div></div>
  const loading = <div className="chat-mid loading" role="status" aria-label="Loading chat"><Ghosts chat={props.chat} /></div>
  return Content ? <Suspense fallback={loading}><Content {...props} /></Suspense> : loading
}
/// The message a new task begins with, while its copy is being made ready.
const Brings = later(() => import('./brought').then((m) => ({ default: m.BroughtLine })))
export const firstOf = (t: Task, c: Chat) => (c.state === 'ready' && (t.setup?.running || t.setup?.ask || (t.state === 'starting' && t.queue[0]?.until == null && !t.queue[0]?.schedule)) && !c.rows.list.some((r) => r.k === 'me') ? t.queue[0] ?? null : null)
/// Between two steps nothing else moves, so this says that the agent is busy.
/// The list the agent made for itself. One line, and all of it after a click.

/// A move to another agent that waits: when it happens, and a way to take it back.
/// While this computer has no internet. Read after the chat: nothing waits for it.
const Offline = piece<{ task: Task }>(() => import('./offline').then((m) => m.Offline))
/// A chat whose first message waits until its agent is ready.
const Early = piece<{ id: string }>(() => import('./early').then((m) => m.Early))
export const ChatView = ({ id }: { id: string }) => isEarly(id) ? <Early id={id} /> : <Real id={id} />
function Real({ id }: { id: string }) {
  const now = useTask(id), kept = useRef<Task | null>(null)
  // A card whose file isn't there yet, in the first second or on a slow disk: the chat stays as it was, and then moves once.
  const there = useThere(now?.question ? QuestionCard : now?.state === 'stopped' || now?.state === 'failed' ? HaltCard : null)
  if (there || !now || kept.current?.id !== id) kept.current = there ? now ?? null : null
  const task = kept.current
  if (now && !task) return <div className="chat"><div className="chat-mid loading"><Ghosts chat={chatOf(now)} /></div></div>
  return task ? <Open key={task.chat} task={task} /> : <div className="empty">This task is gone.</div>
}
function Open({ task }: { task: Task }) {
  const chat = chatOf(task), turn = useRef(0), u = useUi(), { on } = useCol(), api = useRef<Asking | null>(null)
  const [sheet, setSheet] = useState(false), file = useOpened(task)
  // A changed setting shows at once. When the engine says no, the old one is back.
  const [want, setWant] = useState<Partial<Choice>>({}), [backing, once] = useOnce()
  const halted = task.state === 'stopped' || task.state === 'failed'
  // Only what this part draws itself: the rows, the line about the work and the queue listen to every word of an answer themselves.
  useSyncExternalStore(chat.signal.sub, () => drawnOf(chat, halted, task.state === 'stopped'))
  useEffect(() => void chat.load(), [chat])
  useEffect(() => { const f = () => { if (document.hasFocus()) { readTo(task); if (task.state === 'ready') looked(task) } }; f(); addEventListener('focus', f); return () => removeEventListener('focus', f) }, [task.seq, task.state])
  useEffect(() => setSheet(false), [task.question?.id])
  useEffect(() => { if (!on || task.works !== 'alone' || task.spot || task.deleted) return; const f = (p: string) => { giveDropped(task, p); return true }; drop.folder = f; return () => { if (drop.folder === f) drop.folder = undefined } }, [on, task.id, task.works, task.deleted])
  // Without a changed file there is no panel yet (`bare` in panelview.tsx), so nothing stands beside the chat.
  const panel = on && (medium() ? u.over === 'panel' : u.panel), beside = panel && (tabs.of.get(task.id) ?? (medium() || task.lines.files ? 'changes' : '')) === 'changes', run = busy(task), q = task.question
  const list = chat.rows.list, last = list.findLast((r) => r.k === 'me'), doing = halted ? doingNow(list) : null
  const who = agentName(task.agent), asks = q && task.setup?.ask?.question === q.id ? task.setup.ask : null; useGivenOf(q)
  // Right after an answer the card goes, and the chat above would slide down under your mouse, Undo with it.
  // The box keeps the card's height for a moment, so Undo stays where you saw it, and a next card takes that place.
  const dock = useRef<HTMLDivElement>(null), tall = useRef(0), hold = useRef(0), askedRef = useRef('')
  useLayoutEffect(() => {
    const d = dock.current; if (!d) return
    const was = tall.current, now = d.offsetHeight
    // In a short window the question can fill the chat. Release its space so the answer and Undo can appear.
    if (q?.id !== askedRef.current && askedRef.current && !q && was > now && canUndo() && d.parentElement!.clientHeight - was >= 120 * scale()) {
      d.style.minHeight = `min(${was}px, 100%)`; clearTimeout(hold.current)
      hold.current = window.setTimeout(() => { d.style.minHeight = ''; tall.current = d.offsetHeight }, 1200)
    } else if (q && d.style.minHeight) { clearTimeout(hold.current); d.style.minHeight = '' }
    askedRef.current = q?.id ?? ''; if (!d.style.minHeight) tall.current = d.offsetHeight
  })
  useEffect(() => () => clearTimeout(hold.current), [])
  const hint = asks ? `Say more, ${who} reads it when it starts` : q ? (q.kind === 'plan' ? 'Or say what should be different' : q.kind === 'choice' && q.parts[partOf(q)]?.free ? (q.parts[partOf(q)].answers.some((a) => a.id !== 'decline' && a.id !== 'skip') ? 'Or type your own answer' : 'Type your answer') : 'Or say something else') : run ? `Say more while ${who} works` : task.state === 'merging' ? 'Go on as soon as it’s merged' : task.state === 'merged' ? `What’s next? ${who} goes on from the newest ${intoOf(task)}` : `Message ${who}, @ for a file, / for a command`
  const s = useSettings(), guess = s.suggest && !run && !q && task.state !== 'merging' ? suggested.get(task.id) : undefined
  // With the sidebar on the right the changes stand on the left, also in the page, so that Tab goes the way you see.
  const right = s.sidebar === 'right', side = panel && <Panel task={task} open={file}>{sheet && q ? <Sheet><Details task={task} q={q} close={() => setSheet(false)} /></Sheet> : openOf(task.id).aside ? <Sheet key="aside"><Suspense fallback={null}><Aside task={task} close={() => showAside(task.id, false)} /></Suspense></Sheet> : openOf(task.id).list && <Sheet key="subs"><Suspense fallback={null}><Subs task={task} close={() => hideSubs(task.id)} /></Suspense></Sheet>}</Panel>
  useSignal(sTerms); const sub = openOf(task.id).chat, own = agentTerm(task.id)
  return (
    <>
      {right && side}
      {sub ? <div className="chat" data-part="chat"><Suspense fallback={null}><SubView key={sub} task={task} id={sub} List={List} /></Suspense></div> : own ? <div className="chat" data-part="chat"><Suspense fallback={null}><InTerm key={own.id} task={task} term={own} /></Suspense></div> : <div className="chat" data-part="chat">
        {chat.state === 'ready' ? <List key={chat.id + scale()} chat={chat} task={task} /> : <div className="chat-mid loading">{chat.problem ? <div className="empty"><p>{chat.problem.text}</p><B onClick={() => void chat.load()}>Try again</B></div> : <Ghosts chat={chat} />}</div>}
        <div className="dock" data-part="box" ref={dock}>
          <ToastSlot />
          {/* The agent's own steps stand in the changes when those are open beside the chat; otherwise as one line at the end of it. */}
          {chat.state === 'ready' && <>{!beside && <Todo task={task} chat={chat} />}<Busy task={task} chat={chat} /></>}
          {!!task.programs?.length && !task.deleted && !task.put.archived && <Suspense fallback={null}><Runs task={task} /></Suspense>}
          {task.subagents > 0 && !task.deleted && <Suspense fallback={null}><SubLine task={task} /></Suspense>}
          {/* With the changes open, the next step stands there. */}
          <Beside task={task} />
          {task.solve && !task.deleted && task.state !== 'merging' && task.state !== 'merged' && task.state !== 'question' ? <Suspense fallback={null}><Clash task={task} beside={beside} /></Suspense> : <NextStep task={task} beside={beside} />}
          {asks && q ? <Suspense fallback={null}><SetupCard key={q.id} task={task} ask={asks} /></Suspense> : q && <QuestionCard key={q.id} task={task} q={q} api={api} details={() => setSheet(!sheet)} />}
          {halted && !moving.has(task.id) && chat.state === 'ready' && <HaltCard key={task.since} task={task} undo={last?.k === 'me' ? last.commit : null} doing={doing} why={chat.rows.stopped} said={task.state === 'stopped' ? list.slice(stopLines(list)).flatMap((r) => (r.k === 'line' && r.soft !== 'You stopped it' ? [[r.soft, r.text].filter(Boolean).join(' ')] : [])) : []} />}
          {!task.deleted && <Checking task={task.id} />}
          {!task.deleted && <Offline task={task} />}
          {task.deleted ? <div className="strip"><Icon n="trash" z={15} /><span>You deleted this task. It stays for 30 days.</span><span className="gap" /><B off={backing} onClick={() => once(() => tell({ cmd: 'task.bring_back', args: { task: task.id } }))}>Bring it back</B></div> : <Composer key={task.id} id={task.id} project={task.project} task={task.id} label={`Message ${who}`} hint={hint} run={run} halts={stoppable(task)} fixed context={task.context} accounts={{ of: (k) => (k === task.agent ? task.account ?? '' : ''), set: (_, account) => going.set({ is: 'hand', task: task.id, account }) }} above={<>{task.project && !task.deleted && !q && <Suspense fallback={null}><Brings project={task.project} task={task.id} /></Suspense>}{!run && (task.put.later || task.put.archived || (task.put.from && !task.put.from.on)) && <Suspense fallback={null}><PutLine task={task} /></Suspense>}<Moving task={task} /></>}
            value={{ agent: task.agent, model: task.model, effort: task.effort, setting: task.setting, ...want }} asks={q && !asks ? { key: `${q.id} ${partOf(q)}`, free: q.kind !== 'permission' && !!q.parts[partOf(q)]?.free, takes: q.kind !== 'choice' || !!q.parts[partOf(q)]?.free } : null}
            set={(c) => {
              const n = ++turn.current; setWant((w) => ({ ...w, ...c }))
              void tell({ cmd: 'task.set', args: { task: task.id, title: null, setting: c.setting ?? null, model: c.model ?? null, effort: c.effort ?? null } }).then((r) => setTimeout(() => { if (n === turn.current) setWant({}) }, r ? 300 : 0))
            }}
            send={async (text, f, when, late, hold) => {
              // An answer is only text. The agent reads a file by its path.
              if (q && api.current && !late && (q.kind !== 'choice' || q.parts[partOf(q)]?.free)) return api.current.words([text, ...f].filter(Boolean).join('\n'))
              // A message that couldn't be saved stays in the chat, with Retry and Copy, and the box is free. Not one with a time.
              let why: Problem | null = null
              const waits = !!hold || (when !== 'now' && (run || !!q)), n = hold ? undefined : number(), off = chat.show(text, f, waits, when, n), shown = chat.mine.at(-1)!, r = hold ? await sendOnce({ task: task.id, text, files: f, when, until: hold.until ?? null, limit: hold.limit ?? null }) : await tell({ cmd: 'task.send', args: { task: task.id, text, files: f, when, until: null, limit: null, ...(n && { send: n }) } }, undefined, (p) => { why = p })
              if (r) setTimeout(off, waits ? 400 : 5000)
              else if (why) {
                // After a restart nobody can tell yet whether it arrived. The card says so, and looks before a Retry.
                const no = why as Problem, unsure = unanswered(no), now = new Date().toISOString()
                chat.unsent({ ...shown, waits: false, when, failed: { why: no.text, tries: 1, last: now, ...(unsure && { unsure }) } }, shown); speak(unsure ? 'Not confirmed as sent. Savrion restarted' : 'Not sent. ' + no.text); return true
              }
              else off()
              return !!r
            }}
            stop={() => void tell({ cmd: 'task.stop', args: { task: task.id } })}
            offer={guess ? { text: guess, drop: () => notSuggested(task.id) } : null}
            under={!task.deleted && <Under task={task} />}
            empty={() => api.current?.enter()} arrows={(d) => api.current?.arrows(d) ?? false}
            last={(n) => lastOf(chat, n)} />}
        </div>
      </div>}
      {!right && side}
      {!panel && sheet && q && <Dialog label="Details" close={() => setSheet(false)} className="facts"><Details task={task} q={q} close={() => setSheet(false)} /></Dialog>}
    </>
  )
}
/// What was cut off when the work stopped.
const doingNow = (list: Row[]) => { const cut = list.findLast((r) => r.k === 'work'), it = cut?.k === 'work' ? cut.items.findLast((x) => x.k === 'step') : null; return it?.k === 'step' && it.state === 'cut' ? doingOf(it.step.kind, it.step.file) : null }
/// Everything of the chat that the open task draws outside of its rows. The same text means nothing to draw again, also while an answer streams in.
function drawnOf(chat: Chat, halted: boolean, stopped: boolean) {
  const base = `${chat.state}\n${chat.problem?.text ?? ''}`
  if (!halted || chat.state !== 'ready') return base
  const list = chat.rows.list, last = list.findLast((r) => r.k === 'me')
  return JSON.stringify([base, last?.key, last?.k === 'me' ? last.commit : null, doingNow(list), chat.rows.stopped, stopped ? list.slice(stopLines(list)).map((r) => r.key) : null])
}
/// A question with several parts: which one is open changes what typed words mean.
const none: Question = { id: '', kind: 'choice', asked: '', parts: [], step: null, steps: [] }
const useGivenOf = (q: Question | null) => void useGiven(q ?? none)
