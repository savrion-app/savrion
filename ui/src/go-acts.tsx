import { tell, useOnce } from './ask'
import { B, clock } from './kit/kit'
import { branch, going, type Me, placed, setGoesOn } from './goopen'
import type { Rows } from './rows'
import { agentName, type Chat, useTask, world } from './store'
import type { Task } from './types'
import { go, speak } from './ui'

/// Going back to a message, putting a part back, and what a chat shows for them. Only files that come later use these
/// (the chat history, its menus, the windows for going back and the card of a stopped task), so they come with those.

/// A message that the agent has. One that waits, or that was sent this moment, can simply be changed.
export const canGoBack = (t: Task | undefined, r: Me) => !!t && !t.deleted && t.state !== 'merging' && r.key.startsWith('m:')
export const goBack = (t: Task, r: Me) => going.set({ is: 'back', task: t.id, message: r.id, text: r.text, files: r.files })

/// Puts a part back that you went back from.
export async function bringPart(t: Task, kept: string) {
  const r = await tell({ cmd: 'task.back.undo', args: { task: t.id, kept } })
  if (r?.is === 'task') speak(r.task.kept?.length ? 'The newer part is back. What you said in between is kept' : 'The newer part is back')
  return !!r
}
/// The message of the agent that this row of the chat belongs to.
export const answerAt = (rows: Rows, i: number) => { const l = rows.list, from = l.findLastIndex((x, n) => n < i && (x.k === 'me' || x.k === 'foot')), r = l.slice(from + 1, i + 1).findLast((x) => x.k === 'say'); return r?.k === 'say' && !r.live ? r.key : null }
export const others = (t: Task) => world.agents.filter((a) => (a.kind !== t.agent || !!a.accounts?.length) && a.version !== null && a.signed_in !== false)

/// Next to your own message.
export function MeActs({ r, chat }: { r: Me; chat: Chat }) {
  const t = useTask(chat.task)
  return t && canGoBack(t, r) ? <><B k="gho" h={26} icon="git-branch" lab="New chat from here" onClick={() => void branch(t, r.id, r)} /><B k="gho" h={26} icon="pencil" lab="Edit and go back to here" aria-haspopup="dialog" onClick={() => goBack(t, r)} /></> : null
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
