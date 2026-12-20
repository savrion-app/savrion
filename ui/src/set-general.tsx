import { useCallback, useEffect, useId, useRef, useState } from 'react'
import { Block, Line, Select, Switch } from './setkit'
import { Pic } from './colour'
import { B, count, Icon, Mark, Meter } from './kit/kit'
import { bytes, useAsk } from './setdata'
import { keep, shell } from './store'
import { setStartup, useStartup } from './startup'
import { startupLabel } from './startup-label'
import { StayAwake } from './stayawake'
import { UpdateHeader, UpdatePreference } from './set-updates'
import { go, say } from './ui'
import './set-general.css'
import { soundLabels, type SoundChoices, type SoundKey } from './sound-choices'

/// General: what Savrion does as a program of this computer. The version and updates come first, from set-updates.tsx.
export function General() {
  const on = useStartup()
  return <div className="set-in set-general">
    <UpdateHeader />
    <Block t="The app" note="How Savrion runs on this computer">
      <Line r={{ t: startupLabel(), icon: 'window', note: on === null ? 'Unavailable on this computer' : on === undefined ? 'Checking availability…' : 'Quietly in the tray, so automations can run on time',
        ui: on === null || on === undefined ? null : <Switch label={startupLabel()} on={on} set={(x) => void setStartup(x)} /> }} />
      <StayAwake />
      <UpdatePreference />
    </Block>
    <Block t="Opens in" note="Where your work goes and opens"><Editor /><Copies /></Block>
    <NotificationSounds />
  </div>
}

/// Each task works in a copy of the code. How much room they take, and how much is left on the drive.
function Copies() {
  const { data } = useAsk({ cmd: 'storage.read', args: {} }, 'storage'), d = data?.storage
  if (!d) return null
  const mine = d.copies.reduce((n, c) => n + c.size, 0), used = d.size > 0 ? ((d.size - d.free) / d.size) * 100 : 0, tight = d.size > 0 && d.free < d.size * 0.1
  return <Line r={{ t: 'Copies of the code', icon: 'folder', note: `${count(d.copies.length, 'copy', 'copies')}, ${bytes(mine)}. ${bytes(d.free)} free on this drive`,
    ui: <span className="gen-copies" title={d.folder}>{d.size > 0 && <><Meter p={used} z={16} tone={tight ? 'soon' : ''} /><small>Drive {Math.round(used)}% full</small></>}<B k="gho" after={<Icon n="chevron-right" z={12} className="dim" />} onClick={() => go({ at: 'settings', page: 'resources' })}>Manage</B></span> }} />
}

const soundChange = 'notification-sounds-changed'
const soundIcons = {
  asked: <Mark s="ask" z={16} />,
  done: <Mark s="ready" z={16} />,
  failed: <Mark s="fail" z={16} />,
  automation: <Pic n="bolt" z={16} />,
  tray: <Pic n="window" z={16} />,
}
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
        () => { if (request === revision.current) say('Couldn’t read notification sounds.') })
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
      const saved = await sounds({ key, on: value, revision: on.revision })
      revision.current++
      show(saved)
      keep.set(soundChange, saved?.revision)
    } catch {
      say('Couldn’t save notification sounds. Try again.')
      const request = ++revision.current
      try { const latest = await sounds(); if (request === revision.current) show(latest) } catch { /* Keep the last confirmed settings. */ }
    } finally { saving.current = false }
  }
  return <Block t="Notifications" note="What you hear when something happens">
    <Line r={{ t: 'Notification sounds', icon: 'sound', note: <span id={hint}>Choose which alerts can use the Windows sound. Muting keeps your choices.</span>,
      ui: <Switch ref={master} describedBy={hint} label="Notification sounds" on={on.enabled} set={(x) => void save('enabled', x)} /> }} />
    {on.enabled && (Object.keys(soundLabels) as (keyof typeof soundLabels)[]).map(key =>
      <Line key={key} r={{ t: soundLabels[key], icon: <span className="i" aria-hidden style={{ paddingInlineStart: '20rem' }}>{soundIcons[key]}</span>,
        note: key === 'tray' && <span id={trayHint}>Only the first time Savrion closes to the tray.</span>,
        ui: <Switch label={soundLabels[key]} describedBy={key === 'tray' ? trayHint : undefined} on={on[key]} set={x => void save(key, x)} /> }} />)}
  </Block>
}

/// Which program a file opens in. A picture, a letter and a page still open in their own.
const WINDOWS = 'The one Windows uses'
function Editor() {
  const [all, setAll] = useState<[string, string][] | null>(null), [id, setId] = useState(() => keep.get<string | null>('editor', null))
  useEffect(() => { let here = true; void Promise.resolve(shell()?.editors?.() ?? []).catch(() => []).then((x) => { if (here) setAll(x) }); return () => { here = false } }, [])
  if (!all) return null
  const now = id === 'windows' ? WINDOWS : (all.find((x) => x[0] === id) ?? all[0])?.[1] ?? WINDOWS
  const set = (name: string) => { const x = all.find((e) => e[1] === name)?.[0] ?? 'windows'; keep.set('editor', x); setId(x) }
  return <Line r={{ t: 'Open files in', icon: 'code', note: all.length ? 'For the code in a task. Pictures and documents open in their own program' : 'No editor was found here, so Windows chooses',
    ui: all.length ? <Select label="Open files in" value={now} of={() => [...all.map((x) => x[1]), WINDOWS].map((x) => [x, x])} set={set} /> : null }} />
}
