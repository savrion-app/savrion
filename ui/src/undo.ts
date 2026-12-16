/// Earlier versions of what you wrote, per message box. The browser forgets its own undo as soon as the box goes away, such as after
/// a look at another chat. So the browser goes first, and where it has nothing more, this goes on. Only until the window closes.

/// `mine` is what the browser can still undo itself.
type Past = { was: string[]; mine: string[]; next: string[]; at: number }
const all = new Map<string, Past>()
const of = (id: string) => all.get(id) ?? all.set(id, { was: [], mine: [], next: [], at: 0 }).get(id)!
/// Steps of about a second. The oldest ones fall off, because each one is the whole text.
const STEPS = 100

/// `from` is about to become `to`. `typed`: by you in the box, so the browser knows it too.
export function wrote(id: string, from: string, to: string, typed: boolean) {
  if (from === to) return
  const p = of(id), now = Date.now()
  if (!p.mine.length || now - p.at > 1000 || to.length > from.length + 20 || to.length < from.length - 3) p.mine.push(from)
  p.at = now; p.next = []
  if (!typed) settle(id)
}
/// From here on the browser can't undo what came before: a new box, or a text that didn't come from typing.
export function settle(id: string) { const p = of(id); p.was = [...p.was, ...p.mine].slice(-STEPS); p.mine = [] }
/// The version before this one, or after it. Null: there is none.
export function other(id: string, now: string, back: boolean): string | null {
  const p = of(id), from = back ? p.was : p.next
  p.mine = []
  while (from.length) { const t = from.pop()!; if (t !== now) { (back ? p.next : p.was).push(now); return t } }
  return null
}
/// What was sent is in the chat now.
export const sent = (id: string) => void all.delete(id)
