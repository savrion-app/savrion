import './update.css'
import { B, clock } from './kit/kit'
import { Line, Switch } from './setkit'
import { shell, useWorld } from './store'
import { Bar, Notes, Orb, Problem, waitsForTask } from './update'
import { installerAt, installNow, lookNow, openNew, phaseOf, update, type Updates, updatesNow, useUpdates, whyOf } from './updates'

/// Settings, General: which version this is, how it goes with a newer one, and what to do next.
export function UpdateHeader() {
  const u = useUpdates(), w = useWorld()
  if (!u) return null
  const phase = phaseOf(u), why = u.problem ? whyOf(u.problem, u) : null
  const busy = phase === 'looking' || phase === 'getting', ready = u.ready && (phase === 'ready' || phase === 'waiting' || phase === 'installing' || (why?.calm ?? false))
  const works = [...w.tasks.values()].some(waitsForTask)
  // One click restarts, as in the dialog. When a program an agent started would end, the dialog asks first.
  const restart = () => void installNow(false).then(() => { const n = updatesNow(); if (n?.calm?.runs.length && n.doing === null) openNew() })
  return <section className="set-version" aria-label="Updates" data-phase={phase}>
    <Orb z={32} p={phase === 'getting' ? u.part : undefined} spin={phase === 'looking' || phase === 'installing' || phase === 'waiting'} dot={(!!ready && phase !== 'waiting' && phase !== 'installing') || phase === 'installed'} />
    <div className="ln-t">
      <b>{phase === 'installing' && u.ready ? `Installing Savrion ${u.ready.version}` : `Savrion ${ready ? `${u.ready!.version} is ready` : u.version}`}</b>
      <span role="status">{says(u) || null}</span>
      {/* A copy that wasn't installed is often a build of its own, without notes on GitHub. */}
      {u.can && <span className="upd-meta">{u.looked && <span>Last checked {clock(new Date(u.looked).toISOString())}</span>}<Notes version={u.ready?.version ?? u.version} /></span>}
      {(busy || phase === 'installing') && <Bar p={phase === 'getting' ? u.part : undefined} label={phase === 'getting' ? 'How much of the new version is downloaded' : phase === 'installing' ? 'Restarting' : 'Looking for a new version'} />}
      {u.unsaved && <span role="alert" className="upd-unsaved">Savrion couldn’t save this choice. It may change back next time you open Savrion.</span>}
    </div>
    {/* Only when the desktop window says so: a build of its own (no `kind`) has no installer to point at. */}
    {/* A .deb whose install didn't work: also where the desktop has no password window. */}
    {((!u.can && u.kind === 'uninstalled') || u.kind === 'manual' || (u.admin && u.kind === 'install')) && <div className="version-actions"><B h={32} icon="external-link" title="The newest installer, on GitHub" onClick={() => void shell()?.openUrl(installerAt)}>{u.kind === 'uninstalled' ? 'Get the installer' : 'Get the new version'}</B></div>}
    {u.can && <div className="version-actions">
      {u.unsaved && <B k="gho" onClick={() => void update({ do: 'on', on: u.on })}>Retry</B>}
      {phase === 'waiting' ? <B k="gho" h={32} onClick={() => void update({ do: 'cancel' })}>Don’t restart</B>
        : phase === 'ready' ? <><B k="pri" h={32} off={!!u.doing} onClick={restart}>{works ? 'Restart when agents finish' : 'Restart now'}</B><B k="gho" h={32} aria-haspopup="dialog" onClick={() => openNew()}>What is new</B></>
        : u.ready && phase !== 'installing' && why?.calm ? <B k="gho" h={32} aria-haspopup="dialog" onClick={() => openNew()}>What is new</B>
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
  return <Line r={{ t: 'Look for new versions', ...(u.on ? { note: 'Once a day from GitHub. It can install when you quit or when Savrion is idle in the tray', hint: 'It downloads in the background' } : { hint: 'Off: Savrion doesn’t check by itself. Check now above still works' }),
    ui: <Switch label="Look for new versions" on={u.on} set={(on) => void update({ do: 'on', on })} /> }} />
}
function says(u: Updates) {
  const works = u.calm?.works ?? []
  switch (phaseOf(u)) {
    // Null: the desktop window knows of no place to look. Missing: a window too old to say why.
    case 'cant': return u.kind === null ? 'This copy doesn’t look for new versions.' : 'This copy wasn’t installed, so it doesn’t look for new versions.'
    case 'looking': return 'Asking GitHub for the newest version…'
    case 'getting': return `Downloading the new version, ${u.part}%. You can keep working.`
    case 'installing': return u.admin ? 'Savrion is restarting. It closes, your computer asks for your password to install, and it opens again.' : 'Savrion is restarting. It closes, installs and opens again.'
    case 'waiting': return works.length ? `Restarts by itself when “${works[0]}”${works.length > 1 ? ` and ${works.length - 1} more` : ''} ${works.length > 1 ? 'are' : 'is'} done and you stop typing.` : 'Restarts by itself when you stop typing.'
    case 'ready': return u.admin ? `You have ${u.version}. It installs when you restart Savrion, after your computer asks for your password.` : `You have ${u.version}. It installs when you restart or quit Savrion.`
    // The shade below says what happened. Only a new version that is still here gets a line of its own.
    case 'failed': return u.ready && whyOf(u.problem!, u).calm ? `You have ${u.version}. It installs when you restart${u.admin ? '' : ' or quit'} Savrion.` : ''
    case 'installed': return 'Updated since your last start.'
    case 'off': return 'Automatic updates are off.'
    case 'current': return 'No newer version was found at the last check.'
    default: return 'Not checked yet.'
  }
}
