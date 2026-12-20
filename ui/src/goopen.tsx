import { lazy, Suspense } from 'react'
import { tell, useOnce } from './ask'
import { giveBack } from './composer'
import { B, clock, type MenuItem } from './kit/kit'
import type { Row, Rows } from './rows'
import { agentName, busy, type Chat, Signal, useSignal, useTask, world } from './store'
import type { GoesOn, Task } from './types'
import { go, openTask, say, speak } from './ui'

/// Going back to a message, a new chat from a message, and handing a task to another agent. The windows for it are read when you
/// first need them.

export type Going = { is: 'back'; task: string; message: string; text: string; files: string[] } | { is: 'kept'; task: string } | { is: 'hand'; task: string; /** The same agent with this account. */ account?: string }
export const going = { it: null as Going | null, s: new Signal(), set(x: Going | null) { this.it = x; this.s.fire() } }
const Window = lazy(() => import('./goback').then((m) => ({ default: m.GoWindow })))
export function GoHost() { useSignal(going.s); return going.it ? <Suspense fallback={null}><Window key={JSON.stringify(going.it)} /></Suspense> : null }

type Me = Extract<Row, { k: 'me' }>
/// A message that the agent has. One that waits, or that was sent this moment, can simply be changed.
export const canGoBack = (t: Task | undefined, r: Me) => !!t && !t.deleted && t.state !== 'merging' && r.key.startsWith('m:')
export const goBack = (t: Task, r: Me) => going.set({ is: 'back', task: t.id, message: r.id, text: r.text, files: r.files })

/// Puts a part back that you went back from.
export async function bringPart(t: Task, kept: string) {
  const r = await tell({ cmd: 'task.back.undo', args: { task: t.id, kept } })
  if (r?.is === 'task') speak(r.task.kept?.length ? 'The newer part is back. What you said in between is kept' : 'The newer part is back')
  return !!r
}

const placed = (t: Task) => (t.works === 'folder' ? 'It works in the same folder, with the files as they are now' : t.works === 'copy' ? 'It has its own copy of the project, with the files from that moment' : 'It has a folder of its own')
/// A new chat that goes on from here. `upto`: a message, and with one of yours its words are in the box of the new chat.
export async function branch(t: Task, upto: string | null, me?: Me) {
  const r = await tell({ cmd: 'task.branch', args: { task: t.id, upto } })
  if (r?.is !== 'task') return
  const n = r.task
  if (me) giveBack(n.id, me.text, me.files)
  openTask(n)
  speak(`This is the new chat. ${placed(n)}`)
}
/// The message of the agent that this row of the chat belongs to.
export const answerAt = (rows: Rows, i: number) => { const l = rows.list, from = l.findLastIndex((x, n) => n < i && (x.k === 'me' || x.k === 'foot')), r = l.slice(from + 1, i + 1).findLast((x) => x.k === 'say'); return r?.k === 'say' && !r.live ? r.key : null }

export const limited = (t: Task) => t.state === 'failed' && t.problem?.kind === 'plan_limit'
export const goesOn = (t: Task): GoesOn | null => t.goes_on ?? null
export const setGoesOn = (t: Task, on: boolean) => tell({ cmd: 'task.goes_on', args: { task: t.id, on } })

export const others = (t: Task) => world.agents.filter((a) => (a.kind !== t.agent || !!a.accounts?.length) && a.version !== null && a.signed_in !== false)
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

// ---------- in the chat

/// Next to your own message.
export function MeActs({ r, chat }: { r: Me; chat: Chat }) {
  const t = useTask(chat.task)
  return t && canGoBack(t, r) ? <><B k="gho" h={26} icon="git-branch" lab="New chat from here" onClick={() => void branch(t, r.id, r)} /><B k="gho" h={26} icon="pencil" lab="Edit, undo what came after" aria-haspopup="dialog" onClick={() => goBack(t, r)} /></> : null
}
/// On the line that says you went back, as long as that part isn't back.
export function BringPart({ task, kept }: { task: string; kept: string }) {
  const t = useTask(task), [wait, once] = useOnce()
  return t && !t.deleted && t.kept?.some((k) => k.id === kept) ? <span className="info-b"><B k="gho" h={26} icon="undo-2" off={wait || t.state === 'merging'} onClick={() => once(() => bringPart(t, kept))}>Bring the newer part back</B></span> : null
}
/// On the line a branched chat begins with: where it works, and the way to the old one.
export function FromChat({ id, task }: { id: string; task: string }) {
  const t = useTask(id), n = useTask(task)
  return <>{n && <span className="from-w">{placed(n)}</span>}{t && !t.deleted && <span className="info-b"><B k="gho" h={26} onClick={() => go({ at: 'chat', task: t.id })}>Open the old chat</B></span>}</>
}

/// Under a task that a limit stopped: wait for it, or give it to another agent.
export function LimitActs({ task: t }: { task: Task }) {
  const [wait, once] = useOnce(), at = t.goes_on?.at
  return <>{at ? <B k="gho" off={wait} onClick={() => once(() => setGoesOn(t, false))}>Don’t go on by itself</B> : <B icon="clock" off={wait} onClick={() => once(() => setGoesOn(t, true))}>Go on when it starts again</B>}
    <B icon="bot" aria-haspopup="dialog" onClick={() => going.set({ is: 'hand', task: t.id })}>Hand over</B></>
}
export const limitWords = (t: Task) => (t.goes_on?.at ? `${agentName(t.agent)} goes on by itself at ${clock(t.goes_on.at)}, also when you restart Savrion. ` : '')
