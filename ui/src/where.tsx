import { useState } from 'react'
import { B, Icon, Pick } from './kit/kit'
import { piece } from './part'
import { shownName } from './shown'
import { addProject, openAdd } from './start'
import { sAny, useSignal, world } from './store'
import type { Project, Task, WorksIn } from './types'
import { act } from './ui'
import { asked, direct, worksIn } from './works'
import './where.css'

/// Where a new task works, and what stands under an answer that changed files in your own folder.

const Folders = piece(() => import('./where-menu').then(m => m.Folders))
const Workplaces = piece(() => import('./where-menu').then(m => m.Workplaces))

/// In the box of a new task. Without a folder is the normal state, so it's the first in the list.
export function FolderPick({ p, set }: { p?: Project; set: (id: string) => void }) {
  const [on, setOn] = useState(false), shut = () => { setOn(false); setTimeout(() => act.focus?.()) }
  return <span className="drop down"><Pick className={p ? undefined : 'no-f'} data-folder lead={<Icon n={p ? 'folder-git-2' : 'folder'} z={14} />} aria-label={p ? `Folder: ${p.name}` : 'Folder: No folder'} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}>{p ? shownName(p.name) : 'No folder'}</Pick>
    {on && <Folders p={p} set={set} shut={shut} />}</span>
}
/// Under the box, only with a folder. Most people never need it, so it's one quiet line.
export function WorksPick({ works, set, project, once }: { works: WorksIn; set: (w: WorksIn) => void; project?: string; /** Its own copy, only for this task. */ once?: () => void }) {
  useSignal(sAny); const other = works === 'folder' && project && once ? worksIn(project) : undefined
  const [on, setOn] = useState(false), copy = works === 'copy', shut = () => { setOn(false); setTimeout(() => act.focus?.()) }
  return <div className="where"><span className="drop down"><Pick lead={<Icon n={copy ? 'layers' : 'folder'} z={14} />} aria-label={copy ? 'Works in its own copy' : 'Works in the folder itself'} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}>{copy ? 'In its own copy' : 'In the folder itself'}</Pick>
    {on && <Workplaces copy={copy} set={set} shut={shut} />}</span>
    {copy && <small>You look at the changes, then merge them.</small>}
    {other && <span className="where-o" role="status"><small title={other.title}><b dir="auto">{other.title}</b> works here too</small><B k="gho" h={26} onClick={() => { once!(); act.focus?.() }}>Use its own copy</B></span>}</div>
}
/// The very first time, under the box: ways to bring files. You can also just type.
export const FirstWays = ({ set }: { set: (id: string) => void }) => <div className="ways" role="group" aria-label="Or work on files you have">
  <button type="button" onClick={() => void addProject().then((x) => x && set(x.id))}><Icon n="folder" z={16} /><b>Choose a folder</b><small>to work on files you have</small></button>
  <button type="button" onClick={openAdd}><Icon n="plus" z={16} /><b>Clone from GitHub or start from nothing</b></button>
</div>

const Asked = piece(() => import('./folder').then(m => m.Asked))
export function FolderHost() { useSignal(asked.s); return asked.it && <Asked key={JSON.stringify(asked.it)} /> }

export const DoneLine = piece(() => import('./inplace').then(m => m.DoneLine))
const PlaceLater = piece(() => import('./inplace').then(m => m.Place))
const BesideLater = piece(() => import('./inplace').then(m => m.Beside))
/// Read with the other screens, right after the start. The folder menus too: React holds back a piece that
/// still has to be read for a moment, so the first click on Folder took half a second to open its menu.
export const inPlace = [DoneLine, PlaceLater, BesideLater, Folders, Workplaces]
export const Beside = ({ task }: { task: Task }) => (task.beside?.length ? <BesideLater task={task} /> : null)
export function Place({ task }: { task: Task }) {
  const p = world.projects.get(task.project)
  return direct(task) ? <PlaceLater task={task} /> : <small title={shownName(p?.folder ?? '')}>{shownName(p?.name ?? '')}</small>
}
