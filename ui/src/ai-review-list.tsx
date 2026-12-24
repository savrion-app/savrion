import './ai-review.css'
import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { answerWords, asks, catchUp, type Done, fixWords, look, lookers, lookOf, mark, sLooks, stopLook, weightName, whereOf } from './ai-review'
import { tell, useOnce } from './ask'
import { AgentLogo, B, count, cx, Icon, Mark, Menu } from './kit/kit'
import { base } from './kit/more'
import { Markdown } from './md'
import { shown, shownName } from './shown'
import { agentName, busy, useSignal, useWorld } from './store'
import type { ReviewFinding, Task } from './types'
import { say, speak } from './ui'

/// "Get a second opinion": an agent of your choice looks for mistakes and gives a list. Nothing changes until you say so.
/// `state`: the changes on the screen. `jump`: shows that line, or null when that file isn't in the list.
export function AiReviewPart({ task, state, jump }: { task: Task; state: string; jump: (f: ReviewFinding) => (() => void) | null }) {
  useWorld(); useSignal(sLooks)
  // Where the menu stands in the window. In the list it would be cut off, because the list scrolls.
  const [menu, setMenu] = useState<{ left: number; top: number } | null>(null), [open, setOpen] = useState(true), [going, once] = useOnce()
  const { by, kept, said } = lookOf(task.id), who = agentName(task.agent), waits = busy(task) || task.state === 'question' || task.state === 'merging'
  useEffect(() => { void catchUp(task.id) }, [task.id])
  const button = useRef<HTMLSpanElement>(null), show = () => { button.current?.scrollIntoView({ block: 'nearest' }); const b = button.current?.getBoundingClientRect(); if (b) setMenu({ left: b.left, top: b.bottom + 8 }) }
  // From Search and the message box: the question who looks, at once.
  useEffect(() => { if (asks.task !== task.id) return; asks.task = null; if (!by && !waits) show() })
  // For who doesn't look at the list: that it's there.
  const was = useRef(by)
  useEffect(() => { if (was.current && !by) { speak(said ?? (kept ? heading(kept.review.findings.length, !!kept.review.text) : '')); if (!said) setOpen(true) } was.current = by }, [by])
  const r = kept?.review, all = r?.findings ?? [], done = kept?.done ?? {}, left = all.map((_, i) => i).filter((i) => !done[i])
  const agents = lookers(task)
  const send = (text: string, which: number[]) => once(async () => {
    const ok = await tell({ cmd: 'task.send', args: { task: task.id, text, files: [], when: 'after_step' } })
    if (!ok) return
    mark(task.id, which, 'sent'); say(`Sent to ${who}`)
  })
  const ignore = (i: number) => { mark(task.id, [i], 'ignored'); say('Ignored', { undo: () => mark(task.id, [i], null) }) }
  const start = <span ref={button} className="drop"><B k={r ? 'gho' : 'def'} icon={r ? 'refresh-cw' : 'bot'} off={waits} title={waits ? `Waits until ${who} is done` : 'An agent looks for mistakes in these changes'} aria-haspopup="menu" aria-expanded={!!menu} data-opens={menu ? 'on' : undefined} onClick={() => (menu ? setMenu(null) : show())}>{r ? 'Get another opinion' : 'Get a second opinion'}</B>
    {menu && createPortal(<Menu className="at ai-who" style={menu} label="Which agent looks?" close={() => setMenu(null)} head={<div className="menu-h">Which agent looks?</div>}
      items={agents.map((a) => ({ t: agentName(a.kind), sub: a.kind === task.agent ? 'It made these changes' : undefined, lead: <AgentLogo a={a.kind} z={16} />, do: () => void look(task, a.kind) }))}
      foot={<p className="menu-f">{agents.length ? 'This uses that agent’s plan, or its key if you pay per use. It gets the changes and what you asked for. It only reads, and changes nothing.' : 'No agent is ready for this. Sign in to one in Settings, Agents and models.'}</p>} />, document.querySelector('.app') ?? document.body)}</span>
  if (by) return <section className="ai-r" aria-label="Second opinion"><p className="ai-now" role="status"><Mark s="work" /><span>{agentName(by)} looks at the changes</span></p><div className="ai-acts"><B icon="stop" onClick={() => stopLook(task.id)}>Stop</B></div></section>
  if (!r) return <section className="ai-r" aria-label="Second opinion">{said && <p className="ai-say" role="status">{said}</p>}<div className="ai-acts">{start}</div></section>
  return <section className="ai-r" aria-label="Second opinion">
    <button type="button" className="nav quiet" aria-expanded={open} onClick={() => setOpen(!open)}><Icon n="chevron-right" className="tw" /><span>{heading(all.length, !!r.text)}</span><small>{agentName(r.agent)}</small></button>
    {open && <>
      {said && <p className="ai-say" role="status">{said}</p>}
      {r.state !== state && <p className="ai-say">The files changed after this opinion, so a line can be somewhere else now.</p>}
      {r.text && <><p className="ai-say">There was no list in its answer. This is what it said:</p><div className="ai-text"><Markdown text={shown(r.text)} /></div></>}
      {all.length > 0 && <ol className="ai-l">{all.map((f, i) => <Found key={i} f={f} done={done[i]} go={jump(f)} off={going || waits} who={who} fix={() => send(fixWords(r.agent, [f]), [i])} ignore={() => ignore(i)} again={() => mark(task.id, [i], null)} />)}</ol>}
      {r.left_out.length > 0 && <p className="ai-say" title={r.left_out.map(shownName).join('\n')}>Not looked at: {r.left_out.slice(0, 3).map((x) => shownName(base(x))).join(', ')}{r.left_out.length > 3 && ` and ${count(r.left_out.length - 3, 'more', 'more')}`}. They can hold keys, or aren’t text.</p>}
      {(left.length > 0 || r.text) && <p className="ai-say">Fixing sends a message to {who}, which uses its plan.</p>}
      <div className="ai-acts">
        {left.length > 1 && <B icon="undo-2" off={going || waits} title={waits ? `Waits until ${who} is done` : undefined} onClick={() => send(fixWords(r.agent, left.map((i) => all[i])), left)}>Fix all {left.length}</B>}
        {r.text && <B icon="undo-2" off={going || waits} onClick={() => send(answerWords(r.agent, r.text!), [])}>Send this to {who}</B>}
        {start}</div>
    </>}
  </section>
}
const heading = (n: number, words: boolean) => (words ? 'Its answer' : n ? `${count(n, 'thing')} found` : 'Nothing to fix')

function Found({ f, done, go, off, who, fix, ignore, again }: { f: ReviewFinding; done?: Done; go: (() => void) | null; off: boolean; who: string; fix: () => void; ignore: () => void; again: () => void }) {
  const at = whereOf(f), name = shownName(base(f.file)) + (f.line ? `:${f.line}` : '')
  return <li className={cx('ai-f', done && 'done')} data-weight={f.weight}>
    <span className="ai-h"><b><Icon n={f.weight === 'high' ? 'triangle-alert' : f.weight === 'medium' ? 'eye' : 'minus'} z={13} />{weightName[f.weight]}</b>
      {go ? <button type="button" className="more" title={`Show ${at}`} onClick={go}><code>{name}</code></button> : <code title={at}>{name}</code>}</span>
    <p>{shown(f.text)}</p>
    {done ? <span className="ai-d">{done === 'sent' ? `Sent to ${who}` : 'Ignored'}<button type="button" className="more" onClick={again}>{done === 'sent' ? 'Show the buttons again' : 'Undo'}</button></span>
      : <span className="ai-b"><B h={26} off={off} title={off ? `Waits until ${who} is done` : undefined} aria-label={`Fix this, ${at}`} onClick={fix}>Fix this</B><B k="gho" h={26} aria-label={`Ignore, ${at}`} onClick={ignore}>Ignore</B></span>}
  </li>
}
