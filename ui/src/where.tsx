import { useEffect, useState } from 'react'
import { B, cx, Icon, Pick } from './kit/kit'
import { piece } from './part'
import { shownName } from './shown'
import { canGo, inCloud, lastPart, readSpots, spotName, spots, type To } from './spots'
import { agentName, sAny, useSignal, world } from './store'
import type { AgentKind, Project, Task, WorksIn } from './types'
import { act } from './ui'
import { asked, direct, worksIn } from './works'
import './where.css'

/// Where a new task works, and what stands under an answer that changed files in your own folder.

const Folders = piece(() => import('./where-menu').then(m => m.Folders))
/// Which branch. Nothing for a folder without branches.
export const BranchPick = piece(() => import('./branches').then(m => m.BranchPick))
const Spots = piece(() => import('./spot-menu').then(m => m.Spots)), FoldersThere = piece(() => import('./spot-menu').then(m => m.FoldersThere))
const BrowseThere = piece(() => import('./spot-menu').then(m => m.BrowseThere)), SpotAbout = piece(() => import('./spot-menu').then(m => m.SpotAbout))

/// In the box of a new task. Without a folder is the normal state, so it's the first in the list. On another computer it's a folder there.
export function FolderPick({ p, set }: { p?: Project; set: (id: string) => void }) {
  const [on, setOn] = useState(false), [browse, setBrowse] = useState(false), shut = () => { setOn(false); setTimeout(() => act.focus?.()) }
  useSignal(spots.s)
  const { to } = spots
  if (to && to.kind !== 'cloud') {
    const name = to.folder ? shownName(lastPart(to.folder)) : 'Choose a folder'
    return <span className="drop down"><Pick data-folder lead={<Icon n="folder" z={14} />} title={to.folder ? shownName(to.folder) : undefined} aria-label={`Folder on ${spotName(to)}: ${name}`} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}>{name}</Pick>
      {on && <FoldersThere to={to} shut={shut} browse={() => setBrowse(true)} />}{browse && <BrowseThere to={to} close={() => { setBrowse(false); setTimeout(() => act.focus?.()) }} />}</span>
  }
  return <span className="drop down"><Pick className={p ? undefined : 'no-f'} data-folder lead={<Icon n="folder" z={14} />} aria-label={p ? `Folder: ${p.name}` : 'Folder: No folder'} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}>{p ? shownName(p.name) : 'No folder'}</Pick>
    {on && <Folders p={p} set={set} shut={shut} />}</span>
}
/// What is different when it runs somewhere else: one line, where you choose it.
function there(to: To, p: Project | undefined, agent: AgentKind | undefined) {
  if (to.kind === 'cloud') return !inCloud(agent) ? `${agent ? agentName(agent) : 'This agent'} can’t work in the cloud from here. Choose Codex, or this computer.`
    : `Uses your ChatGPT plan. ${p ? 'It works from GitHub, so what you didn’t push isn’t in it.' : 'Without a project it starts with nothing.'}`
  return spots.of(to.on)?.problem ? 'Savrion couldn’t connect the last time. It tries again when you send.' : 'Files stay there, so there is no Undo here.'
}
/// Under the box. Most people never need it, so it's one quiet line, and without a folder and another computer it isn't there.
export function WorksPick({ works, set, p, agent, once }: { works: WorksIn; set: (w: WorksIn) => void; p?: Project; agent?: AgentKind; /** Its own copy, only for this task. */ once?: () => void }) {
  useSignal(sAny); useSignal(spots.s); useEffect(readSpots, [])
  const { to } = spots, other = !to && works === 'folder' && p && once ? worksIn(p.id) : undefined
  const [on, setOn] = useState(false), copy = works === 'copy', shut = () => { setOn(false); setTimeout(() => act.focus?.()) }
  if (!p && !canGo(agent)) return null
  const name = to ? (to.kind === 'cloud' ? 'In the cloud' : `On ${spotName(to)}`) : !p ? 'On this computer' : copy ? 'In its own copy' : 'In the folder itself'
  return <div className="where"><span className="drop down"><Pick lead={<Icon n={to?.kind === 'cloud' ? 'globe' : to || !p ? 'monitor' : copy ? 'layers' : 'monitor'} z={14} />} aria-label={`Works ${name[0].toLowerCase()}${name.slice(1)}`} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}>{name}</Pick>
    {on && <Spots agent={agent} copy={p ? copy : undefined} set={set} shut={shut} />}</span>
    {to ? <small role="status">{there(to, p, agent)}</small> : p?.base && <BranchPick key={works} project={p.id} begin={copy} copy={once ?? (() => set('copy'))} />}
    {!to && p && copy && <small>You look at the changes, then merge them.</small>}
    {other && <span className="where-o" role="status"><small title={other.title}><b dir="auto">{other.title}</b> works here too</small><B k="gho" h={26} onClick={() => { once!(); act.focus?.() }}>Use its own copy</B></span>}</div>
}
/// Above a chat that runs somewhere else.
function SpotPlace({ task }: { task: Task }) {
  const [on, setOn] = useState(false), x = task.spot!, cloud = x.kind === 'cloud', name = spotName(x), folder = x.folder && shownName(cloud ? x.folder.split(/[\\/]/).filter(Boolean).at(-1) ?? '' : lastPart(x.folder))
  useSignal(spots.s); useEffect(readSpots, [])
  return <span className="drop down place"><button type="button" className={cx('place-b', on && 'on')} title={x.folder ? shownName(x.folder) : undefined} aria-label={`Runs ${cloud ? 'in the cloud' : `on ${name}`}${folder ? `, folder ${folder}` : ''}`} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}><Icon n={cloud ? 'globe' : 'monitor'} z={13} /><span className="place-n">{name}{folder && ` · ${folder}`}</span><Icon n="chevron-down" z={11} /></button>
    {on && <SpotAbout task={task} shut={() => setOn(false)} />}</span>
}
const Asked = piece(() => import('./folder').then(m => m.Asked))
export function FolderHost() { useSignal(asked.s); return asked.it && <Asked key={JSON.stringify(asked.it)} /> }

export const DoneLine = piece(() => import('./inplace').then(m => m.DoneLine))
const PlaceLater = piece(() => import('./inplace').then(m => m.Place))
const BesideLater = piece(() => import('./inplace').then(m => m.Beside))
/// Read with the other screens, right after the start. The folder menus too: React holds back a piece that
/// still has to be read for a moment, so the first click on Folder took half a second to open its menu.
export const inPlace = [DoneLine, PlaceLater, BesideLater, Folders, Spots, BranchPick]
export const Beside = ({ task }: { task: Task }) => (task.beside?.length ? <BesideLater task={task} /> : null)
export function Place({ task }: { task: Task }) {
  const p = world.projects.get(task.project)
  if (task.spot) return <SpotPlace task={task} />
  return direct(task) ? <PlaceLater task={task} /> : <small title={shownName(p?.folder ?? '')}>{shownName(p?.name ?? '')}</small>
}
