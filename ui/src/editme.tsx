import { useEffect, useRef, useState } from 'react'
import { tell, unanswered, useOnce } from './ask'
import { number } from './once'
import { giveBack } from './composer'
import { changed, editing, type Editing } from './editkept'
import { Chips } from './files'
import { B, count, Mark } from './kit/kit'
import { going } from './goopen'
import { shown } from './shown'
import { agentName, ask, busy, chatOf, useSignal, useTask } from './store'
import { bindingOf, pressedKeys, settings } from './theme'
import type { BackLook, Problem, Task, When } from './types'
import { act, say, speak } from './ui'
import './editme.css'

/// `openAt`: the list stays where it is while the field grows, so nothing moves away from under your mouse.
type Opens = (f: () => void) => void
/// Your own earlier message in its own place, to change it and send it again. Sending goes back to it first, the same way as "Go back
/// to this message": what came after leaves the chat and is kept, so one click brings it back.
export function EditMe({ id, openAt }: { id: string; openAt: Opens }) { const t = useTask(id); useSignal(editing.s); const it = editing.open(id); return t && it ? <Edit task={t} it={it} openAt={openAt} /> : null }
/// `it`: what you typed stands outside of this row, because a row that scrolls out of view isn't drawn anymore.
function Edit({ task, it, openAt }: { task: Task; it: Editing; openAt: Opens }) {
  const put = (c: Partial<typeof it>) => editing.set(task.id, { ...it, ...c })
  const [look, setLook] = useState<BackLook | null>(null), [wrong, setWrong] = useState<Problem | null>(null), [newer, setNewer] = useState(false), [on, once] = useOnce(), el = useRef<HTMLTextAreaElement>(null)
  useEffect(() => editing.away(task.id, false), [])
  useEffect(() => { if (it.seen) return; it.seen = true; const e = el.current!; e.focus({ preventScroll: true }); e.setSelectionRange(e.value.length, e.value.length) }, [])
  // It's taller than the message was, and once more when it says what would change. All of it comes into view then. A frame later than
  // the first one, because the list measures it after that, and may go to its end once more.
  const field = useRef<HTMLDivElement>(null), told = !!look || !!wrong
  useEffect(() => { let f = requestAnimationFrame(() => { f = requestAnimationFrame(() => { if (field.current?.contains(document.activeElement)) field.current.scrollIntoView({ block: 'nearest' }) }) }); return () => cancelAnimationFrame(f) }, [told])
  // While the agent works the list of files grows, so it's looked at again when that ends.
  const works = busy(task)
  useEffect(() => { let here = true; ask({ cmd: 'task.back.look', args: { task: task.id, message: it.message } }).then((r) => { if (here && r.is === 'back') openAt(() => { setLook(r.look); setWrong(null) }) }, (p: Problem) => here && openAt(() => setWrong(p))); return () => { here = false } }, [works, task.lines.files, it.message])
  const all = look?.undo ? [...look.undo.back, ...look.undo.part] : [], files = it.back && all.length > 0, some = !!it.text.trim() || it.files.length > 0, after = (look?.messages ?? 1) - 1, who = agentName(look?.agent ?? task.agent)
  const end = () => { editing.done(task.id, it.message); setTimeout(() => act.focus?.()) }
  const cancel = () => { if (changed(it)) say('Your message stays as it was', { undo: () => editing.set(task.id, { ...it, seen: false }) }); end() }
  /// If the new words can't go, they are in the box and nothing is lost. Without an answer, because Savrion restarted, they may have
  /// arrived. Then they stand in the chat as a message that isn't confirmed, whose Retry looks first, so they can't go twice.
  const says = async (t: Task, when: When, done: string) => {
    const chat = chatOf(t), text = it.text.trim(), at = new Date().toISOString(), seq = chat.state === 'ready' ? chat.events.at(-1)?.seq ?? -1 : undefined, queued = t.queue.map((q) => q.id), send = number()
    let lost: Problem | null = null
    if (await tell({ cmd: 'task.send', args: { task: t.id, text, files: it.files, when, ...(send && { send }) } }, undefined, (p) => { if (unanswered(p)) lost = p; else say(p.text, { bad: true }) })) speak(done)
    else if (lost) { chat.unsent({ key: 'edit ' + at, ...(send && { send }), text, files: it.files, at, waits: false, when, seq, queued, failed: { why: (lost as Problem).text, tries: 1, last: new Date().toISOString(), unsure: true } }); speak('Not confirmed as sent. Savrion restarted') }
    else giveBack(t.id, it.text, it.files)
  }
  const send = () => { if (look && some) once(async () => {
    const r = await tell({ cmd: 'task.back', args: { task: task.id, message: it.message, files, seen: all, leave: [] } })
    if (r?.is === 'back') { setLook(r.look); setNewer(true); return }
    if (r?.is !== 'task') return
    end()
    // The chat is back at this point now.
    await says(r.task, 'now', 'Your changed message is sent')
  }) }
  // The same words at the end of the chat, as from the box: nothing leaves the chat. While the agent works, what you chose for Enter counts.
  const anew = () => { if (some) once(async () => {
    end()
    await says(task, settings.enter === 'done' ? 'when_done' : 'after_step', 'Sent as a new message')
  }) }
  return <div ref={field} className="bubble fr-ed me-ed" role="group" aria-label="Edit your message">
    <Chips files={it.files} remove={(f) => { put({ files: it.files.filter((x) => x !== f) }); el.current?.focus() }} />
    <textarea ref={el} dir="auto" aria-label="Your message" value={it.text} onChange={(e) => put({ text: e.target.value })} onKeyDown={(e) => {
      if (e.nativeEvent.isComposing) return
      // The key you chose for sending also sends here, and Ctrl Enter does anyway.
      const k = pressedKeys(e.nativeEvent)
      if (k === (bindingOf('send') || 'Enter') || k === 'Ctrl Enter') { e.preventDefault(); e.stopPropagation(); send() } else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); cancel() }
    }} />
    <div className="me-ed-n" role="status">{wrong ? <p>{shown(wrong.text)}</p> : !look ? <p><Mark s="work" />Looking at what would change</p> : <>
      <p>{newer ? 'More files changed in the meantime. Look again, and then send. ' : ''}{after > 0 ? `The answer and ${count(after, 'message')} after it leave the chat.` : 'The answer to it leaves the chat.'} You can bring that back with one click.{look.busy ? ` ${agentName(task.agent)} stops first.` : ''}{look.forgets === 'told' ? ` ${who} begins a new session with what was said until here.` : ''}</p>
      {look.notes.map((x) => <p key={x}>{shown(x)}</p>)}
      {all.length > 0 ? <div className="me-ed-f"><label><input type="checkbox" checked={it.back} onChange={() => put({ back: !it.back })} />{`Also put ${count(all.length, 'file')} back to how ${all.length === 1 ? 'it was' : 'they were'} then`}</label>
        <B k="gho" h={24} aria-haspopup="dialog" onClick={() => going.set({ is: 'back', task: task.id, message: it.message, text: it.text, files: it.files })}>Which files</B></div>
        : look.stay && task.lines.files > 0 && <p>{shown(look.stay)}</p>}</>}</div>
    <div className="fr-eb"><B k="gho" h={28} onClick={cancel}>Cancel</B><B k="gho" h={28} off={!some || on} title="At the end of the chat. Nothing leaves it" onClick={anew}>Send as a new message</B><B k="pri" h={28} icon="arrow-up" off={!look || !some || on} onClick={send}>{look?.busy ? 'Stop and send' : 'Send'}</B></div>
  </div>
}
