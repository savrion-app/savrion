import { chatFile, fileName, type From } from './chatfile'
import { dataFolder } from './pics'
import { shownName } from './shown'
import { agentName, ask, busy, Chat, modelLabel, readRows, shell, world } from './store'
import type { Event, Problem, Task } from './types'
import { say } from './ui'

/// Saves or copies a whole chat, also one that isn't open and the part that isn't read yet.

async function whole(t: Task): Promise<[string, From]> {
  await readRows()
  // Not the chat on the screen: that one gives up quietly when an older part can't be read, and then a piece would be missing here.
  const c = new Chat(t), all: Event[][] = []
  for (let before: number | null = null; ;) {
    const r = await ask({ cmd: 'chat.read', args: { chat: t.chat, before, limit: 1000, main: true } })
    if (r.is !== 'events') throw new Error('no events')
    all.unshift(r.events)
    if (!r.more || !r.events.length) break
    before = r.events[0].seq
  }
  for (const e of all.flat()) c.rows.add(e)
  const p = world.projects.get(t.project)
  const from: From = { title: t.title, agent: agentName(t.agent), model: modelLabel(t.agent, t.model, null), project: p?.name ?? '', at: new Date(), id: t.id, folder: t.folder ?? p?.folder, homes: [dataFolder() ?? '', p?.folder ?? ''], busy: busy(t) }
  return [chatFile(c.rows.list, from), from]
}
const failed = (e: unknown, or: string) => say((e as Problem)?.kind ? (e as Problem).text : or, { bad: true })

/// Windows asks where it goes and whether it may take the place of another file.
export async function saveChat(t: Task) {
  try {
    const [text, from] = await whole(t), name = await shell()?.saveText?.(fileName(t.title, from), text)
    if (name === undefined) say('Couldn’t save this chat', { bad: true }); else if (name) say(`Saved as ${shownName(name)}`)
  } catch (e) { failed(e, 'Couldn’t save this chat') }
}
export async function copyChat(t: Task) {
  try { await navigator.clipboard.writeText((await whole(t))[0]); say('The whole chat is copied') } catch (e) { failed(e, 'Couldn’t copy this chat') }
}
