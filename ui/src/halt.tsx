import './halt.css'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { asAccount } from './accounts'
import { GUARD, halt, tell, useOnce } from './ask'
import { outOf, UndoTurn } from './ask-more'
import { B, count, Icon, Mark } from './kit/kit'
import { Card } from './kit/more'
import { canUpdate, UpdateIt } from './agent-update'
import { SignB, SignHow, SignMore } from './signin'
import { limited } from './goopen'
import { Linked } from './linked'
import { LimitActs, LimitResetWords, limitWords } from './goopen-chat'
import { agentName, world } from './store'
import type { Task } from './types'
import { act, DUR, go, move, speak, useCol } from './ui'
import { direct, undoWork } from './works'

/// Stopped or failed: what happened, what is kept, and what you can do.
/// `said`: the lines about the stop at the end of the chat, which this card says instead.
export function HaltCard({ task, undo, doing, why, said = [] }: { task: Task; undo: string | null; doing: string | null; why?: string | null; said?: string[] }) {
  const [sure, setSure] = useState(false), [raw, setRaw] = useState(false), since = useRef(performance.now()), el = useRef<HTMLDivElement>(null)
  const fail = task.state === 'failed', who = agentName(task.agent), n = task.lines.files, p = task.problem, waits = task.queue.length
  useLayoutEffect(() => { move(el.current, [{ opacity: 0, transform: 'translateY(10px)' }, {}], DUR.base) }, [])
  const ready = () => performance.now() - since.current > GUARD
  const [going, once] = useOnce(), on = () => { if (ready()) once(() => tell({ cmd: 'task.continue', args: { task: task.id } })) }
  const back = () => { if (direct(task)) undoWork(task, undo); else setSure(!sure) }
  const out = fail && p?.kind === 'signed_out' ? world.agents.filter((a) => a.kind === task.agent).map((a) => asAccount(a, task.account))[0] : undefined
  const old = fail && p?.kind === 'agent_old' ? world.agents.find((a) => a.kind === task.agent && canUpdate(a)) : undefined
  // Its program is gone, or it can't be updated from here: the page of the agents says how to get it.
  const get = fail && (p?.kind === 'agent_missing' || (p?.kind === 'agent_old' && !old))
  const { on: here } = useCol()
  useLayoutEffect(() => { if (!here) return; act.answer = (i) => { if (!ready()) return; if (i === 0) on(); else if (i === 1 && undo && n) back() }; return () => { act.answer = undefined } })
  useEffect(() => speak(fail ? p?.text ?? 'The task failed' : `${who} stopped`), [])
  const keeps = n ? `${count(n, 'changed file')} ${n === 1 ? 'is' : 'are'} kept.` : 'No files were changed.'
  const title = fail ? p?.text ?? `${who} couldn’t go on` : halt(who, doing, why, p)
  const acts = <>{out && <SignB a={out} then={on} />}{old && <UpdateIt a={old} h={26} words={`Update ${who}`} then={() => void tell({ cmd: 'task.continue', args: { task: task.id } })} />}{get && <B onClick={() => go({ at: 'settings', page: 'agents' })}>Open Agents and models</B>}{limited(task) && <LimitActs task={task} />}<B k="gho" icon={out ? undefined : 'play'} keys="Alt 1" off={going} onClick={on}>{fail ? 'Try again' : 'Continue'}</B>
    {fail && p && (p.kind === 'folder_gone' || p.kind === 'git_missing') && <B k="gho" icon={p.kind === 'folder_gone' ? 'folder' : 'external-link'} aria-haspopup="dialog" onClick={() => outOf(p, task)}>{p.kind === 'folder_gone' ? 'Find the folder' : 'Get Git'}</B>}
    {undo && n > 0 && <span className="drop"><B k="gho" icon="undo-2" keys="Alt 2" data-opens={sure ? 'on' : undefined} aria-haspopup="menu" onClick={back}>Undo this turn</B>{sure && <UndoTurn task={task} commit={undo} files={n} close={() => setSure(false)} />}</span>}
    {fail && p?.detail && <B k="gho" aria-expanded={raw} onClick={() => setRaw(!raw)} after={<Icon n={raw ? 'chevron-down' : 'chevron-right'} z={14} />}>Details</B>}</>
  const words = `${said.map((s) => s.replace(/\.?$/, '. ')).join('')}${limitWords(task)}${keeps}${waits > 0 ? ` ${who} reads your ${waits === 1 ? 'waiting message' : `${waits} waiting messages`} first.` : ''}`
  // Signed out needs the how of the sign-in, so that one stays a card. Everything else is one quiet row above the box.
  if (out) return (
    <div ref={el}>
      <Card mark={<Mark s="fail" z={15} />} title={title} acts={acts}>
        <p><SignHow a={out} /></p><SignMore a={out} />
        <p>It goes on by itself after that. {words}</p>
      </Card>
    </div>
  )
  return (
    <div ref={el} className="strip halt-r" role="group" aria-label={title}>
      {fail ? <Mark s="fail" z={15} /> : <Icon n="pause" z={15} />}
      {/* Why it failed is often also the way out, so it's never cut off. */}
      <span className={fail ? 'halt-t why' : 'halt-t'}><b title={title}><Linked text={title} /></b><small>{limited(task) && <LimitResetWords task={task} />}{words}</small></span>
      <span className="halt-a">{acts}</span>
      {raw && <pre className="raw" tabIndex={0}><Linked text={p?.detail ?? ''} /></pre>}
    </div>
  )
}
