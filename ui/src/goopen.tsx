import { tell } from './ask'
import { giveBack } from './composer'
import { going } from './going'
import type { MenuItem } from './kit/kit'
import type { Row } from './rows'
import { busy, world } from './store'
import type { GoesOn, Task } from './types'
import { openTask, say, speak, view } from './ui'
import { showAside } from './subagents-open'

/// Going back to a message, a new chat from a message, and handing a task to another agent. The windows for it are read when you
/// first need them. What is open lives in going.tsx, which the first screen has.
export { going, type Going } from './going'

type Me = Extract<Row, { k: 'me' }>
export const placed = (t: Task) => (t.works === 'folder' ? 'It works in the same folder, with the files as they are now' : t.works === 'copy' ? 'It has its own copy of the project, with the files from that moment' : 'It has a folder of its own')
/// A new chat that goes on from here. `upto`: a message, and with one of yours its words are in the box of the new chat.
export async function branch(t: Task, upto: string | null, me?: Me) {
  const r = await tell({ cmd: 'task.branch', args: { task: t.id, upto } })
  if (r?.is !== 'task') return
  const n = r.task
  // The reply can come a moment before the task itself. A task that nobody knows has no screen, so you'd land on New task.
  world.tasks.has(n.id) || world.tasks.set(n.id, n)
  if (me) giveBack(n.id, me.text, me.files)
  openTask(n)
  speak(`This is the new chat. ${placed(n)}`)
}
export const limited = (t: Task) => t.state === 'failed' && t.problem?.kind === 'plan_limit'
export const goesOn = (t: Task): GoesOn | null => t.goes_on ?? null
export const setGoesOn = (t: Task, on: boolean) => tell({ cmd: 'task.goes_on', args: { task: t.id, on } })

/// A question about a chat that doesn't disturb it. Only for an agent whose program has a temporary copy for that: see aside.rs.
export const canAside = (t: Task) => (t.agent === 'claude' || t.agent === 'codex' || t.agent === 'fake') && t.seq > 0 && !t.deleted && !t.spot
export function aside(t: Task, text = '') {
  const v = view(); if (!('task' in v) || v.task !== t.id || v.at !== 'chat') openTask(t)
  showAside(t.id)
  if (text) void import('./aside').then((m) => m.askAside(t, text))
}

/// For the menu of a task, the three dots and the right click in a chat.
/// `fork`: false where the menu already has a new chat from one message.
export function goItems(t: Task, fork = true): MenuItem[] {
  // None of these work for a task on another computer or in the cloud.
  if (t.deleted || t.spot || t.state === 'merging') return []
  const said = t.seq > 0
  return [
    ...(said ? [{ t: 'Hand over to another agent…', icon: 'bot', do: () => going.set({ is: 'hand', task: t.id }) } as const] : []),
    ...(canAside(t) ? [{ t: 'Ask on the side', icon: 'message-square', do: () => aside(t) } as const] : []),
    ...(said && fork ? [{ t: 'Continue in a new chat', icon: 'git-branch', do: () => void branch(t, null) } as const] : []),
    ...(t.kept?.length ? [{ t: 'Earlier versions of this chat', icon: 'history', r: t.kept.length, do: () => going.set({ is: 'kept', task: t.id }) } as const] : []),
    ...(busy(t) || t.state === 'question' || t.state === 'stopped' || limited(t) ? [{ t: 'Go on by itself after a limit', icon: t.goes_on ? 'check' : 'clock', on: !!t.goes_on, do: () => void setGoesOn(t, !t.goes_on).then((r) => r && say(t.goes_on ? 'After a limit it waits for you' : 'When a limit starts again, it goes on by itself')) } as const] : []),
  ]
}

