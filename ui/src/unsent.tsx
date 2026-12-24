import { useLayoutEffect, useRef, useState } from 'react'
import { tell, unanswered } from './ask'
import { number } from './once'
import { giveBack } from './composer'
import { B, clock, Mark } from './kit/kit'
import { CopyB } from './md'
import { agentName, busy, type Chat, type Mine, world } from './store'
import type { Problem } from './types'
import { act, DUR, move, say, speak } from './ui'
import './unsent.css'

/// A message of yours that couldn't be sent, under it in the chat instead of a note that covers the text: why, how often
/// it was tried, and Retry, Edit, Copy and Remove. The agent hasn't got it, so a Retry can't make it read twice.
/// After a restart in the middle of the send nobody can tell yet: then it says so, and Retry first looks whether it arrived.
export function NotSent({ m, chat }: { m: Mine; chat: Chat }) {
  const [going, setGoing] = useState(false), el = useRef<HTMLDivElement>(null), f = m.failed!
  const task = world.tasks.get(chat.task), who = task ? agentName(task.agent) : 'The agent'
  useLayoutEffect(() => { move(el.current, [{ opacity: 0, transform: 'translateY(-4px)' }, {}], DUR.base) }, [])
  const retry = async () => {
    if (going) return
    setGoing(true)
    let it = m
    // The engine knows its number, so it can't go twice, and nothing has to be looked up first.
    if (m.failed?.unsure && !(m.send && world.once)) {
      const read = await chat.recheck(), now = chat.mine.find((x) => x.key === m.key)
      if (!now) { say('It was sent already. It’s in the chat'); return }
      if (!read || now.failed?.unsure) { setGoing(false); say('Savrion can’t check yet whether it was sent. Try again in a moment', { bad: true }); return }
      it = now
    }
    let why: Problem | null = null
    const t = world.tasks.get(chat.task), when = t && (busy(t) || t.state === 'question') ? (it.when === 'now' ? 'after_step' : it.when ?? 'after_step') : 'now'
    // It shows as sent at once, so that the real one can take its place even when it comes before the answer.
    const send = world.once ? m.send ?? number() : undefined, off = chat.show(it.text, it.files, when !== 'now', undefined, send), shown = chat.mine.at(-1)!
    chat.unsent(null, it)
    const r = await tell({ cmd: 'task.send', args: { task: chat.task, text: it.text, files: it.files, when, until: null, limit: null, ...(send && { send }) } }, undefined, (p) => { why = p })
    setGoing(false)
    if (r) { setTimeout(off, send && chat.has(send) ? 0 : when === 'now' ? 5000 : 400); speak('Sent'); return }
    const no = why as Problem | null, unsure = unanswered(no), now = new Date().toISOString()
    chat.unsent({ ...shown, waits: false, when: it.when, failed: { why: no?.text ?? it.failed!.why, tries: it.failed!.tries + 1, last: now, ...(unsure && { unsure }) } }, shown)
    speak(unsure ? 'Not confirmed as sent. Savrion restarted' : 'Not sent again. ' + (no?.text ?? ''))
  }
  const edit = () => {
    if (!giveBack(chat.task, m.text, m.files, false, true)) { say('Couldn’t put it in the box. Copy it first', { bad: true }); return }
    chat.unsent(null, m); act.focus?.()
  }
  const tries = f.tries === 1 ? `Tried at ${clock(f.last)}.` : `Tried ${f.tries} times, last at ${clock(f.last)}.`
  return <div className="ns" ref={el} role="group" aria-label={f.unsure ? 'Not confirmed as sent' : 'Not sent'}>
    <p className="ns-t"><Mark s={f.unsure ? 'warn' : 'fail'} z={14} /><b>{f.unsure ? 'Not confirmed as sent.' : `Couldn’t send. ${f.why.replace(/\.$/, '')}.`}</b></p>
    <p className="ns-s">{tries} {f.unsure ? 'Savrion restarted while sending it, so it may have arrived. ' + (m.send && world.once ? 'Retry can’t send it twice.' : 'Retry checks the chat first, so it isn’t sent twice.') : `${who} didn’t get it, so Retry sends it once. Your words stay here until you send them.`}</p>
    <div className="ns-a">
      <B k="pri" icon="retry" off={going} onClick={() => void retry()}>{going ? 'Sending…' : 'Retry'}</B>
      <B k="gho" icon="pencil" onClick={edit}>Edit</B>
      <CopyB lab="Copy the message" word text={() => m.text} h={28} />
      <B k="gho" className="ns-x" onClick={() => { chat.unsent(null, m); speak('Removed') }}>Remove</B>
    </div>
  </div>
}
