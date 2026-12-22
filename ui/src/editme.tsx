import { useEffect, useRef, useState } from 'react'
import { tell, useOnce } from './ask'
import { giveBack } from './composer'
import { Chips } from './files'
import { B, count, Mark } from './kit/kit'
import { going } from './goopen'
import { editing, type Editing } from './goopen-chat'
import { shown } from './shown'
import { agentName, ask, busy, useSignal, useTask } from './store'
import { bindingOf, pressedKeys, settings } from './theme'
import type { BackLook, Problem, Task } from './types'
import { act, say, speak } from './ui'
import './editme.css'

/// `openAt`: the list stays where it is while the field grows, so nothing moves away from under your mouse.
type Opens = (f: () => void) => void
/// Your own earlier message in its own place, to change it and send it again. Sending goes back to it first, the same way as "Go back
/// to this message": what came after leaves the chat and is kept, so one click brings it back.
export function EditMe({ id, openAt }: { id: string; openAt: Opens }) { const t = useTask(id); useSignal(editing.s); const it = editing.all.get(id); return t && it ? <Edit task={t} it={it} openAt={openAt} /> : null }
/// `it`: what you typed stands outside of this row, because a row that scrolls out of view isn't drawn anymore.
function Edit({ task, it, openAt }: { task: Task; it: Editing; openAt: Opens }) {
  const put = (c: Partial<typeof it>) => editing.set(task.id, { ...it, ...c })
  const [look, setLook] = useState<BackLook | null>(null), [wrong, setWrong] = useState<Problem | null>(null), [newer, setNewer] = useState(false), [on, once] = useOnce(), el = useRef<HTMLTextAreaElement>(null)
  useEffect(() => { if (it.seen) return; it.seen = true; const e = el.current!; e.focus({ preventScroll: true }); e.setSelectionRange(e.value.length, e.value.length) }, [])
  // It's taller than the message was, and once more when it says what would change. All of it comes into view then. A frame later than
  // the first one, because the list measures it after that, and may go to its end once more.
  const field = useRef<HTMLDivElement>(null), told = !!look || !!wrong
  useEffect(() => { let f = requestAnimationFrame(() => { f = requestAnimationFrame(() => { if (field.current?.contains(document.activeElement)) field.current.scrollIntoView({ block: 'nearest' }) }) }); return () => cancelAnimationFrame(f) }, [told])
  // While the agent works the list of files grows, so it's looked at again when that ends.
  const works = busy(task)
  useEffect(() => { let here = true; ask({ cmd: 'task.back.look', args: { task: task.id, message: it.message } }).then((r) => { if (here && r.is === 'back') openAt(() => { setLook(r.look); setWrong(null) }) }, (p: Problem) => here && openAt(() => setWrong(p))); return () => { here = false } }, [works, task.lines.files, it.message])
  const all = look?.undo ? [...look.undo.back, ...look.undo.part] : [], files = it.back && all.length > 0, some = !!it.text.trim() || it.files.length > 0, after = (look?.messages ?? 1) - 1, who = agentName(look?.agent ?? task.agent)
  const end = () => { editing.set(task.id, null); setTimeout(() => act.focus?.()) }
  const cancel = () => { if (it.text !== it.was) say('Your message stays as it was', { undo: () => editing.set(task.id, { ...it, seen: false }) }); end() }
  const send = () => { if (look && some) once(async () => {
    const r = await tell({ cmd: 'task.back', args: { task: task.id, message: it.message, files, seen: all, leave: [] } })
    if (r?.is === 'back') { setLook(r.look); setNewer(true); return }
    if (r?.is !== 'task') return
    end()
    // The chat is back at this point now. If the new words can't go, they are in the box and nothing is lost.
    if (await tell({ cmd: 'task.send', args: { task: task.id, text: it.text.trim(), files: it.files, when: 'now' } })) speak('Your changed message is sent')
    else giveBack(task.id, it.text, it.files)
  }) }
  // The same words at the end of the chat, as from the box: nothing leaves the chat. While the agent works, what you chose for Enter counts.
  const anew = () => { if (some) once(async () => {
    end()
    if (await tell({ cmd: 'task.send', args: { task: task.id, text: it.text.trim(), files: it.files, when: settings.enter === 'done' ? 'when_done' : 'after_step' } })) speak('Sent as a new message')
    else giveBack(task.id, it.text, it.files)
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
        <B k="gho" h={24} aria-haspopup="dialog" onClick={() => { editing.set(task.id, null); going.set({ is: 'back', task: task.id, message: it.message, text: it.text, files: it.files }) }}>Which files</B></div>
        : look.stay && task.lines.files > 0 && <p>{shown(look.stay)}</p>}</>}</div>
    <div className="fr-eb"><B k="gho" h={28} onClick={cancel}>Cancel</B><B k="gho" h={28} off={!some || on} title="At the end of the chat. Nothing leaves it" onClick={anew}>Send as a new message</B><B k="pri" h={28} icon="arrow-up" off={!look || !some || on} onClick={send}>{look?.busy ? 'Stop and send' : 'Send'}</B></div>
  </div>
}
