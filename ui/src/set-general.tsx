import { useCallback, useEffect, useId, useRef, useState } from 'react'
import { Block, Into, Line, Seg, Select, Switch } from './setkit'
import { B, count, Icon } from './kit/kit'
import { bytes, useAsk } from './setdata'
import { keep, shell } from './store'
import { setStartup, useStartup } from './startup'
import { onWindows } from './startup-label'
import { startupLabel } from './system-words'
import { change, keyOf, type Settings, useSettings } from './theme'
import { StayAwake } from './stayawake'
import { Speaking } from './set-dictation'
import { GoesAgain } from './goesagain'
import { UpdateHeader, UpdatePreference } from './set-updates'
import { go, say } from './ui'
import './set-general.css'
import { soundLabels, type SoundChoices, type SoundKey } from './sound-choices'

/// General: what Savrion does as a program of this computer. The version and updates come first, from set-updates.tsx.
export function General() {
  const on = useStartup()
  return <div className="set-in set-general">
    <UpdateHeader />
    <Block t="The app">
      <Line r={{ t: startupLabel(), note: on === null ? 'Unavailable on this computer' : on === undefined ? 'Checking availability…' : undefined, hint: on === null || on === undefined ? undefined : 'Quietly in the tray, so automations can run on time',
        ui: on === null || on === undefined ? null : <Switch label={startupLabel()} on={on} set={(x) => void setStartup(x)} /> }} />
      <StayAwake />
      <GoesAgain />
      <Suggest />
      <UpdatePreference />
    </Block>
    <Block t="Messages"><Enter /></Block>
    <Block t="Code"><Editor /><Copies /></Block>
    <Speaking />
    <NotificationSounds />
    <Block t="More">
      <Into page="old" t="Bring chats over" note="From Claude Code and Codex on this computer" />
      <Into page="support" t="Help and support" note="The guide, questions and reporting a problem" />
    </Block>
  </div>
}

/// Agents only make a suggestion when they're set up for it, so this is here once one came.
function Suggest() {
  const on = useSettings().suggest
  if (on && !keep.get('suggested', false)) return null
  return <Line r={{ t: 'Show a suggested next message', note: 'Grey in the empty message box. Tab or a click puts it in the box, and nothing is sent by itself',
    ui: <Switch label="Show a suggested next message" on={on} set={(suggest) => change({ suggest })} /> }} />
}

/// What Enter does with a message while an agent works. The other one stays a key away.
const ENTER: Record<Settings['enter'], string> = { step: 'After this step', done: 'When it’s done' }
function Enter() {
  const s = useSettings(), other = keyOf('done')
  return <Line r={{ t: `${keyOf('send') || 'Enter'} while an agent works`, note: `${s.enter === 'step' ? 'It’s read after this step' : 'It waits until the agent is done'}${other ? `. ${other} ${s.enter === 'step' ? 'waits until it’s done' : 'sends it after this step'}` : ''}`,
    ui: <Seg label="When your message goes" value={s.enter} of={Object.entries(ENTER) as [Settings['enter'], string][]} set={(enter) => change({ enter })} /> }} />
}

/// Each task works in a copy of the code. How much room they take, and how much is left on the drive.
function Copies() {
  const { data } = useAsk({ cmd: 'storage.read', args: {} }, 'storage'), d = data?.storage
  if (!d?.copies.length) return null
  const mine = d.copies.reduce((n, c) => n + c.size, 0), used = d.size > 0 ? ((d.size - d.free) / d.size) * 100 : 0
  const left = `${bytes(d.free)} free on this drive${d.size > 0 ? `, which is ${Math.round(used)}% full` : ''}`
  return <Line r={{ t: 'Copies of the code', tag: bytes(mine), note: used >= 95 ? left : undefined, hint: `${count(d.copies.length, 'copy', 'copies')}, one for each task. ${left}`,
    ui: <span className="gen-copies" title={d.folder}><B after={<Icon n="chevron-right" z={12} className="dim" />} onClick={() => go({ at: 'settings', page: 'resources' })}>Manage</B></span> }} />
}

const events = Object.keys(soundLabels) as (keyof typeof soundLabels)[]
const soundChange = 'notification-sounds-changed'
function NotificationSounds() {
  const [on, setOn] = useState<SoundChoices | null>(null), saving = useRef(false), revision = useRef(0)
  const sounds = shell()?.notificationSounds
  const master = useRef<HTMLButtonElement>(null), hint = useId(), trayHint = useId()
  const show = useCallback((value: SoundChoices | null) => {
    // A peer can mute the master while someone is using one of its switches.
    const button = master.current, active = document.activeElement
    if (value?.enabled === false && button && active !== button && active?.getAttribute('role') === 'switch'
      && button.closest('section')?.contains(active)) button.focus()
    setOn(value)
  }, [])
  useEffect(() => {
    if (!sounds) return
    // The desktop file decides. Storage only lets other open settings pages know to read it again.
    const read = () => {
      const request = ++revision.current
      void sounds().then((value) => { if (request === revision.current) show(value) },
        () => { if (request === revision.current) say('Couldn’t read notification sounds.', { bad: true }) })
    }
    const changed = (event: StorageEvent) => { if (event.key === soundChange) read() }
    addEventListener('storage', changed)
    addEventListener('focus', read)
    read()
    return () => { revision.current++; removeEventListener('storage', changed); removeEventListener('focus', read) }
  }, [sounds, show])
  if (!sounds || on === null) return null
  const save = async (key: SoundKey, value: boolean) => {
    if (saving.current) return
    saving.current = true
    try {
      let saved = await sounds({ key, on: value, revision: on.revision })
      // With none chosen, on would still be silent. Only on this click, so what someone chose before stays as it is.
      if (key === 'enabled' && value) for (const usual of saved && !events.some((k) => saved![k]) ? ['asked', 'done', 'failed'] as const : []) saved = await sounds({ key: usual, on: true, revision: saved!.revision })
      revision.current++
      show(saved)
      keep.set(soundChange, saved?.revision)
    } catch {
      say('Couldn’t save notification sounds. Try again.', { bad: true })
      const request = ++revision.current
      try { const latest = await sounds(); if (request === revision.current) show(latest) } catch { /* Keep the last confirmed settings. */ }
    } finally { saving.current = false }
  }
  return <Block t="Notifications">
    <Line r={{ t: 'Notification sounds', hint: `Which alerts can use the ${onWindows() ? 'Windows' : 'system'} sound. Muting keeps your choices`, hintId: hint,
      ui: <Switch ref={master} describedBy={hint} label="Notification sounds" on={on.enabled} set={(x) => void save('enabled', x)} /> }} />
    {on.enabled && events.map(key =>
      <Line key={key} r={{ t: soundLabels[key], sub: true, ...(key === 'tray' && { hint: 'Only the first time Savrion closes to the tray', hintId: trayHint }),
        ui: <Switch label={soundLabels[key]} describedBy={key === 'tray' ? trayHint : undefined} on={on[key]} set={x => void save(key, x)} /> }} />)}
  </Block>
}

/// Which program a file opens in. A picture, a letter and a page still open in their own.
/// Saved as 'windows' on every system: the desktop window reads that word.
const WINDOWS = onWindows() ? 'The one Windows uses' : 'The usual one for the file'
function Editor() {
  const [all, setAll] = useState<[string, string][] | null>(null), [id, setId] = useState(() => keep.get<string | null>('editor', null))
  useEffect(() => { let here = true; void Promise.resolve(shell()?.editors?.() ?? []).catch(() => []).then((x) => { if (here) setAll(x) }); return () => { here = false } }, [])
  if (!all) return null
  const now = id === 'windows' ? WINDOWS : (all.find((x) => x[0] === id) ?? all[0])?.[1] ?? WINDOWS
  const set = (name: string) => { const x = all.find((e) => e[1] === name)?.[0] ?? 'windows'; keep.set('editor', x); setId(x) }
  return <Line r={{ t: 'Open files in', ...(all.length ? { hint: 'For the code in a task. Pictures and documents open in their own program' } : { note: onWindows() ? 'No editor was found here, so Windows chooses' : 'No editor was found here, so files open in their usual program' }),
    ui: all.length ? <Select label="Open files in" value={now} of={() => [...all.map((x) => x[1]), WINDOWS].map((x) => [x, x])} set={set} /> : null }} />
}
