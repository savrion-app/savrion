import './update.css'
import { Savrion, B, clock } from './kit/kit'
import { Line, Switch } from './setkit'
import { openNew, update, type Updates, useUpdates } from './updates'

/// Settings, General: which version this is, and whether Savrion looks for a newer one.
export function UpdateHeader() {
  const u = useUpdates()
  if (!u) return null
  const busy = u.doing === 'looking' || u.doing === 'getting'
  const ready = u.can && !u.problem && !busy && u.ready
  return <section className="set-version" aria-label="Updates">
    <Savrion z={40} />
    <div className="ln-t">
      <b>Savrion {ready ? `${ready.version} is ready` : u.version}</b>
      <span role="status">{says(u)}</span>
      {u.unsaved && <span role="alert">Savrion couldn’t save this choice. It may change back next time you open Savrion.</span>}
    </div>
    {u.can && <div className="version-actions">
      {u.unsaved && <B k="gho" onClick={() => void update({ do: 'on', on: u.on })}>Retry</B>}
      {u.ready ? <B k="pri" h={32} aria-haspopup="dialog" onClick={() => openNew()}>What is new</B>
        : <B h={32} off={busy} onClick={() => void update({ do: 'look' })}>Check now</B>}
    </div>}
  </section>
}
export function UpdatePreference() {
  const u = useUpdates()
  if (!u?.can) return null
  return <Line r={{ t: 'Updates', icon: 'cloud', note: 'When on, Savrion checks GitHub daily and downloads updates. They can install when you quit or when Savrion is idle in the tray.',
    ui: <Switch label="Look for new versions" on={u.on} set={(on) => void update({ do: 'on', on })} /> }} />
}
function says(u: Updates) {
  if (!u.can) return 'This copy doesn’t look for new versions'
  if (u.doing === 'looking') return 'Asking for the newest version'
  if (u.doing === 'getting') return `Getting the new version, ${u.part}%`
  if (u.problem) return u.problem
  if (u.doing === 'installing') return 'Savrion is restarting.'
  if (u.doing === 'waiting') return 'Savrion will restart when agents finish and you stop typing.'
  if (u.ready) return `You have ${u.version}. Restart to update when your agents finish.`
  if (!u.on) return 'Automatic updates are off.'
  return u.looked ? `Last checked ${clock(new Date(u.looked).toISOString())}` : 'No update check yet.'
}
