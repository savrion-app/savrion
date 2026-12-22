import { type Chat, keep } from './store'
import type { Queued } from './types'

/// The words of messages you cancelled, on this computer, so that you still find them with the arrow up in the empty box when the
/// Undo is gone. The newest 50 of each task.
type Kept = { id: string; at: number; t: string }
const keptKey = (id: string) => 'cancelled:' + id, full = new Map<string, Kept[]>(), keptWords = (id: string) => full.get(id) ?? keep.get<Kept[]>(keptKey(id), [])
/// Files go along as their paths, as in an answer. `off`: it waits or stands in the box again.
export function keepWords(id: string, q: Queued, off = false) {
  const l = keptWords(id).filter((x) => x.id !== q.id); if (!off) l.push({ id: q.id, at: Date.now(), t: [q.text, ...q.files].filter(Boolean).join('\n') })
  // With a full disk at least until the window closes.
  if (keep.set(keptKey(id), l.length ? l.slice(-50) : null)) full.delete(id); else full.set(id, l)
}
/// What you sent or cancelled in this chat, the newest is 1.
export function lastOf(chat: Chat, n: number) {
  const sent = chat.rows.list.flatMap((r) => (r.k === 'me' && r.text ? { t: r.text, at: Date.parse(r.at) || 0 } : []))
  const l = [...sent, ...keptWords(chat.task).filter((x) => !sent.some((s) => s.t === x.t && s.at >= x.at))].sort((a, b) => a.at - b.at).map((x) => x.t).filter((t, i, a) => t !== a[i + 1])
  if (n >= l.length) void chat.loadOlder()
  return l.at(-n)
}
