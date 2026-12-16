import { useEffect, useState } from 'react'
import './runs.css'
import { tell, useOnce } from './ask'
import { openLink } from './browse'
import { B, cx, Icon, Mark } from './kit/kit'
import { shownText } from './shown'
import { ask } from './store'
import type { Id, Program, Task } from './types'

/// Above the message box: what the agent started and that goes on after its turn, such as a website. One quiet line for each.

const FEW = 2
const alive = (p: Program) => p.state === 'running' || p.state === 'starting'
const isOn = (n: string) => (n.startsWith('localhost:') ? `${n} isn’t running` : `“${n}” is closed`)

function Run({ task, p }: { task: Id; p: Program }) {
  const [busy, once] = useOnce(), args = { task, program: p.id }, name = shownText(p.name)
  const start = () => once(() => tell({ cmd: 'task.program.start', args })), off = () => once(() => tell({ cmd: 'task.program.forget', args }))
  return <div className={cx('run-l', alive(p) && 'on')} data-run={p.state} title={p.command ? shownText(p.command) : undefined}>
    {p.state === 'starting' ? <Mark s="work" /> : <Icon n={p.address || p.name.startsWith('localhost:') ? 'globe' : 'monitor'} z={14} />}
    <span className="run-t">{p.state === 'running' ? <><i>Running: </i><b>{name}</b></> : p.state === 'starting' ? <>Starting <b>{name}</b></> : p.state === 'other' ? <>Another program is at <b>{name}</b> now</> : <b>{isOn(name)}</b>}{(p.why || p.command) && <small>{' '}{shownText(p.why ?? p.command!)}</small>}</span>
    <span className="run-b">
      {p.address && (p.state === 'running' || p.state === 'other') && <B k="gho" h={26} title={p.address} aria-label={`Open ${name}`} onClick={() => openLink(p.address!)}>Open</B>}
      {alive(p) ? <B k="gho" h={26} off={busy} title={`Stop ${name}`} aria-label={`Stop ${name}`} onClick={() => once(() => tell({ cmd: 'task.program.stop', args }))}>Stop</B>
        : <>{p.state === 'stopped' && p.command && <B k="gho" h={26} off={busy} title={`Runs: ${shownText(p.command)}`} aria-label={`Start ${name} again`} onClick={start}>Start again</B>}<B k="gho" h={26} icon="x" lab="Take this off the list" off={busy} onClick={off} /></>}
    </span></div>
}

export function Runs({ task }: { task: Task }) {
  const all = task.programs ?? [], [open, setOpen] = useState(false), many = all.length > FEW, on = all.filter((p) => p.state === 'running')
  // Nobody tells when a program of someone else takes or leaves an address, so it's looked up when you come here.
  useEffect(() => {
    const look = () => void ask({ cmd: 'task.program.look', args: { task: task.id } }).catch(() => {})
    look(); addEventListener('focus', look); return () => removeEventListener('focus', look)
  }, [task.id])
  return <div className="runs" role="group" aria-label="Programs that go on">
    {many && <button type="button" className="line" aria-expanded={open} onClick={() => setOpen(!open)}><Icon n="globe" z={14} /><span className="line-t">{open ? <b>{on.length} of {all.length} running</b> : on.length ? <>Running: <b>{on.map((p) => shownText(p.name)).join(', ')}</b></> : <b>{all.length} programs aren’t running</b>}{!open && on.length > 0 && on.length < all.length && <small>{' '}{all.length - on.length} more {all.length - on.length === 1 ? 'isn’t' : 'aren’t'} running</small>}</span><Icon n="chevron-right" z={14} className={cx('tw', open && 'down')} /></button>}
    {(!many || open) && all.map((p) => <Run key={p.id} task={task.id} p={p} />)}
  </div>
}
