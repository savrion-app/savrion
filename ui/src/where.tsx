import { lazy, Suspense, useState } from 'react'
import { B, Icon, Menu, type MenuItem, Pick } from './kit/kit'
import { part } from './part'
import { shownName } from './shown'
import { addProject, openAdd } from './start'
import { sAny, useSignal, world } from './store'
import type { Project, Task, WorksIn } from './types'
import { act } from './ui'
import { asked, direct, worksIn } from './works'
import './where.css'

/// Where a new task works, and what stands under an answer that changed files in your own folder.

const recent = () => [...world.projects.values()].sort((a, b) => b.used.localeCompare(a.used))

/// In the box of a new task. Without a folder is the normal state, so it's the first in the list.
export function FolderPick({ p, set }: { p?: Project; set: (id: string) => void }) {
  const [on, setOn] = useState(false), shut = () => { setOn(false); setTimeout(() => act.focus?.()) }, list = recent()
  return <span className="drop down"><Pick className={p ? undefined : 'no-f'} data-folder lead={<Icon n={p ? 'folder-git-2' : 'folder'} z={14} />} aria-label={p ? `Folder: ${p.name}` : 'Folder: none'} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}>{p ? shownName(p.name) : 'No folder'}</Pick>
    {on && <Menu className="projects" label="Folder" close={shut} items={[{ t: 'No folder', sub: 'Just a chat. Files it makes are kept with it', icon: 'message-square', radio: true, on: !p, do: () => set('') }, null,
      ...list.map((x): MenuItem => ({ t: shownName(x.name), sub: shownName(x.folder), icon: 'folder-git-2', radio: true, on: x.id === p?.id, do: () => set(x.id) })), ...(list.length ? [null] : []),
      { t: 'Choose a folder', icon: 'folder', do: () => void addProject().then((x) => x && set(x.id)) }, { t: 'Clone from GitHub or start from nothing', icon: 'plus', do: openAdd }]} />}</span>
}
/// Under the box, only with a folder. Most people never need it, so it's one quiet line.
export function WorksPick({ works, set, project, once }: { works: WorksIn; set: (w: WorksIn) => void; project?: string; /** Its own copy, only for this task. */ once?: () => void }) {
  useSignal(sAny); const other = works === 'folder' && project && once ? worksIn(project) : undefined
  const [on, setOn] = useState(false), copy = works === 'copy', shut = () => { setOn(false); setTimeout(() => act.focus?.()) }
  return <div className="where"><span className="drop down"><Pick lead={<Icon n={copy ? 'layers' : 'folder'} z={14} />} aria-label={copy ? 'Works in its own copy' : 'Works in the folder itself'} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}>{copy ? 'In its own copy' : 'In the folder itself'}</Pick>
    {on && <Menu className="works" label="Where it works" close={shut} items={[{ t: 'In the folder itself', sub: 'Changes are there at once, and you can undo almost all of them', icon: 'folder', radio: true, on: !copy, do: () => set('folder') }, { t: 'In its own copy', sub: 'Useful when several tasks change the same files, or to look before it counts', icon: 'layers', radio: true, on: copy, do: () => set('copy') }]} />}</span>
    {copy && <small>You look at the changes, then merge them.</small>}
    {other && <span className="where-o" role="status"><small title={other.title}><b dir="auto">{other.title}</b> works here too</small><B k="gho" h={26} onClick={() => { once!(); act.focus?.() }}>Use its own copy</B></span>}</div>
}
/// The very first time, under the box: ways to bring files. You can also just type.
export const FirstWays = ({ set }: { set: (id: string) => void }) => <div className="ways" role="group" aria-label="Or work on files you have">
  <button type="button" onClick={() => void addProject().then((x) => x && set(x.id))}><Icon n="folder" z={16} /><b>Choose a folder</b><small>to work on files you have</small></button>
  <button type="button" onClick={openAdd}><Icon n="plus" z={16} /><b>Clone from GitHub or start from nothing</b></button>
</div>

const Asked = lazy(() => import('./folder').then((m) => ({ default: m.Asked })))
export function FolderHost() { useSignal(asked.s); return asked.it ? <Suspense fallback={null}><Asked key={JSON.stringify(asked.it)} /></Suspense> : null }

const DoneLater = part(() => import('./inplace').then((m) => m.DoneLine)), PlaceLater = part(() => import('./inplace').then((m) => m.Place)), BesideLater = part(() => import('./inplace').then((m) => m.Beside))
/// Read with the other screens, right after the start.
export const inPlace = [DoneLater, PlaceLater, BesideLater]
export const Beside = ({ task }: { task: Task }) => (task.beside?.length ? <Suspense fallback={null}><BesideLater task={task} /></Suspense> : null)
export const DoneLine = (p: { task: Task; commit: string | null; last: boolean }) => <Suspense fallback={null}><DoneLater {...p} /></Suspense>
export function Place({ task }: { task: Task }) {
  const p = world.projects.get(task.project)
  return direct(task) ? <Suspense fallback={null}><PlaceLater task={task} /></Suspense> : <small title={shownName(p?.folder ?? '')}>{shownName(p?.name ?? '')}</small>
}
