import './update.css'
import { B, clock } from './kit/kit'
import { Line, Switch } from './setkit'
import { Bar, Notes, Orb, Problem } from './update'
import { lookNow, openNew, phaseOf, update, type Updates, useUpdates, whyOf } from './updates'

/// Settings, General: which version this is, how it goes with a newer one, and what to do next.
export function UpdateHeader() {
  const u = useUpdates()
  if (!u) return null
  const phase = phaseOf(u), why = u.problem ? whyOf(u.problem, u) : null
  const busy = phase === 'looking' || phase === 'getting', ready = u.ready && (phase === 'ready' || (why?.calm ?? false))
  return <section className="set-version" aria-label="Updates" data-phase={phase}>
    <Orb z={44} p={phase === 'getting' ? u.part : undefined} spin={phase === 'looking' || phase === 'installing' || phase === 'waiting'} dot={!!ready || phase === 'installed'} />
    <div className="ln-t">
      <b>Savrion {ready ? `${u.ready!.version} is ready` : u.version}</b>
      <span role="status">{says(u) || null}</span>
      {/* A copy that wasn't installed is often a build of its own, without notes on GitHub. */}
      {u.can && <span className="upd-meta">{u.looked && <span>Last checked {clock(new Date(u.looked).toISOString())}</span>}<Notes version={u.ready?.version ?? u.version} /></span>}
      {busy && <Bar p={phase === 'getting' ? u.part : undefined} label={phase === 'getting' ? 'How much of the new version is here' : 'Looking for a new version'} />}
      {u.unsaved && <span role="alert" className="upd-unsaved">Savrion couldn’t save this choice. It may change back next time you open Savrion.</span>}
    </div>
    {u.can && <div className="version-actions">
      {u.unsaved && <B k="gho" onClick={() => void update({ do: 'on', on: u.on })}>Retry</B>}
      {phase === 'waiting' ? <B k="gho" h={32} onClick={() => void update({ do: 'cancel' })}>Don’t restart</B>
        : u.ready && phase !== 'installing' && (!why || why.calm) ? <B k={why ? 'def' : 'pri'} h={32} aria-haspopup="dialog" onClick={() => openNew()}>What is new</B>
        : phase === 'installed' ? <B h={32} aria-haspopup="dialog" onClick={() => openNew()}>What is new</B>
        : busy || phase === 'installing' || why?.step ? null
        : <B h={32} onClick={() => void lookNow()}>Check now</B>}
    </div>}
    {why && <Problem why={why} u={u} />}
  </section>
}
export function UpdatePreference() {
  const u = useUpdates()
  if (!u?.can) return null
  return <Line r={{ t: 'Look for new versions', icon: 'update', note: u.on ? 'Savrion checks GitHub once a day and downloads a new version in the background. It can install when you quit or when Savrion is idle in the tray.'
    : 'Off: Savrion doesn’t check by itself. Check now in the line above still works.',
    ui: <Switch label="Look for new versions" on={u.on} set={(on) => void update({ do: 'on', on })} /> }} />
}
function says(u: Updates) {
  switch (phaseOf(u)) {
    case 'cant': return 'This copy wasn’t installed, so it doesn’t look for new versions.'
    case 'looking': return 'Asking GitHub for the newest version…'
    case 'getting': return `Getting the new version, ${u.part}%. You can keep working.`
    case 'installing': return 'Savrion is restarting.'
    case 'waiting': return u.calm?.works.length ? `Restarts by itself when agents finish and you stop typing.` : 'Restarts by itself when you stop typing.'
    case 'ready': return `You have ${u.version}. It installs when you restart or quit Savrion.`
    // The shade below says what happened. Only a new version that is still here gets a line of its own.
    case 'failed': return u.ready && whyOf(u.problem!, u).calm ? `You have ${u.version}. It installs when you restart or quit Savrion.` : ''
    case 'installed': return 'Updated since your last start.'
    case 'off': return 'Automatic updates are off.'
    case 'current': return 'No newer version was found at the last check.'
    default: return 'Not checked yet.'
  }
}
