import { savingDraft } from './composer'
import type { Calm } from './protocol'
import { recentInput } from './link'
import { mine, Signal, useSignal, withShell } from './store'

/// New versions of Savrion itself, as the desktop window says it (apps/desktop/src/update.rs). Read after the first screen.

export type New = { version: string; news: string[] }
export type Updates = {
  /** False: there is no place to look yet, or this copy wasn't installed. */ can: boolean; on: boolean; version: string
  unsaved?: boolean; doing: 'looking' | 'getting' | 'waiting' | 'installing' | null; /** How much is here, of 100. */ part: number
  ready: New | null; looked: number | null; problem: string | null; /** What works, or what would end, after you chose to restart. */ calm: Calm | null; /** This version came just now. */ done: New | null
}
export type UpdateDo = { do: 'state' | 'look' | 'cancel' | 'seen' } | { do: 'on'; on: boolean } | { do: 'install'; anyway: boolean } | { do: 'typed'; probe?: number; any: boolean; now: boolean; saving?: boolean }

let now: Updates | null = null, begun = false
const s = new Signal(), hear = (u: Updates) => { now = u; s.fire() }
/// Text that isn't sent yet, in any chat. All windows keep it in the same place.
export const unsentText = (of: Pick<Storage, 'length' | 'key' | 'getItem'> = localStorage) => Array.from({ length: of.length }, (_, i) => of.key(i) ?? '').some((k) => {
  if (!k.startsWith('draft:') || /:(texts|born)$/.test(k)) return false
  const v = of.getItem(k); return !!v && v !== 'null' && v !== '[]' && v.replace(/\\[nt]|["\s]/g, '') !== ''
})
export const update = (what: UpdateDo) => new Promise<void>((y) => withShell((l) => void (l.updates?.(what) ?? Promise.reject()).then(hear).catch(() => {}).then(() => y())))
export function begin() {
  if (begun) return
  begun = true
  withShell((l) => l.onUpdates?.((u, probe) => {
    if (u) return hear(u)
    // Flush debounced changes before checking storage. Files can still be arriving without a keystroke.
    const saving = savingDraft()
    void l.updates?.({ do: 'typed', probe, any: unsentText(), now: recentInput(), saving: saving || undefined })
  }))
  if (!mine) void update({ do: 'state' })
}
/// Null: not known yet, or this is a window with one chat.
export function useUpdates() { useSignal(s); begin(); return now }
/// What the desktop window said last, outside of a screen.
export const updatesNow = () => now
export const asked = { open: false, s: new Signal() }
export const openNew = (open = true) => { asked.open = open; asked.s.fire() }

/// Where the notes of one version are. The same repository the desktop window looks in (apps/desktop/src/update/source.rs).
export const notesOf = (version: string) => `https://github.com/savrion-app/savrion/releases/tag/v${version.replace(/^v/, '')}`
/// What went wrong, read from the desktop window's words (update.rs). `text`: the reason in plain words. `step`: the one safe thing to do next.
/// `calm`: nothing is wrong with this computer, it only has to wait.
export type Why = { kind: 'offline' | 'pending' | 'broken' | 'unsigned' | 'room' | 'save' | 'install' | 'drafts' | 'engine' | 'other'
  title: string; text: string; step: { t: string; do: 'look' | 'install' } | null; calm: boolean }
/// `on: false`: Savrion doesn't look by itself, so no text may promise that it tries again.
export function whyOf(problem: string, u: Pick<Updates, 'ready' | 'version'> & { on?: boolean }): Why {
  const again = { t: 'Check again', do: 'look' } as const, retry = u.ready ? { t: 'Try again', do: 'install' } as const : again, look = { t: 'Try again', do: 'look' } as const
  const is = (title: string, text: string, step: Why['step'], calm = false) => ({ title, text, step, calm })
  const self = u.on !== false
  if (/no connection/i.test(problem)) return { kind: 'offline', ...is('Couldn’t check for new versions', `There is no connection to GitHub right now.${self ? ' Savrion tries again by itself later.' : ''}`, look, true) }
  if (/isn.t available yet/i.test(problem)) return { kind: 'pending', ...is('The new version isn’t out yet', `Its installer isn’t on GitHub yet.${self ? ' Savrion looks again by itself later.' : ''}`, again, true) }
  if (/didn.t come in whole/i.test(problem)) return { kind: 'broken', ...is('The download stopped halfway', `What came in was thrown away, and nothing of it ran.${self ? ' Savrion tries again tomorrow, or now if you ask.' : ''}`, { t: 'Download again', do: 'look' }, true) }
  if (/wasn.t signed/i.test(problem)) return { kind: 'unsigned', ...is('A download was thrown away', 'It wasn’t signed by the makers of Savrion, so nothing of it ran. Your copy is as it was.', again) }
  if (/not enough room/i.test(problem)) return { kind: 'room', ...is('The disk is full', 'There isn’t enough room on this disk for the new version. Free some space, then try again.', look) }
  if (/couldn.t be saved/i.test(problem)) return { kind: 'save', ...is('The new version couldn’t be saved', problem, look) }
  const failed = /^Savrion (\S+) couldn.t be installed/i.exec(problem)
  if (failed) return { kind: 'install', ...is(`Savrion ${failed[1]} didn’t install`, `Nothing on this computer changed. You can try again now${self ? ', or Savrion tries again by itself tomorrow' : ''}.`, retry) }
  // A draft that is still being saved only has to wait a moment: nothing is wrong.
  if (/draft/i.test(problem)) return { kind: 'drafts', ...is('Savrion didn’t restart', problem, retry, true) }
  if (/engine/i.test(problem)) return { kind: 'engine', ...is('Savrion didn’t restart', problem, retry) }
  return { kind: 'other', ...is('The update stopped', problem, again) }
}

/// What to show, from what the desktop window says. Pure, so the unit test can go through every one.
export type Phase = 'cant' | 'looking' | 'getting' | 'installing' | 'waiting' | 'failed' | 'ready' | 'installed' | 'current' | 'off' | 'unknown'
export function phaseOf(u: Updates): Phase {
  if (!u.can) return 'cant'
  if (u.doing === 'installing') return 'installing'
  if (u.doing === 'waiting') return 'waiting'
  if (u.doing === 'looking') return 'looking'
  if (u.doing === 'getting') return 'getting'
  if (u.problem) return 'failed'
  if (u.ready) return 'ready'
  if (u.done) return 'installed'
  if (!u.on) return 'off'
  return u.looked ? 'current' : 'unknown'
}

/// Somebody here asked to look, so the sidebar may show the download. A download Savrion starts by itself stays out of sight.
export const looking = { asked: false }
let lookSent: Promise<void> | null = null, installSent: Promise<void> | null = null
/// A second click before the answer asks nothing more.
export const lookNow = () => { looking.asked = true; return lookSent ??= update({ do: 'look' }).finally(() => { lookSent = null }) }
export const installNow = (anyway: boolean) => installSent ??= update({ do: 'install', anyway }).finally(() => { installSent = null })
/// A failure that was looked at leaves the sidebar. Settings still says it until the next check.
export const seenProblem = { at: null as string | null }
