import { useEffect, useRef, useState } from 'react'
import './spots.css'
import { B, Dialog, Icon, Mark, Menu, type MenuItem } from './kit/kit'
import { groups } from './kit/more'
import { shownName } from './shown'
import { inCloud, lastPart, remember, remembered, spotName, spots, type To } from './spots'
import { agentName, ask, useSignal } from './store'
import type { AgentKind, Computer, ComputerFolders, Problem, Task, WorksIn } from './types'
import { go } from './ui'

/// The menus about where a task runs. Read when you first open one.

const has = (c: Computer) => c.problem ? 'Couldn’t connect the last time' : c.seen ? c.seen.agents.length ? c.seen.agents.map((a) => agentName(a.agent)).join(', ') : 'No agent found there' : 'Not connected yet'
/// On this computer: in the folder itself, or in a copy. Then what else you have.
export function Spots({ agent, copy, set, shut }: { agent?: AgentKind; /** None: without a folder. */ copy?: boolean; set?: (w: WorksIn) => void; shut: () => void }) {
  useSignal(spots.s)
  const { to, list } = spots, here = (w: WorksIn) => () => { spots.go(null); set?.(w) }
  const own: MenuItem[] = copy === undefined ? [{ t: 'This computer', icon: 'monitor', radio: true, on: !to, do: () => spots.go(null) }]
    : [{ t: 'In the folder itself', sub: 'Changes are there at once, and you can undo almost all of them', icon: 'monitor', radio: true, on: !to && !copy, do: here('folder') },
      { t: 'In its own copy', sub: 'Useful when several tasks change the same files, or to look before it counts', icon: 'layers', radio: true, on: !to && copy, do: here('copy') }]
  const others = (list?.all ?? []).map((c): MenuItem => ({ t: c.name, sub: has(c), icon: c.kind === 'wsl' ? 'square-terminal' : 'monitor', radio: true, on: to?.on === c.id && to.kind !== 'cloud', do: () => spots.go({ on: c.id, kind: c.kind, folder: remembered(c.id) }) }))
  const cloud: MenuItem[] = inCloud(agent) ? [{ t: `${agentName(agent!)} cloud`, sub: 'Runs at OpenAI, also when this computer is off. It counts toward your ChatGPT plan', icon: 'globe', radio: true, on: to?.kind === 'cloud', do: () => spots.go({ on: '', kind: 'cloud', folder: '' }) }] : []
  return <Menu className="works" label="Where it works" close={shut} items={groups(own, others, cloud, list ? [{ t: 'Add a computer', icon: 'plus', do: () => go({ at: 'settings', page: 'computers' }) }] : null)} />
}

/// The folder on that computer. The ones you used first.
export function FoldersThere({ to, shut, browse }: { to: To; shut: () => void; browse: () => void }) {
  const used = [...new Set([to.folder, ...(spots.of(to.on)?.folders ?? [])])].filter(Boolean)
  return <Menu className="projects" label={`Folder on ${spotName(to)}`} close={shut} items={groups(
    used.map((f): MenuItem => ({ t: shownName(lastPart(f)), sub: shownName(f), icon: 'folder', radio: true, on: f === to.folder, do: () => pick(to, f) })),
    [{ t: used.length ? 'Another folder' : 'Choose a folder', icon: 'folder', do: browse }])} />
}
function pick(to: To, folder: string) { remember(to.on, folder); spots.go({ ...to, folder }) }

/// Looks through the folders of the other computer, one at a time.
export function BrowseThere({ to, close }: { to: To; close: () => void }) {
  const [at, setAt] = useState<ComputerFolders | null>(null), [bad, setBad] = useState(''), [wait, setWait] = useState(true), turn = useRef(0), name = spotName(to)
  const look = (folder: string) => {
    const mine = ++turn.current
    setWait(true); setBad('')
    ask({ cmd: 'computer.folders', args: { id: to.on, folder } }).then((r) => { if (mine === turn.current && r.is === 'computer_folders') { setAt(r.folders); setWait(false) } }, (p: Problem) => { if (mine === turn.current) { setBad(p.text); setWait(false) } })
  }
  useEffect(() => { look(to.folder); return () => { turn.current++ } }, [])
  const up = at && at.folder !== '/' ? at.folder.replace(/\/[^/]+\/?$/, '') || '/' : null, inside = (n: string) => `${at!.folder === '/' ? '' : at!.folder}/${n}`
  return <Dialog label={`Folder on ${name}`} close={close} className="spot-f">
    <h2>Folder on {name}</h2>
    <p className="spot-at" title={at?.folder}>{at ? <bdi>{shownName(at.folder)}</bdi> : bad ? '' : `Connecting to ${name}`}</p>
    {bad && <p className="spot-bad" role="alert"><Mark s="warn" /><span>{bad}</span></p>}
    <div className="spot-l scroll" aria-busy={wait}>
      {up && <button type="button" className="nav" disabled={wait} onClick={() => look(up)}><Icon n="arrow-left" /><span>Up</span></button>}
      {at?.inside.map((n) => <button key={n} type="button" className="nav" disabled={wait} title={shownName(n)} onClick={() => look(inside(n))}><Icon n="folder" /><span dir="auto">{shownName(n)}</span></button>)}
      {at && !at.inside.length && <p className="dim">No folders in here</p>}
      {!at && wait && <p className="dim" role="status"><Mark s="work" /> One moment</p>}
    </div>
    <div className="acts"><B k="gho" onClick={close}>Cancel</B>{bad && <B onClick={() => look(at?.folder ?? '')}>{at ? 'Try again' : 'Start in the home folder'}</B>}<B k="pri" off={!at || wait} onClick={() => { pick(to, at!.folder); close() }}>Use this folder</B></div>
  </Dialog>
}

/// Behind the name of the computer above a chat: what is different there, in plain words.
export function SpotAbout({ task, shut }: { task: Task; shut: () => void }) {
  const x = task.spot!, cloud = x.kind === 'cloud', name = spotName(x)
  return <Menu className="works end" label={`Runs on ${name}`} close={shut} items={groups([
    { t: cloud ? 'Runs in the cloud of OpenAI' : `Runs on ${name}`, sub: x.folder ? shownName(x.folder) : 'Without a project', icon: cloud ? 'globe' : 'monitor', off: true },
    { t: 'No Undo and no list of changes', sub: cloud ? 'What it makes stays there. Ask it for a pull request, or open it on chatgpt.com/codex' : `The files stay on ${name}. Ask the agent to show or undo what it changed`, icon: 'undo-2', off: true },
    { t: 'What it uses', sub: cloud ? 'It counts toward your ChatGPT plan' : `It uses the account that is signed in on ${name}`, icon: 'zap', off: true },
    ...(cloud ? [{ t: 'What it may do', sub: 'It works on a computer of OpenAI, not on yours. So Plan first, Ask me and Full access don’t count there', icon: 'shield-check', off: true } satisfies MenuItem] : []),
  ], cloud ? null : [{ t: 'Open your computers', icon: 'settings', do: () => go({ at: 'settings', page: 'computers' }) }])} />
}
