import { useLayoutEffect, useRef, useState } from 'react'
import { tell } from './ask'
import { giveBack } from './composer'
import { B, clock, Mark } from './kit/kit'
import { CopyB } from './md'
import { agentName, busy, type Chat, type Mine, world } from './store'
import type { Problem } from './types'
import { act, move, say, speak } from './ui'
import './unsent.css'

/// A message of yours that couldn't be sent, under it in the chat instead of a note that covers the text: why, how often
/// it was tried, and Retry, Edit, Copy and Remove. The agent hasn't got it, so a Retry can't make it read twice.
export function NotSent({ m, chat }: { m: Mine; chat: Chat }) {
  const [going, setGoing] = useState(false), el = useRef<HTMLDivElement>(null), f = m.failed!
  const task = world.tasks.get(chat.task), who = task ? agentName(task.agent) : 'The agent'
  useLayoutEffect(() => { move(el.current, [{ opacity: 0, transform: 'translateY(-4px)' }, {}], 220) }, [])
  const retry = async () => {
    if (going) return
    setGoing(true)
    let why: Problem | null = null
    const t = world.tasks.get(chat.task), when = t && (busy(t) || t.state === 'question') ? (m.when === 'now' ? 'after_step' : m.when ?? 'after_step') : 'now'
    const r = await tell({ cmd: 'task.send', args: { task: chat.task, text: m.text, files: m.files, when, until: null, limit: null } }, undefined, (p) => { why = p })
    setGoing(false)
    if (r) { chat.unsent(null, m); const off = chat.show(m.text, m.files, when !== 'now'); setTimeout(off, when === 'now' ? 5000 : 400); speak('Sent'); return }
    if (why) { const now = new Date().toISOString(); chat.unsent({ ...m, failed: { why: (why as Problem).text, tries: f.tries + 1, last: now } }, m); speak('Not sent again. ' + (why as Problem).text) }
  }
  const edit = () => {
    if (!giveBack(chat.task, m.text, m.files)) { say('Couldn’t put it in the box. Copy it first'); return }
    chat.unsent(null, m); act.focus?.()
  }
  const tries = f.tries === 1 ? `Tried at ${clock(f.last)}.` : `Tried ${f.tries} times, last at ${clock(f.last)}.`
  return <div className="ns" ref={el} role="group" aria-label="Not sent">
    <p className="ns-t"><Mark s="fail" z={14} /><b>Couldn’t send. {f.why.replace(/\.$/, '')}.</b></p>
    <p className="ns-s">{tries} {who} didn’t get it, so Retry sends it once. Your words stay here until you send them.</p>
    <div className="ns-a">
      <B k="pri" icon="retry" off={going} onClick={() => void retry()}>{going ? 'Sending…' : 'Retry'}</B>
      <B k="gho" icon="pencil" onClick={edit}>Edit</B>
      <CopyB lab="Copy the message" word text={() => m.text} h={28} />
      <B k="gho" className="ns-x" onClick={() => { chat.unsent(null, m); speak('Removed') }}>Remove</B>
    </div>
  </div>
}
