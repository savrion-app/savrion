import { lazy, Suspense } from 'react'
import { tell } from './ask'
import { giveBack } from './composer'
import type { MenuItem } from './kit/kit'
import type { Row } from './rows'
import { busy, Signal, useSignal } from './store'
import type { GoesOn, Task } from './types'
import { openTask, say, speak } from './ui'

/// Going back to a message, a new chat from a message, and handing a task to another agent. The windows for it are read when you
/// first need them.

export type Going = { is: 'back'; task: string; message: string; text: string; files: string[] } | { is: 'kept'; task: string } | { is: 'hand'; task: string; /** The same agent with this account. */ account?: string }
export const going = { it: null as Going | null, s: new Signal(), set(x: Going | null) { this.it = x; this.s.fire() } }
const Window = lazy(() => import('./goback').then((m) => ({ default: m.GoWindow })))
export function GoHost() { useSignal(going.s); return going.it ? <Suspense fallback={null}><Window key={JSON.stringify(going.it)} /></Suspense> : null }

type Me = Extract<Row, { k: 'me' }>
export const placed = (t: Task) => (t.works === 'folder' ? 'It works in the same folder, with the files as they are now' : t.works === 'copy' ? 'It has its own copy of the project, with the files from that moment' : 'It has a folder of its own')
/// A new chat that goes on from here. `upto`: a message, and with one of yours its words are in the box of the new chat.
export async function branch(t: Task, upto: string | null, me?: Me) {
  const r = await tell({ cmd: 'task.branch', args: { task: t.id, upto } })
  if (r?.is !== 'task') return
  const n = r.task
  if (me) giveBack(n.id, me.text, me.files)
  openTask(n)
  speak(`This is the new chat. ${placed(n)}`)
}
export const limited = (t: Task) => t.state === 'failed' && t.problem?.kind === 'plan_limit'
export const goesOn = (t: Task): GoesOn | null => t.goes_on ?? null
export const setGoesOn = (t: Task, on: boolean) => tell({ cmd: 'task.goes_on', args: { task: t.id, on } })

/// For the menu of a task, the three dots and the right click in a chat. `here`: the right click was on a message, and the new
/// chat goes on from that one instead of from the end. One item either way, so the menu never shows two that look the same.
export function goItems(t: Task, here?: () => void): MenuItem[] {
  if (t.deleted || t.state === 'merging') return []
  const said = t.seq > 0
  return [
    ...(here ? [{ t: 'New chat from here', icon: 'git-branch', do: here } as const] : said ? [{ t: 'Go on in a new chat', icon: 'git-branch', do: () => void branch(t, null) } as const] : []),
    ...(said ? [{ t: 'Hand over to another agent…', icon: 'bot', do: () => going.set({ is: 'hand', task: t.id }) } as const] : []),
    ...(t.kept?.length ? [{ t: 'Earlier versions of this chat', icon: 'history', r: t.kept.length, do: () => going.set({ is: 'kept', task: t.id }) } as const] : []),
    ...(busy(t) || t.state === 'question' || t.state === 'stopped' || limited(t) ? [{ t: 'Go on by itself after a limit', icon: t.goes_on ? 'check' : 'clock', on: !!t.goes_on, do: () => void setGoesOn(t, !t.goes_on).then((r) => r && say(t.goes_on ? 'After a limit it waits for you' : 'When a limit starts again, it goes on by itself')) } as const] : []),
  ]
}

