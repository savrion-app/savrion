import { useEffect, useState } from 'react'
import { tell } from './ask'
import { Line, Switch } from './setkit'

/// Settings, General: work that a restart of Savrion cut off goes on by itself. The engine does it, also before a window opens.
/// Only Claude Code and Codex: `has_it` in again.rs reads in their own files that they have your message.
export function GoesAgain() {
  const [on, setOn] = useState<boolean | null>(null)
  useEffect(() => { let here = true; void tell({ cmd: 'again.read', args: {} }).then((r) => { if (here && r?.is === 'again') setOn(r.on) }); return () => { here = false } }, [])
  if (on === null) return null
  const set = (to: boolean) => { setOn(to); void tell({ cmd: 'again.set', args: { on: to } }).then((r) => setOn(r?.is === 'again' ? r.on : !to)) }
  return <Line r={{ t: 'Go on with work after a restart', note: on ? 'Claude Code and Codex go on, and use your plan without asking. Other agents, and work that is cut off again soon after, wait for you' : 'Now it waits until you press Continue',
    ui: <Switch label="Go on with work after a restart" on={on} set={set} /> }} />
}
