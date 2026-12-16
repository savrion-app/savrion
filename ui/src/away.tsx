import { useEffect, useRef, useState } from 'react'
import { tell } from './ask'
import { B } from './kit/kit'
import { chatOf, useSignal } from './store'
import type { Question, Task } from './types'
import { say } from './ui'

/// For when you're not there, in Full access: nothing stands still, and nothing is gone.

/// Under a question: the agent decides it after a while. Whoever types or clicks is there, and then it waits.
export default function Countdown({ task, q }: { task: Task; q: Question }) {
  const chat = chatOf(task), el = useRef<HTMLParagraphElement>(null); useSignal(chat.signal)
  const e = chat.events.findLast((x) => x.type === 'question.waits' && x.data.question === q.id), until = e?.type === 'question.waits' ? e.data.until : null
  const [, tick] = useState(0), told = useRef(false)
  const stay = () => { if (told.current) return; told.current = true; void tell({ cmd: 'question.wait', args: { task: task.id, question: q.id } }).then((r) => { if (!r) told.current = false }) }
  useEffect(() => {
    if (!until) return
    const t = setInterval(() => tick((n) => n + 1), 1000), card = el.current?.closest('.card')
    document.addEventListener('keydown', stay); card?.addEventListener('pointerdown', stay)
    return () => { clearInterval(t); document.removeEventListener('keydown', stay); card?.removeEventListener('pointerdown', stay) }
  }, [until])
  if (!until) return null
  const left = Math.max(0, Math.ceil((Date.parse(until) - Date.now()) / 1000))
  // Read once and not every second.
  return <p ref={el} className="away" role="timer" aria-live="off"><span>Nobody there? Then the agent decides this itself in <b>{left >= 60 ? '1 minute' : `${left} ${left === 1 ? 'second' : 'seconds'}`}</b></span><B k="gho" h={26} onClick={stay}>Wait for me</B></p>
}

const flat = (p: string) => p.replace(/\\/g, '/').toLowerCase()
/// Back where it was, also while the agent works. Never over something that is there now: then the engine says so.
export async function putBack(task: string, paths: string[]) {
  const r = await tell({ cmd: 'held.read', args: {} }); if (!r || r.is !== 'held') return false
  const mine = r.held.filter((h) => h.task === task && paths.some((p) => flat(h.path) === flat(p) || flat(h.path).endsWith('/' + flat(p))))
  if (!mine.length) { say('It isn’t there anymore. You put it back or deleted it before'); return true }
  for (const h of mine) if (!await tell({ cmd: 'held.back', args: { id: h.id } })) return false
  say(mine.length === 1 ? 'It’s back where it was' : `${mine.length} are back where they were`); return true
}
