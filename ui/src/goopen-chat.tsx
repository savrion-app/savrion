import { tell, useOnce } from './ask'
import { changed, editing } from './editkept'
import { B, clock } from './kit/kit'
import { piece } from './part'
import { part } from './part'
import type { Row, Rows } from './rows'
import { agentName, type Chat, useTask, world } from './store'
import type { Task } from './types'
import { go, say, speak } from './ui'
import { branch, going, placed, setGoesOn } from './goopen'

/// What a chat, the window to go back and a stopped task need of goopen.tsx. Here, so that the first script stays small.

type Me = Extract<Row, { k: 'me' }>
/// A message that the agent has. One that waits, or that was sent this moment, can simply be changed.
export const canGoBack = (t: Task | undefined, r: Me) => !!t && !t.deleted && !t.spot && t.state !== 'merging' && r.seq !== undefined
/// The field itself (editme.tsx). It's read before it opens, so that it has its real height at once and the chat stays where it is.
export const EditMe = part(() => import('./editme').then((m) => m.EditMe))
export const editMe = (t: Task, r: Me, openAt = (f: () => void) => f()) => void EditMe.read().catch(() => {}).then(() => openAt(() => {
  const open = editing.open(t.id), mine = editing.kept(t.id, r.id)
  // One field at a time. The other one closes as with Cancel, and what you changed in it is there again with its pencil.
  if (open && open.message !== r.id && changed(open)) say('Your message stays as it was', { undo: () => editing.set(t.id, { ...open, seen: false }) })
  editing.set(t.id, mine ? { ...mine, seen: false } : { message: r.id, was: r.text, had: r.files.length, text: r.text, files: r.files, back: true, seen: false })
}))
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
// ---------- in the chat

/// Next to your own message.
/// `openAt` keeps the message where it is while it becomes larger.
export function MeActs({ r, chat, openAt }: { r: Me; chat: Chat; openAt: (f: () => void) => void }) {
  const t = useTask(chat.task)
  return t && canGoBack(t, r) ? <><B k="gho" h={26} icon="pencil" lab="Edit and send again" onClick={() => editMe(t, r, openAt)} /><B k="gho" h={26} icon="git-branch" lab="New chat from here" onClick={() => void branch(t, r.id, r)} /><B k="gho" h={26} icon="undo-2" lab="Go back to this message" aria-haspopup="dialog" onClick={() => goBack(t, r)} /></> : null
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

const Reset = piece(() => import('./resets').then((m) => m.LimitReset))
/// Whether a saved reset can help, before what is kept.
export const LimitResetWords = piece(() => import('./resets').then((m) => m.LimitResetWords))
/// Under a task that a limit stopped: use a saved reset, wait for it, or give it to another agent.
export function LimitActs({ task: t }: { task: Task }) {
  const [wait, once] = useOnce(), at = t.goes_on?.at
  return <><Reset task={t} />{at ? <B k="gho" off={wait} onClick={() => once(() => setGoesOn(t, false))}>Don’t go on by itself</B> : <B icon="clock" off={wait} onClick={() => once(() => setGoesOn(t, true))}>Go on when it starts again</B>}
    <B icon="bot" aria-haspopup="dialog" onClick={() => going.set({ is: 'hand', task: t.id })}>Hand over</B></>
}
export const limitWords = (t: Task) => (t.goes_on?.at ? `${agentName(t.agent)} goes on by itself at ${clock(t.goes_on.at)}, also when you restart Savrion. ` : '')
