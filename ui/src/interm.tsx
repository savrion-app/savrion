import { useEffect, useRef, useState } from 'react'
import { back, looksBusy } from './interm-go'
import { agentTerm } from './interm-open'
import { B, Dialog, Icon, Mark } from './kit/kit'
import { shownName } from './shown'
import { agentName, hears } from './store'
import { Pane } from './term'
import type { Change, Task, TermInfo } from './types'
import { act, tabs } from './ui'
import './interm.css'

/// The chat in the agent's own terminal, in the place of the messages and the box. One line says who asks for permission here, and
/// one button goes back. Opened by `toTerm`.
/// What comes back, and no more than is true. `same` is what the agent says itself of the chat that is open in it.
export const comesBack = (same: boolean | null | undefined) => same ? 'What you say here comes back in the chat.'
  : same === false ? 'This is another chat now, and it doesn’t come back.' : 'This chat comes back, but not another one that you open in it.'

export function InTerm({ task, term }: { task: Task; term: TermInfo }) {
  const who = shownName(agentName(task.agent)), at = useRef<number[]>([]), [ask, setAsk] = useState(false)
  useEffect(() => { const f = (c: Change | null) => { if (c?.is === 'term_output' && c.term === term.id) { at.current.push(Date.now()); if (at.current.length > 40) at.current.splice(0, 20) } }; hears.add(f); return () => { hears.delete(f) } }, [term.id])
  useEffect(() => { tabs.focus = null; return () => { setTimeout(() => { if (!agentTerm(task.id) && (!document.activeElement || document.activeElement === document.body)) act.focus?.() }) } }, [])
  const go = () => { if (term.alive && looksBusy(at.current, Date.now())) setAsk(true); else back(term.id) }
  return <div className="interm">
    <div className="sh"><Pane id={term.id} task={task} on several={false} own /></div>
    <div className="interm-f" role="status">
      {term.alive ? <Icon n="square-terminal" z={15} /> : <Mark s={term.code ? 'fail' : 'ready'} z={13} />}
      <p>{!term.alive ? <>{who} stopped{term.code ? `, with code ${term.code}` : ''}.</> : task.setting === 'on_its_own' ? <><b>{who}’s own terminal, with full access.</b> It doesn’t ask before a step. {comesBack(term.same)}</>
        : <><b>{who}’s own terminal.</b> It asks for permission by its own rules, not by Savrion’s. {comesBack(term.same)}</>}</p>
      <span><B h={30} icon="message-square" onClick={go}>Back to the chat</B></span></div>
    {ask && <Dialog label={`${who} may still be working`} className="ask" close={() => setAsk(false)}><h2>{who} may still be working</h2><p>Going back closes its terminal and stops what it does now.</p>
      <div className="acts"><B data-first h={34} onClick={() => setAsk(false)}>Stay here</B><B k="pri" h={34} onClick={() => { setAsk(false); back(term.id) }}>Go back</B></div></Dialog>}
  </div>
}
