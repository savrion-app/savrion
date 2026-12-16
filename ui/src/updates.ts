import type { Calm } from './protocol'
import { Signal, useSignal, withShell } from './store'

/// New versions of Savrion itself, as the desktop window says it (apps/desktop/src/update.rs). Read after the first screen.

export type New = { version: string; news: string[] }
export type Updates = {
  /** False: there is no place to look yet, or this copy wasn't installed. */ can: boolean; on: boolean; version: string
  doing: 'looking' | 'getting' | 'waiting' | 'installing' | null; /** How much is here, of 100. */ part: number
  ready: New | null; looked: number | null; problem: string | null; /** What works, or what would end, after you chose to restart. */ calm: Calm | null; /** This version came just now. */ done: New | null
}
export type UpdateDo = { do: 'state' | 'look' | 'cancel' | 'seen' } | { do: 'on'; on: boolean } | { do: 'install'; anyway: boolean } | { do: 'typed'; any: boolean; now: boolean }

let now: Updates | null = null, begun = false, typed = 0
const s = new Signal(), hear = (u: Updates) => { now = u; s.fire() }
/// Text that isn't sent yet, in any chat. All windows keep it in the same place.
export const unsentText = (of: Pick<Storage, 'length' | 'key' | 'getItem'> = localStorage) => Array.from({ length: of.length }, (_, i) => of.key(i) ?? '').some((k) => {
  if (!k.startsWith('draft:') || /:(texts|born)$/.test(k)) return false
  const v = of.getItem(k); return !!v && v !== 'null' && v !== '[]' && v.replace(/\\[nt]|["\s]/g, '') !== ''
})
export const update = (what: UpdateDo) => new Promise<void>((y) => withShell((l) => void (l.updates?.(what) ?? Promise.reject()).then(hear).catch(() => {}).then(() => y())))
function begin() {
  if (begun) return
  begun = true
  addEventListener('input', () => { typed = Date.now() }, true)
  withShell((l) => l.onUpdates?.((u) => {
    if (u) return hear(u)
    // The window asks before it does anything by itself. A minute without a key is long enough.
    void l.updates?.({ do: 'typed', any: unsentText(), now: document.hasFocus() && Date.now() - typed < 60_000 })
  }))
  void update({ do: 'state' })
}
/// Null: not known yet, or this is a window with one chat.
export function useUpdates() { useSignal(s); begin(); return now }
export const asked = { open: false, s: new Signal() }
export const openNew = (open = true) => { asked.open = open; asked.s.fire() }
