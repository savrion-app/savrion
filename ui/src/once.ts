import { tell, unanswered } from './ask'
import { chatOf, hears, world } from './store'
import type { Call, Problem, Reply, Task } from './types'
import { say } from './ui'

/// One press of Send is one number, and the engine sends each number once. So a press that got no answer can be asked again with
/// the same number. An engine that doesn't know numbers doesn't say `once`: then there are none, and everything goes as before.

const LETTERS = '0123456789ABCDEFGHJKMNPQRSTVWXYZ'
/// A new one: ten letters of the time and sixteen that are random, as the engine's own IDs.
export function number(): string | undefined {
  if (!world.once) return
  let time = Date.now(), first = ''
  for (let n = 0; n < 10; n++) { first = LETTERS[time % 32] + first; time = Math.floor(time / 32) }
  return first + [...crypto.getRandomValues(new Uint8Array(16))].map((b) => LETTERS[b % 32]).join('')
}

/// How many full lists the engine gave. After a restart the first one means that it's there again.
let lists = 0
hears.add((c) => { if (!c) lists++ })
const again = (since: number) => new Promise<boolean>((yes) => {
  if (lists > since) return yes(true)
  const end = (is: boolean) => { hears.delete(hear); clearTimeout(late); yes(is) }, hear = (c: unknown) => { if (!c) end(true) }, late = setTimeout(() => end(false), 20_000)
  hears.add(hear)
})

/// For a place that has no card for what isn't confirmed. When Savrion's engine restarted before it answered, this asks once
/// more with the same number, so you hear what really came of it.
async function asks(call: (send: { send?: string }) => Call, send = number(), refused?: () => void): Promise<Reply | null> {
  const since = lists
  let why: Problem | null = null
  const ask = () => { why = null; return tell(call({ ...(send && { send }) }), undefined, (p) => { why = p }) }
  let r = await ask()
  if (!r && send && unanswered(why) && await again(since) && world.once) r = await ask()
  const no = why as Problem | null
  if (no) { if (!unanswered(no)) refused?.(); say(no.text, { bad: true }) }
  return r
}
/// Whether the engine has the message with this number: the agent read it, or it waits for the agent. Null: nobody can tell now.
/// Reads back to when the number was made, and a bit further, because a clock can be put back.
export async function arrived(task: Task, send: string): Promise<boolean | null> {
  const chat = chatOf(task), made = [...send.slice(0, 10)].reduce((t, l) => t * 32 + LETTERS.indexOf(l), 0) - 600_000
  if (!await chat.recheck()) return null
  const there = () => chat.events.some((e) => e.type === 'message.user' && e.data.id === send) || !!world.tasks.get(task.id)?.queue.some((q) => q.id === send)
  while (!there() && chat.more && Date.parse(chat.events[0]?.at) > made) {
    const first = chat.events[0].seq
    await chat.loadOlder()
    if (chat.events[0].seq === first) return null
  }
  return there()
}
type Args<C extends Call['cmd']> = Omit<Extract<Call, { cmd: C }>['args'], 'send'>
/// Sends a message, such as your comments. `send`: a number that you keep yourself. `refused`: the engine said no, so that number is done.
export const sendOnce = (args: Args<'task.send'>, send?: string, refused?: () => void) => asks((s) => ({ cmd: 'task.send', args: { ...args, ...s } }), send, refused)
/// Starts a task from an issue or a pull request.
export const startOnce = (args: Args<'github.task'>) => asks((send) => ({ cmd: 'github.task', args: { ...args, ...send } }))
