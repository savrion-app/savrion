import { useEffect, useState } from 'react'
import { Block, Line, Select, Switch } from './setkit'
import { keep, shell } from './store'
import { setStartup, useStartup } from './startup'
import { StayAwake } from './stayawake'
import { UpdateBlock } from './set-updates'

/// General: what Savrion does as a program of this computer.
export function General() {
  const on = useStartup()
  return <div className="set-in"><Block t="This computer">
    <Line r={{ t: 'Start Savrion with Windows', icon: 'moon', note: on === null ? 'This system can’t do that yet' : 'In the tray, without a window. Automations then also run before you open Savrion',
      ui: on === null || on === undefined ? null : <Switch label="Start Savrion with Windows" on={on} set={(x) => void setStartup(x)} /> }} />
    <StayAwake />
    <Editor />
  </Block><UpdateBlock /></div>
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
