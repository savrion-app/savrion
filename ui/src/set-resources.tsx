import { Fragment, useCallback, useMemo, useState } from 'react'
import { tell } from './ask'
import { AgentLogo, B, count, Icon, Mark, signOf } from './kit/kit'
import { KeptAfter } from './set-held'
import { byAgent, bytes, useAsk } from './setdata'
import { agentName, useSignal, useWorld, sAny } from './store'
import { openTask } from './ui'
import type { TaskState } from './types'
import './set-meters.css'

/// Settings, Storage and memory: what Savrion rescued from a delete, the room on the drive, and what each task takes of this computer now.

const words: Record<TaskState, string> = { starting: 'Starting', working: 'Working', question: 'Waiting for you', stopped: 'Stopped by you', failed: 'Failed', ready: 'Ready to review', answered: 'Answered', done: 'Done', merging: 'Merging', merged: 'Merged' }
export function Resources() {
  const w = useWorld(); useSignal(sAny)
  const { data, problem, again } = useAsk({ cmd: 'resources.read', args: {} }, 'resources', 2000), drive = useAsk({ cmd: 'storage.read', args: {} }, 'storage'), disk = drive.data?.storage, r = data?.resources
  const [held, setHeld] = useState(0), [idle, setIdle] = useState(false), read = drive.again, changed = useCallback(() => void read(), [])
  const copies = useMemo(() => new Map(disk?.copies.map((c) => [c.task, c.size])), [disk])
  // Only when deleting something here would help.
  const full = !!disk && disk.size > 0 && disk.free < disk.size * 0.05 && held > 0, mine = disk?.copies.reduce((n, c) => n + c.size, 0) ?? 0
  // The rescued files come first and wait for nothing: whoever misses a file shouldn't have to look for it.
  const above = <>
    <KeptAfter sum={setHeld} changed={changed} />
    <section className="block res-d" aria-label="Space on the drive"><div className="block-h"><h2 title={disk && `Where Savrion keeps its files: ${disk.folder}`}>Space on the drive</h2><span className="res-cpu">{disk ? `${bytes(disk.free)} free` : drive.problem ? '' : 'Measuring'}</span></div>
      {drive.problem && !disk && <p className="nothing-s" role="alert">{drive.problem.text} <B k="gho" h={26} onClick={() => void read()}>Try again</B></p>}
      {full && <p className="block-n">The drive is nearly full. The rescued files above take {bytes(held)}, until you delete them for good.</p>}
      <div className="ln"><span className="ln-t"><b>Copies of the code</b><span>{!disk ? 'One for each task' : disk.copies.length ? `${count(disk.copies.length, 'copy', 'copies')}, one for each task` : 'None now. A task in its own copy of the code makes one'}</span></span><span className="val">{disk ? bytes(mine) : '…'}</span></div></section>
  </>
  if (!r) return <div className="set-in res">{above}<section aria-label="Agents on this computer">{problem ? <p className="nothing-s" role="alert">{problem.text} <B k="gho" h={26} onClick={() => void again()}>Try again</B></p> : <div className="wait-s tall" aria-label="Measuring" />}</section></div>
  const load = new Map(r.loads.filter((l) => l.task).map((l) => [l.task!, l])), own = r.loads.find((l) => !l.task), sum = r.loads.reduce((n, l) => n + l.memory, 0)
  const live = [...w.tasks.values()].filter((t) => !t.deleted && (load.has(t.id) || (t.state !== 'merged' && copies.has(t.id)))).sort((a, b) => (load.get(b.id)?.memory ?? 0) - (load.get(a.id)?.memory ?? 0) || b.since.localeCompare(a.since))
  const merged = [...copies].filter(([id]) => w.tasks.get(id)?.state === 'merged' && !load.has(id)), known = new Set([...live.map((t) => t.id), ...merged.map(([id]) => id)]), rest = [...copies].filter(([id]) => !known.has(id))
  const add = (l: [string, number][]) => l.reduce((n, [, s]) => n + s, 0), size = (id: string) => (copies.has(id) ? bytes(copies.get(id)!) : disk ? '0 MB' : '…')
  // Everything that isn't Savrion's: the rest of what is in use.
  const other = Math.max(0, r.memory - r.free - sum), pct = (n: number) => `${(n / r.memory) * 100}%`
  // At rest the few that use the most, and any that keeps something running; the rest is one click away.
  const top = live.filter((t) => load.has(t.id)), shown = idle ? live : top.filter((t, i) => i < 4 || !!load.get(t.id)?.goes_on.length), hidden = live.length - shown.length
  return <div className="set-in res">
    {above}
    <section aria-label="Agents on this computer"><div className="block-h res-top"><h2>Agents on this computer</h2><span className="res-cpu">Processor {Math.round(r.cpu)}%</span></div>
    <div className="res-h">
    <div className="res-bar" role="img" aria-label={`Savrion and its agents use ${bytes(sum)}, other programs ${bytes(other)}, and ${bytes(r.free)} is free`}>{r.loads.filter((l) => l.memory).sort((a, b) => b.memory - a.memory).map((l) => <i key={l.task ?? 'own'} style={{ width: pct(l.memory) }} title={`${l.task ? w.tasks.get(l.task)?.title ?? 'A task' : 'Savrion itself'}, ${bytes(l.memory)}`} />)}<u style={{ width: pct(other) }} title={`Other programs, ${bytes(other)}`} /></div>
      <span title={`Savrion and its agents in colour, other programs in grey. ${bytes(r.free)} is free`}><b>{bytes(sum)}</b> of {bytes(r.memory)} of memory</span>
    </div>
    <div className="tab" role="table" aria-label="Tasks">
      <div role="row" className="tab-h"><span role="columnheader">Task</span><span role="columnheader">State</span><span role="columnheader">Memory</span><span role="columnheader">Processor</span><span role="columnheader">Disk</span></div>
      {byAgent(shown, (t) => t.agent).map(([agent, part]) => <Fragment key={agent}><div role="row" className="tab-g"><span role="cell"><AgentLogo a={agent} z={14} />{agentName(agent)}</span></div>{part.map((t) => { const l = load.get(t.id); return <Fragment key={t.id}><button type="button" role="row" className="tab-r" title={`Open ${t.title}`} onClick={() => openTask(t)}><span role="cell"><b>{t.title}</b></span><span role="cell"><Mark s={l || t.state !== 'answered' ? signOf(t.state) : 'idle'} />{l ? words[t.state] : t.state === 'question' || t.state === 'ready' ? words[t.state] : t.state === 'answered' ? 'Asleep' : words[t.state]}</span><span role="cell" className={l ? 'much' : undefined}>{l ? bytes(l.memory) : '0 MB'}</span><span role="cell">{l ? `${Math.round(l.cpu)}%` : '0%'}</span><span role="cell">{size(t.id)}</span></button>
        {l?.goes_on.map((g) => <div role="row" key={g.id} className="tab-r res-g"><span role="cell"><Icon n="globe" z={14} className="dim" /><b title={g.name}>{g.name}</b><small title="goes on until you stop it">goes on until you stop it</small></span><span role="cell"><B k="gho" h={26} aria-label={`Stop ${g.name}`} onClick={() => void tell({ cmd: 'task.program.stop', args: { task: t.id, program: g.id } }).then(() => again())}>Stop</B></span><span role="cell">{bytes(g.memory)}</span><span role="cell" /><span role="cell" /></div>)}</Fragment> })}</Fragment>)}
      <div role="row" className="tab-r"><span role="cell"><b title="Savrion itself: the window and its engine">Savrion itself</b></span><span role="cell" /><span role="cell" className="much">{bytes(own?.memory ?? 0)}</span><span role="cell">{Math.round(own?.cpu ?? 0)}%</span><span role="cell">{disk ? bytes(disk.other + disk.chats + disk.files) : '…'}</span></div>
      {merged.length > 0 && <div role="row" className="tab-r"><span role="cell"><b title={`${count(merged.length, 'merged task')}: their copies of the code`}>{count(merged.length, 'merged task')}</b></span><span role="cell" /><span role="cell">0 MB</span><span role="cell">0%</span><span role="cell" className="much">{bytes(add(merged))}</span></div>}
      {rest.length > 0 && <div role="row" className="tab-r"><span role="cell"><b title={`${count(rest.length, 'deleted task')}: their copies stay for 30 days, for Undo`}>{count(rest.length, 'deleted task')}</b></span><span role="cell" /><span role="cell">0 MB</span><span role="cell">0%</span><span role="cell">{bytes(add(rest))}</span></div>}
    </div>
    {(hidden > 0 || idle) && <B k="gho" className="more-b" aria-expanded={idle} onClick={() => setIdle(!idle)}>{idle ? 'Fewer' : `${count(hidden, 'more task')}`}<Icon n={idle ? 'chevron-down' : 'chevron-right'} z={12} className="dim" /></B>}
    <p className="block-n res-sleep" title="Your chats and files stay here">Saving memory: idle agents go to sleep after 5 minutes. Your next message wakes them.</p></section>
  </div>
}
