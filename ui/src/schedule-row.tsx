import { useRef } from 'react'
import { B, Icon } from './kit/kit'
import { usePassed } from './schedule-time'
import { localTime, reviewState, scheduleLabel } from './schedule'
import type { Queued, Task } from './types'
import { say } from './ui'

export default function Scheduled({ task, q, busy }: { task: Task; q: Queued; busy: boolean }) {
  const { at, review } = q.schedule!, due = usePassed(at), reviewing = useRef(false)
  const open = async () => {
    if (reviewing.current) return
    reviewing.current = true
    try { await (await import('./schedule-review')).release(task, q) }
    catch { say('Couldn’t open the review. Your message is still here', { bad: true }) }
    finally { reviewing.current = false }
  }
  const state = reviewState(task.state, review)
  if (state === 'busy') return <small className="q-when">Waiting for delivery confirmation</small>
  const time = localTime(new Date(at), 'medium')
  const label = scheduleLabel(review, due, time)
  return <>
    <small className="q-when" title={time}><Icon n="clock" z={12} />{state === 'uncertain' ? 'Delivery uncertain' : label}</small>
    <B k="gho" h={24} off={busy} onClick={open}>Review</B>
  </>
}
