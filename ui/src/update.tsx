import { useEffect } from 'react'
import './update.css'
import { Savrion, B, Dialog } from './kit/kit'
import type { Task } from './protocol'
import { busy, useSignal, useWorld } from './store'
import { asked, openNew, update, type Updates, useUpdates } from './updates'

/// The one quiet line in the sidebar, and what is new when you click on it. It never opens by itself.
export function UpdateLine() {
  const u = useUpdates()
  const what = u && (u.doing === 'waiting' || u.doing === 'installing' || (u.ready && u.on) ? u.ready : null), done = u?.done
  if (!u) return null
  const under = !what ? 'See what is new' : u.doing === 'installing' ? 'Savrion restarts now' : u.doing === 'waiting' ? waits(u) : 'Restart when it suits you'
  return (what || done) && <button type="button" className="nav upd" aria-haspopup="dialog" onClick={() => openNew()}><Savrion z={16} /><span>{what ? 'New version' : `Savrion is now ${done!.version}`}<small title={under}>{under}</small></span></button>
}
/// Next to the screens and not in the sidebar, which goes away in a narrow window (main.tsx).
export function NewVersion() {
  const u = useUpdates(); useSignal(asked.s)
  return u && asked.open ? <WhatsNew u={u} close={() => { openNew(false); if (!u.ready && u.done) void update({ do: 'seen' }); else if (u.calm && u.doing !== 'waiting') void update({ do: 'cancel' }) }} /> : null
}
/// One name, and how many more.
const named = (all: string[]) => `“${all[0]}”${all.length > 1 ? ` and ${all.length - 1} more` : ''}`
const waits = (u: Updates) => (u.calm?.works.length ? `Restarts after ${named(u.calm.works)}` : 'Restarts when you stop typing')

// Match the task checks in engine/src/hub.rs calm(). The engine checks again on click.
export const waitsForTask = (t: Task) => !t.deleted && (busy(t) || t.state === 'question' ||
  t.state === 'merging' || !!t.running_checks || !!t.setup?.running || !!t.setup?.waits)

function WhatsNew({ u, close }: { u: Updates; close: () => void }) {
  const w = useWorld(), it = u.ready ?? u.done, works = [...w.tasks.values()].some(waitsForTask), runs = u.doing === null && u.calm?.runs.length ? u.calm.runs : null
  // Nothing is left to show: it was seen, or thrown away.
  useEffect(() => { if (!it) openNew(false) }, [it])
  if (!it) return null
  const waiting = u.doing === 'waiting', going = u.doing === 'installing'
  return <Dialog label={`What is new in Savrion ${it.version}`} close={close} className="upd-d">
    <header><Savrion z={40} /><div><h2>Savrion {it.version}</h2><p>{u.ready ? `You have ${u.version}` : 'You have it now'}</p></div></header>
    <ul>{it.news.map((n) => <li key={n} dir="auto">{n}</li>)}</ul>
    {u.problem && <p className="upd-n" role="alert">{u.problem}</p>}
    {u.ready && <p className="upd-n" role="status">{going ? 'Savrion closes now and comes back in a few seconds.'
      : waiting ? `${u.calm?.works.length ? `${named(u.calm.works)} isn’t done yet. ` : ''}Savrion restarts by itself when no agent works and you aren’t typing.`
      : runs ? `This ends ${named(runs)}, which an agent started. You can start it again from its chat.`
      : works ? 'Savrion waits until no agent works. Your chats stay, and so does what you typed and didn’t send.'
      : 'A restart takes a few seconds. Your chats stay, and so does what you typed and didn’t send.'}</p>}
    <div className="acts">{!u.ready ? <B k="pri" h={34} data-first onClick={close}>Close</B>
      : waiting ? <><B k="pri" h={34} data-first onClick={close}>Fine</B><B k="gho" h={34} onClick={() => void update({ do: 'cancel' })}>Don’t restart</B></>
      : <><B k="pri" h={34} data-first off={going || !!u.doing} onClick={() => void update({ do: 'install', anyway: !!runs })}>{runs ? 'Restart anyway' : works ? 'Restart when they’re done' : 'Restart now'}</B><B k="gho" h={34} off={going} onClick={close}>Later</B></>}</div>
  </Dialog>
}
