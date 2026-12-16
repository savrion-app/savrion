import './update.css'
import { Savrion, B, clock } from './kit/kit'
import { Block, Line, Switch } from './setkit'
import { openNew, update, type Updates, useUpdates } from './updates'

/// Settings, General: which version this is, and whether Savrion looks for a newer one.
export function UpdateBlock() {
  const u = useUpdates()
  if (!u) return null
  const busy = u.doing === 'looking' || u.doing === 'getting'
  return <Block t="Updates">
    <Line r={{ t: `Savrion ${u.version}`, icon: <Savrion z={20} />, note: <span role="status">{says(u)}</span>,
      ui: !u.can ? null : u.ready ? <B k="gho" onClick={() => openNew()}>What is new</B> : <B k="gho" off={busy} onClick={() => void update({ do: 'look' })}>Check now</B> }} />
    {u.can && <Line r={{ t: 'Look for new versions', icon: 'cloud',
      note: u.unsaved ? <span role="alert">Savrion couldn’t save this choice. It may change back next time you open Savrion.</span> : 'Checks GitHub daily and downloads updates. Retries if it can’t connect.',
      ui: <>{u.unsaved && <B k="gho" onClick={() => void update({ do: 'on', on: u.on })}>Retry</B>}<Switch label="Look for new versions" on={u.on} set={(on) => void update({ do: 'on', on })} /></> }} />}
  </Block>
}
function says(u: Updates) {
  if (!u.can) return 'This copy doesn’t look for new versions'
  if (u.doing === 'looking') return 'Asking for the newest version'
  if (u.doing === 'getting') return `Getting the new version, ${u.part}%`
  if (u.problem) return u.problem
  if (u.ready) return `${u.ready.version} is ready. It comes when you restart, and never while an agent works`
  return u.looked ? `The newest version, as of ${clock(new Date(u.looked).toISOString())}` : u.on ? 'Not looked for a newer one yet' : 'Doesn’t look for newer ones'
}
