import { savingDraft } from './composer'
import { draftsWait, flushDrafts } from './drafts'
import { editing, inView } from './editkept'
import type { Calm } from './protocol'
import { recentInput } from './link'
import { mine, Signal, useSignal, withShell } from './store'

/// New versions of Savrion itself, as the desktop window says it (apps/desktop/src/update.rs). Read after the first screen.

export type New = { version: string; news: string[] }
export type Updates = {
  /** False: there is no place to look yet, or this copy wasn't installed. */ can: boolean; on: boolean; version: string
  unsaved?: boolean; doing: 'looking' | 'getting' | 'waiting' | 'installing' | null; /** How much is here, of 100. */ part: number
  ready: New | null; looked: number | null; problem: string | null; /** What works, or what would end, after you chose to restart. */ calm: Calm | null; /** This version came just now. */ done: New | null
  /** Which problem `problem` is. `uninstalled` also comes alone, with `can: false`: there is a place to look, but this copy wasn't installed.
   * Null: no problem. Missing: a desktop window older than this field. */ kind?: Kind | null
  /** Installing asks for the computer's password (a Linux .deb), so it waits for a restart you start. */ admin?: boolean
  /** This copy can't replace itself, such as an .rpm: it only tells. Missing: a desktop window older than this field. */ manual?: boolean
}
/// The kinds of apps/desktop/src/update.rs `Kind`.
export type Kind = 'offline' | 'pending' | 'unlisted' | 'broken' | 'unsigned' | 'room' | 'save' | 'install' | 'drafts' | 'engine' | 'quitting' | 'gone' | 'changed' | 'start' | 'uninstalled' | 'manual'
export type UpdateDo = { do: 'state' | 'look' | 'cancel' | 'seen' } | { do: 'on'; on: boolean } | { do: 'install'; anyway: boolean } | { do: 'typed'; probe?: number; any: boolean; now: boolean; saving?: boolean }

let now: Updates | null = null, begun = false
const s = new Signal(), hear = (u: Updates) => { now = u; s.fire() }
/// Text that isn't sent yet, in any chat. All windows keep it in the same place.
export const unsentText = (of: Pick<Storage, 'length' | 'key' | 'getItem'> = localStorage) => Array.from({ length: of.length }, (_, i) => of.key(i) ?? '').some((k) => {
  if (!k.startsWith('draft:') || /:(texts|born)$/.test(k)) return false
  const v = of.getItem(k); if (k.endsWith(':edit')) return inView(v)
  return !!v && v !== 'null' && v !== '[]' && v.replace(/\\[nt]|["\s]/g, '') !== ''
})
export const update = (what: UpdateDo) => new Promise<void>((y) => withShell((l) => void (l.updates?.(what) ?? Promise.reject()).then(hear).catch(() => {}).then(() => y())))
export function begin() {
  if (begun) return
  begun = true
  withShell((l) => l.onUpdates?.((u, probe) => {
    if (u) return hear(u)
    // Flush debounced changes before checking storage. Files can still be arriving without a keystroke.
    const saving = savingDraft() || !editing.saved()
    const answer = (late = false) => void l.updates?.({ do: 'typed', probe, any: unsentText(), now: recentInput(), saving: saving || late || undefined })
    // The text of a file goes into a database, and that takes a moment. The desktop window waits three seconds for this answer.
    if (draftsWait()) void Promise.race([flushDrafts().then(() => false), new Promise<boolean>((y) => setTimeout(y, 2000, true))]).then(answer)
    else answer()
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
/// Where an installed copy comes from.
export const installerAt = 'https://github.com/savrion-app/savrion/releases/latest'
/// What went wrong, from the desktop window's `kind` (update.rs), or from its words when an older window sends none.
/// `text`: the reason in plain words. `step`: the one safe thing to do next. `calm`: nothing is wrong with this computer, it only has to wait.
export type Why = { kind: Kind | 'other'; title: string; text: string; step: { t: string; do: 'look' | 'install' } | null; calm: boolean }
/// `on: false`: Savrion doesn't look by itself, so no text may promise that it tries again.
export function whyOf(problem: string, u: Pick<Updates, 'ready' | 'version' | 'admin'> & { on?: boolean; kind?: Kind | null }): Why {
  const again = { t: 'Check again', do: 'look' } as const, retry = u.ready ? { t: 'Try again', do: 'install' } as const : again, look = { t: 'Try again', do: 'look' } as const
  const is = (title: string, text: string, step: Why['step'], calm = false) => ({ title, text, step, calm })
  const self = u.on !== false
  const kind = u.kind ?? kindOf(problem), tried = /^Savrion (\S+) couldn.t be installed/i.exec(problem)?.[1] ?? u.ready?.version
  switch (kind) {
    case 'offline': return { kind, ...is('Couldn’t check for new versions', `There is no connection to GitHub right now.${self ? ' Savrion tries again by itself later.' : ''}`, look, true) }
    case 'pending': return { kind, ...is('The new version isn’t out yet', `Its installer isn’t on GitHub yet.${self ? ' Savrion looks again by itself later.' : ''}`, again, true) }
    case 'unlisted': return { kind, ...is('Couldn’t check for new versions', 'The list of versions isn’t on GitHub right now.', look, true) }
    case 'broken': return { kind, ...is('The download stopped halfway', `What came in was thrown away, and nothing of it ran.${self ? ' Savrion tries again tomorrow, or now if you ask.' : ''}`, { t: 'Download again', do: 'look' }, true) }
    case 'unsigned': return { kind, ...is('A download was thrown away', 'It wasn’t signed by the makers of Savrion, so nothing of it ran. Your copy is as it was.', again) }
    case 'room': return { kind, ...is('The disk is full', 'There isn’t enough room on this disk for the new version. Free some space, then try again.', look) }
    case 'save': return { kind, ...is('The new version couldn’t be saved', problem, look) }
    case 'install': return { kind, ...is(tried ? `Savrion ${tried} didn’t install` : 'The update didn’t install', `${because(problem)}Nothing on this computer changed. You can try again now${self && !u.admin ? ', or Savrion tries again by itself tomorrow' : ''}.`, retry) }
    // A draft that is still being saved only has to wait a moment: nothing is wrong.
    case 'drafts': return { kind, ...is('Savrion didn’t restart', problem, retry, true) }
    case 'quitting': return { kind, ...is('Savrion didn’t restart', problem, retry, true) }
    case 'engine': return { kind, ...is('Savrion didn’t restart', problem, retry) }
    // The download is still here, so trying the install again is safe.
    case 'start': return { kind, ...is('Savrion didn’t restart', problem, retry) }
    case 'changed': return { kind, ...is('A download was thrown away', problem, again) }
    case 'uninstalled': return { kind, ...is('This copy can’t update', 'It wasn’t installed, so it doesn’t look for new versions.', null) }
    // A copy where Savrion can't write, or a .deb without pkexec: the user installs the new version. Settings shows the download.
    case 'manual': return { kind, ...is(/^Savrion (\S+) is out/i.test(problem) ? `Savrion ${/^Savrion (\S+)/.exec(problem)![1]} is out` : 'A new version is out', 'This copy can’t replace itself. Download the new version from GitHub and install it.', null, true) }
    case 'gone': return { kind, ...is('The update stopped', problem, again) }
    default: return { kind: 'other', ...is('The update stopped', problem, again) }
  }
}
/// What Windows setup said, as a sentence of its own. Not every failure has one.
function because(problem: string): string {
  const why = /couldn.t be installed, because (.+)\. You still have/.exec(problem)?.[1]
  return why ? `${why[0]!.toUpperCase()}${why.slice(1)}. ` : ''
}
/// The words of a desktop window older than `kind`.
function kindOf(problem: string): Kind | null {
  if (/no connection/i.test(problem)) return 'offline'
  if (/isn.t available yet/i.test(problem)) return 'pending'
  if (/didn.t come in whole/i.test(problem)) return 'broken'
  if (/wasn.t signed/i.test(problem)) return 'unsigned'
  if (/not enough room/i.test(problem)) return 'room'
  if (/couldn.t be saved/i.test(problem)) return 'save'
  if (/^Savrion (\S+) couldn.t be installed/i.test(problem)) return 'install'
  if (/draft/i.test(problem)) return 'drafts'
  if (/engine/i.test(problem)) return 'engine'
  return null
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

/// Beside Look for new versions, while it's on. A .deb installs only after a click on Restart. A copy that can't replace itself, such as an
/// .rpm, only tells. A desktop window older than `manual` says that only while a newer version is out, with `kind`.
export const looksWords = (u: Pick<Updates, 'admin' | 'manual' | 'kind'>): { note: string; hint?: string } =>
  u.manual || u.kind === 'manual' ? { note: 'Once a day from GitHub. Savrion only tells you, and you install it yourself' }
    : { note: `Once a day from GitHub. ${u.admin ? 'You install it with the Restart button' : 'It can install when you quit or when Savrion is idle in the tray'}`, hint: 'It downloads in the background' }
/// During a download. An .rpm never downloads one.
export const untilWords = (u: Pick<Updates, 'admin'>) => `Nothing changes until you ${u.admin ? 'install it with the Restart button' : 'restart or quit Savrion'}.`

/// Somebody here asked to look, so the sidebar may show the download. A download Savrion starts by itself stays out of sight.
export const looking = { asked: false }
let lookSent: Promise<void> | null = null, installSent: Promise<void> | null = null
/// A second click before the answer asks nothing more.
export const lookNow = () => { looking.asked = true; return lookSent ??= update({ do: 'look' }).finally(() => { lookSent = null }) }
export const installNow = (anyway: boolean) => installSent ??= update({ do: 'install', anyway }).finally(() => { installSent = null })
/// A failure that was looked at leaves the sidebar. Settings still says it until the next check.
export const seenProblem = { at: null as string | null }
