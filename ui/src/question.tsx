import { lazy, Suspense, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { asked } from './answers'
import { allOf, alone, type Asking, GUARD, partOf, tell, toTool, useGiven } from './ask'
import { AskedBy, type PlanEdit, planEdits, planOf, type PlanStep, sPlan, usePlanEdit } from './ask-more'
import { going } from './going'
import { B, count, cx, Icon, Mark } from './kit/kit'
import { Card } from './kit/more'
import { Linked } from './linked'
import { stepsOf } from './plain'
import { shown } from './shown'
import { agentName, shell } from './store'
import type { Given, Question, Task } from './types'
import { act, DUR, go, move, nextTask, speak, useCol, waitingTasks } from './ui'
import { FromNowOn, MoreLines, useSeen, Wants } from './wants'
import { shortcutLabel } from './command'

/// The card in which an agent asks something: a permission, a choice or a plan.

const Countdown = lazy(() => import('./away'))
const editCount = (e: PlanEdit) => e.out.size + [...e.notes.entries()].filter(([i, t]) => t.trim() && !e.out.has(i)).length
/// Your remarks as one message, so the agent can make a new plan.
function planWords(steps: PlanStep[], e: PlanEdit) {
  // A title in backticks is already marked off, and stays code in the chat. Other titles get quotes.
  const q = (t: string) => (t.includes('`') ? t : `“${t}”`)
  const lines = steps.flatMap((s, i) => (e.out.has(i) ? [`- Leave out step ${i + 1}, ${q(s.title)}.`] : e.notes.get(i)?.trim() ? [`- Step ${i + 1}, ${q(s.title)}: ${e.notes.get(i)!.trim()}`] : []))
  return lines.length ? `Change the plan before you start:\n${lines.join('\n')}` : ''
}
export function QuestionCard({ task, q, details, api }: { task: Task; q: Question; details: (() => void) | null; api: { current: Asking | null } }) {
  const [given, setGiven] = useGiven(q), part = partOf(q), p = q.parts[part]
  const first = Math.max(0, p.answers.findIndex((a) => a.main))
  const [pick, setPick] = useState(first), [many, setMany] = useState<Set<string>>(new Set()), [sent, setSent] = useState(false), lock = useRef(false)
  const since = useRef(performance.now()), el = useRef<HTMLDivElement>(null)
  const perm = q.kind === 'permission', seen = useSeen(perm, () => { since.current = performance.now() }), { blind, showAll } = seen
  useLayoutEffect(() => { since.current = performance.now(); setPick(first); setMany(new Set()) }, [part])
  useLayoutEffect(() => { move(el.current, [{ opacity: 0, transform: 'translateY(10px)' }, {}], DUR.base) }, [])
  useEffect(() => speak(`${task.asked_by ? `The subagent ${task.asked_by.title}` : agentName(task.agent)} asks: ${p.title}`), [part])
  const isPlan = q.kind === 'plan', steps = useMemo(() => (isPlan ? planOf(p.line ?? '')?.steps ?? [] : []), [q.id]), [pe] = usePlanEdit(q.id), edits = isPlan ? editCount(pe) : 0
  // A picture of what an answer would look like, when the agent gives one. Only from the copy of the task, through pics.ts.
  const pics = perm ? [] : p.answers.map((a) => (a.picture ? shell()?.picture(a.picture, task.id) ?? null : null)), drawn = pics.some(Boolean) || (!perm && p.answers.some((a) => a.preview))
  const list = drawn || !perm && (p.many || p.answers.length > 2 || p.answers.some((a) => a.label.length > 40 || (a.line?.length ?? 0) > 40))
  const ready = () => !lock.current && performance.now() - since.current > GUARD

  const give = async (g: Given) => {
    if (lock.current) return false
    // At a limit of yours: you choose the agent first, and the move answers it.
    if (task.capped?.question === q.id && g.answers[0] === 'other') { going.set({ is: 'hand', task: task.id }); return false }
    const all = allOf(q, given, g)
    if (all.length < q.parts.length) { setGiven(all); return true }
    lock.current = true; setSent(true)
    const r = await tell({ cmd: 'task.answer', args: { task: task.id, question: q.id, given: all } })
    if (r) toTool(q, g)
    if (!r) { lock.current = false; setSent(false) } else if (isPlan) { planEdits.delete(q.id); sPlan.fire() }
    return !!r
  }
  const answer = (i: number) => {
    // With remarks on the plan, the first answer sends them, and the second starts it as it is.
    if (isPlan && edits) { if (!ready()) return; if (i === 0) return void give({ answers: [], text: planWords(steps, pe) }); i = 0 }
    if (isPlan && i === p.answers.length) return notYet()
    const a = p.answers[i]
    if (!a || !ready()) return
    if (perm && blind && i < p.answers.length - 1) return showAll()
    if (p.many && !alone(a.id)) setMany((m) => { const n = new Set(m); if (!n.delete(a.id)) n.add(a.id); return n })
    else void give({ answers: [a.id], text: null })
  }
  const { on } = useCol()
  const go2 = () => { if (p.many && many.size && ready()) void give({ answers: [...many], text: null }) }
  useLayoutEffect(() => {
    // A permission has two keys, yes for once and no, also when there are more answers behind the arrow.
    if (on) act.answer = (n) => answer(perm && p.answers.length > 2 ? (n === 1 ? p.answers.length - 1 : n ? -1 : 0) : n)
    api.current = {
      pick,
      // The arrows choose between answers, but never for a permission: that needs its own key or a click.
      arrows: (d) => { if (!list) return false; setPick((x) => (x + d + p.answers.length) % p.answers.length); return true },
      enter: () => { if (perm || !ready()) return; if (p.many) { if (many.size) go2(); else answer(pick) } else if (p.answers.length) answer(pick) },
      // Words are an answer to a question, and a wish for a plan. For a permission they always mean no.
      words: (text) => (sent ? Promise.resolve(false) : give({ answers: [], text: isPlan ? [planWords(steps, pe), text].filter(Boolean).join('\n\n') : text })),
    }
    return () => { if (on) act.answer = undefined; api.current = null }
  })

  const asksFor = useMemo(() => stepsOf(q), [q])
  /// The plan stays as it is and waits here. You go on with what else needs you.
  const notYet = () => { if (waitingTasks().some((t) => t.id !== task.id)) nextTask(); else go({ at: 'overview' }) }
  const more2 = details && <><span className="gap" /><B k="gho" onClick={details} after={<Icon n="chevron-right" z={14} />}>Details</B></>
  const who = agentName(task.agent)
  const acts = perm ? (() => {
    // Both answers are grey: nothing here should look like the one to take. Extra answers of an agent stay behind the arrow.
    const [a, ...rest] = p.answers, no = rest.at(-1), mid = rest.slice(0, -1)
    return <>
      <MoreLines seen={seen} />
      {/* Until all of it was in view, the first answer opens the rest, by a click and by its key alike. */}
      {a && <span className="split"><B keys="Alt 1" className={blind ? 'read-first' : undefined} icon={blind ? 'chevron-down' : undefined} onClick={() => answer(0)}>{blind ? 'Read the rest first' : a.label}</B><FromNowOn mid={mid} off={blind} take={(i) => answer(i + 1)} /></span>}
      {no && <B keys="Alt 2" onClick={() => answer(p.answers.length - 1)}>{no.label}</B>}
      {more2}
    </>
  })() : isPlan && edits ? <><B k="pri" icon="message-square" keys="Alt 1" onClick={() => answer(0)}>Send {count(edits, 'change')}</B><B icon="play" keys="Alt 2" onClick={() => answer(1)}>Start as it is</B></>
    : list ? (p.many || part > 0 ? <>{p.many && <B k="pri" off={!many.size} onClick={go2} keys="Enter">{many.size ? `Choose ${many.size === 1 ? 'this one' : `these ${many.size}`}` : 'Choose at least one'}</B>}{part > 0 ? <Back /> : more2}</> : more2 || null)
    : <>{p.answers.map((a, i) => <span key={a.id} className="pick2"><B k={a.main ? 'pri' : 'def'} icon={a.id === 'start' && q.kind === 'plan' ? 'play' : undefined} keys={`Alt ${i + 1}`} onClick={() => answer(i)}>{a.label}</B>
        {!isPlan && (a.main || a.line) && <small>{a.main ? `${who} suggests this` : shown(a.line!)}</small>}</span>)}
      {isPlan && <B keys={`Alt ${p.answers.length + 1}`} title="The plan waits here. You go on with what else needs you" onClick={notYet}>Not yet</B>}
      {part > 0 ? <Back /> : more2}</>
  function Back() { return <><span className="gap" /><B k="gho" icon="arrow-left" onClick={() => setGiven(given.slice(0, -1))}>Back</B></> }

  const title = q.kind === 'plan' ? asked(q) : p.title
  return (
    <div ref={el} className={sent ? 'sent' : undefined}>
      <Card mark={<Mark s="ask" z={15} />} title={title} n={q.parts.length > 1 ? `${part + 1} of ${q.parts.length}` : undefined} acts={acts}>
        <AskedBy t={task} />
        {asksFor.length > 0 && <Wants steps={asksFor} who={agentName(task.agent)} seen={seen} />}
        {p.line && q.kind !== 'plan' && <p className="ask-p"><Linked text={p.line} /></p>}
        {isPlan && <p>{edits ? `${count(edits, 'change')} to the plan, not sent yet. ${agentName(task.agent)} makes a new plan with ${edits === 1 ? 'it' : 'them'}.` : steps.length ? 'Nothing has changed yet. Comment on a step or leave one out, or say below what should be different.' : 'Nothing has changed yet.'}</p>}
        {list && <div className={cx('answers', drawn && 'pics')} role={p.many ? 'group' : 'radiogroup'} aria-label={p.title}>{p.answers.map((a, i) => (
          <button key={a.id} type="button" role={!p.many ? 'radio' : alone(a.id) ? undefined : 'checkbox'} aria-checked={!p.many ? i === pick : alone(a.id) ? undefined : many.has(a.id)} className={cx('answer', i === pick && 'on')} onPointerEnter={() => setPick(i)} onFocus={() => setPick(i)} onClick={() => answer(i)}>
            {drawn && <span className={cx('apic', !pics[i] && a.preview && 'txt')} aria-hidden={(!a.preview || !!pics[i]) || undefined}>{pics[i] ? <img src={pics[i]!} alt="" draggable={false} /> : a.preview ? <pre dir="ltr">{shown(a.preview)}</pre> : <i>No picture</i>}</span>}
            {p.many && !alone(a.id) && <i className={cx('tick', many.has(a.id) && 'in')}>{many.has(a.id) && <Icon n="check" z={12} />}</i>}
            <span><b>{a.label}{a.main && <em>{agentName(task.agent)} suggests this</em>}</b>{a.line && <small>{a.line}</small>}</span><kbd>{i === pick && !p.many ? 'Enter' : i < 9 ? shortcutLabel(`Alt ${i + 1}`) : ''}</kbd>
          </button>))}</div>}
        {q.kind === 'choice' && task.setting === 'on_its_own' && !task.capped && <Suspense><Countdown task={task} q={q} /></Suspense>}
      </Card>
    </div>
  )
}
