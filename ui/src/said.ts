import { type Chat, Signal } from './store'
import type { Id } from './types'

/// The place in a chat that a message you found stands at. The list of that chat goes there as soon as it's read.
export const spot = { it: null as { task: Id; seq: number } | null, s: new Signal(), go(task: Id, seq: number) { this.it = { task, seq }; this.s.fire() } }
/// The row of that message, and what has to be open to see it: a word of an agent between two steps is folded away with them.
export function rowAt(chat: Chat, seq: number): { row: number; open: string | null; note: string | null } | null {
  let k = chat.events.findLastIndex((e) => e.seq <= seq)
  if (k < 0 || (chat.more && chat.events[0].seq > seq)) return null
  const list = chat.rows.list
  // A message that went back in the box has no row anymore. Then it's the one before.
  for (; k >= 0; k--) {
    const e = chat.events[k], id = e.type === 'message.agent' ? e.data.id : null
    if (e.type !== 'message.user' && !id) continue
    for (let i = list.length - 1; i >= 0; i--) {
      const r = list[i]
      if (id ? r.key === id : r.k === 'me' && r.seq === e.seq) return { row: i, open: null, note: null }
      if (id && r.k === 'work' && r.items.some((x) => x.k === 'note' && x.id === id)) return { row: i, open: r.run ? r.key + 'e' : r.key, note: id }
    }
  }
  return { row: 0, open: null, note: null }
}
