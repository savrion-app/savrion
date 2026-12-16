import { useEffect } from 'react'
import { B, Dialog } from './kit/kit'
import { keep, Signal, useSignal, withShell } from './store'
import type { Starts } from './types'
import { say } from './ui'

/// Starting with Windows, in the tray. Automations only run while Savrion does, so the first one that starts by itself asks for
/// it, once. The switch is in Settings, General.

/// undefined: not known yet. null: this system can't.
let now: boolean | null | undefined, asks = false
const s = new Signal()
const read = () => new Promise<boolean | null>((y) => withShell((l) => void l.startup().then((x) => { now = x; s.fire(); y(x) }, () => { now = null; s.fire(); y(null) })))
/// Read again each time, because it can be switched off in Windows too.
export function useStartup() { useSignal(s); useEffect(() => { void read() }, []); return now }
export const setStartup = (on: boolean) => new Promise<boolean>((y) => withShell((l) => void l.setStartup(on).then(() => true, () => { say('Windows didn’t allow that. Try it again, or look in Windows Settings, Apps, Startup.'); return false }).then((ok) => { void read(); y(ok) })))

/// After an automation was switched on.
export async function offerStartup(x: Starts) {
  if (x.on === 'hand' || keep.get('startup-asked', false) || await read() !== false) return
  keep.set('startup-asked', true); asks = true; s.fire()
}
export function OfferStartup() {
  useSignal(s)
  if (!asks) return null
  const shut = () => { asks = false; s.fire() }
  return <Dialog label="Start Savrion with Windows?" close={shut} className="au-yes"><h2>Start Savrion with Windows?</h2>
    <p>Automations only run while Savrion is on. After a restart of this computer they wait until you open it.</p>
    <p>It can start by itself when you sign in, quietly in the tray. You can change this in Settings, General.</p>
    <div className="acts"><B k="pri" h={34} data-first onClick={() => { shut(); void setStartup(true).then((ok) => { if (ok) say('Savrion starts with Windows from now on') }) }}>Start with Windows</B><B k="gho" h={34} onClick={shut}>Not now</B></div></Dialog>
}
