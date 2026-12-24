import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { inline } from './linked'
import { tell, useLeft, useOnce } from './ask'
import { B, Icon, Mark, took } from './kit/kit'
import { Ring } from './kit/more'
import { Timer } from './row-tools'
import { noteOf } from './rows'
import { agentName, busy, type Chat, useSignal } from './store'
import { startsAt } from './spots'
import type { Task } from './types'
import { DUR, move } from './ui'
import { movingWhen } from './usage'

/// What the agent plans to do, while it works: one line, all steps after a click.
export function Todo({ task, chat }: { task: Task; chat: Chat }) {
  useSignal(chat.signal)
  const [open, setOpen] = useState(false), all = chat.rows.todo, n = all.filter((x) => x.state === 'done').length
  if (!busy(task) || all.length < 2 || n === all.length) return null
  const at = all.find((x) => x.state === 'doing') ?? all.find((x) => x.state === 'open')
  return <div className="todo">
    <button type="button" className="line" aria-expanded={open} title={at?.text} onClick={() => setOpen(!open)}><Ring p={(n / all.length) * 100} /><span className="line-t" dir="auto">{at?.text}</span><span className="line-r">{n} of {all.length} done</span><Icon n="chevron-right" z={14} className="tw" /></button>
    {open && <ol>{all.map((x, i) => <li key={i} className={x.state}>{x.state === 'done' ? <Icon n="check" z={14} /> : x.state === 'doing' ? <Mark s="work" /> : <i />}<span dir="auto">{x.text}</span></li>)}</ol>}
  </div>
}
/// A question over the panel in a medium window.
export function Sheet({ children }: { children: ReactNode }) {
  const el = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => { move(el.current, [{ opacity: 0, transform: 'translateY(24px)' }, {}], DUR.slow) }, [])
  // It starts right under the head of the panel, so that no half line of the changes peeks out above it.
  useLayoutEffect(() => {
    const s = el.current, p = s?.parentElement, h = p?.querySelector<HTMLElement>(':scope > .panel-h')
    if (!s || !h || p!.classList.contains('bare-p')) return
    const fit = () => { s.style.top = `${h.offsetTop + h.offsetHeight + 4}px` }
    fit(); const o = new ResizeObserver(fit); o.observe(h); return () => o.disconnect()
  }, [])
  return <div className="sheet" ref={el}>{children}</div>
}
/// For how many whole minutes nothing came from the agent. An answer can stay away without an error, so the line says it.
const QUIET = 3
function useQuiet(chat: Chat): number {
  const [n, setN] = useState(0)
  useEffect(() => {
    let last = Date.now()
    const off = chat.signal.sub(() => { last = Date.now(); setN(0) }), t = setInterval(() => setN(Math.floor((Date.now() - last) / 60_000)), 5000)
    return () => { off(); clearInterval(t) }
  }, [chat])
  return n
}
/// What the agent does right now, in one line above the box.
export function Busy({ task, chat }: { task: Task; chat: Chat }) {
  useSignal(chat.signal)
  const left = useLeft(chat.rows.wait?.next ?? undefined), quiet = useQuiet(chat)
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
  // The turn has ended, and the task says so a moment later: this line goes together with the steps, so the chat moves once.
  // Not when a message of yours goes next: then the work goes on, and that message stays where it is.
  if (l?.k === 'foot' && !chat.rows.turnFrom && task.state === 'working' && !task.queue.some((q) => !q.schedule && q.until == null)) return null
  const shown = (l?.k === 'say' && l.live) || (it && ((it.k === 'step' || it.k === 'helper') ? it.state === 'run' : it.k === 'think' && it.live))
  if (!shown && quiet >= QUIET) return <div className="busy"><Mark s="work" /><span>{who} has said nothing for {quiet} minutes</span><small>You can wait, or stop it and try again</small></div>
  // What it last said it does. A step that runs has its own mark and its own time, so then it's only the words. It stays while the steps of it run, and goes when the turn ends. All of it is in the folded work.
  const said = task.agent === 'claude' ? noteOf(chat.rows.list) : null
  if (said) return <div className="busy said">{shown ? <i /> : <Mark s="work" />}<span key={said} dir="auto" title={said}>{inline(said)}</span>{!shown && <small><Timer from={task.since} /></small>}</div>
  return <div className="busy">{!shown && <><Mark s="work" /><span>{task.state === 'starting' ? startsAt(task) ?? `Starting ${who}` : `${who} is thinking`}</span><small><Timer from={task.since} /></small></>}</div>
}
/// A task that moves to another agent when this one's limit is near.
export function Moving({ task }: { task: Task }) {
  const [busy, once] = useOnce(), m = task.moving
  if (!m) return null
  const words = `Moves to ${agentName(m.agent)} ${movingWhen(m, task.agent)}`
  return <div className="queue still"><div className="q held moving"><Icon n="clock" z={13} /><span title={words}>{words}</span><B k="gho" h={24} off={busy} onClick={() => once(() => tell({ cmd: 'task.move.cancel', args: { task: task.id } }))}>Don’t move</B></div></div>
}
