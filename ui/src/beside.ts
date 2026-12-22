import { shell, elsewhere, world } from './store'
import { noteShut } from './putaway'
import type { Id } from './types'
import { act, cols, fits, go, openTask, row, speak, turnTo, view } from './ui'

/// Puts chats next to each other, and takes them away again. The rest of it is `row` in ui.ts.

/// A chat that is still in a window of its own comes here once that window is gone.
let coming: { id: Id; at?: number; instead?: Id } | null = null
export const arrived = (id: Id) => { const c = coming; coming = null; if (c?.id === id) place(id, c.at, c.instead); else place(id) }

/// `at`: between which ones, from the left. `instead`: it takes the place of this one. Without room it always takes a place.
export function place(id: Id, at?: number, instead?: Id) {
  const t = world.tasks.get(id), v = view()
  if (!t || t.deleted) return
  if (elsewhere(id)) { coming = { id, at, instead }; void shell()?.windows?.({ do: 'leave', task: id, then: 'beside' }); return }
  const now = cols().length ? cols() : v.at === 'chat' ? [v.task] : []
  if (!now.length) return openTask(t)
  const was = now.indexOf(id), rest = now.filter((x) => x !== id)
  if (!rest.length) return
  let ids: Id[]
  if (was < 0 && (instead || rest.length + 1 > fits())) { const out = instead && rest.includes(instead) ? instead : v.at === 'chat' ? v.task : rest.at(-1)!; ids = rest.map((x) => (x === out ? id : x)) } else {
    const to = at === undefined ? (v.at === 'chat' ? rest.indexOf(v.task) + 1 : rest.length) : was >= 0 && was < at ? at - 1 : at
    ids = [...rest.slice(0, to), id, ...rest.slice(to)]
  }
  if (ids.length < 2) return go({ at: 'chat', task: id })
  row.on = id; row.set(ids); turnTo(id)
  speak(`${t.title} stands next to ${ids.length === 2 ? world.tasks.get(ids.find((x) => x !== id)!)?.title : `${ids.length - 1} other chats`}`)
  setTimeout(() => act.focus?.())
}
/// This side goes. The chat stays in the sidebar, and what you typed stays in its box. `moves`: it only goes to a window of its own.
export function remove(id: Id, moves = false) {
  const now = cols(), i = now.indexOf(id)
  if (i < 0) return
  if (!moves) noteShut([{ id, how: 'beside', at: i }])
  const rest = now.filter((x) => x !== id)
  if (view().at === 'chat') turnTo(rest[Math.max(0, i - 1)])
  row.set(rest); setTimeout(() => act.focus?.())
}
