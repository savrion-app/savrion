import { useEffect, useState } from 'react'
import { tell } from './ask'
import { Line, Switch } from './setkit'
import type { Awake } from './types'

/// Settings, General: keeping this computer awake. The engine does it, also while no window is open.
export function StayAwake() {
  const [a, setA] = useState<Awake | null>(null)
  useEffect(() => {
    let here = true
    const read = () => void tell({ cmd: 'awake.read', args: {} }).then((r) => { if (here && r?.is === 'awake') setA(r.awake) })
    read(); const i = setInterval(read, 10_000)
    return () => { here = false; clearInterval(i) }
  }, [])
  if (!a) return null
  const set = (c: Partial<Awake>) => { const x = { on: a.on, battery: a.battery, ...c }; void tell({ cmd: 'awake.set', args: { on: x.on, battery: x.battery } }).then((r) => { if (r?.is === 'awake') setA(r.awake) }) }
  if (a.cannot) return <Line r={{ t: 'Stay awake while an agent works', icon: 'cup', note: 'This system can’t do that yet' }} />
  return <>
    <Line r={{ t: 'Stay awake while an agent works', icon: 'cup', note: `${a.now ? 'It keeps this computer awake now. ' : ''}Also in the 10 minutes before an automation starts. The screen can still go off. When you close the lid, Windows decides`,
      ui: <Switch label="Stay awake while an agent works" on={a.on} set={(on) => set({ on })} /> }} />
    {a.on && <Line r={{ t: 'Also on the battery', icon: 'battery', note: 'Otherwise only while it’s plugged in. Windows can still let it sleep on the battery', ui: <Switch label="Also stay awake on the battery" on={a.battery} set={(battery) => set({ battery })} /> }} />}
  </>
}
