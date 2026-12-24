import { useEffect, useState } from 'react'
import { cx, Icon } from './kit/kit'
import { piece } from './part'
import { shownName } from './shown'
import { lastPart, readSpots, spotName, spots } from './spots'
import { useSignal, world } from './store'
import type { Task } from './types'
import { BesideLater, PlaceLater } from './where'
import { direct } from './works'

const SpotAbout = piece(() => import('./spot-menu').then(m => m.SpotAbout))
/// Above a chat that runs somewhere else.
function SpotPlace({ task }: { task: Task }) {
  const [on, setOn] = useState(false), x = task.spot!, cloud = x.kind === 'cloud', name = spotName(x), folder = x.folder && shownName(cloud ? x.folder.split(/[\\/]/).filter(Boolean).at(-1) ?? '' : lastPart(x.folder))
  useSignal(spots.s); useEffect(readSpots, [])
  return <span className="drop down place"><button type="button" className={cx('place-b', on && 'on')} title={x.folder ? shownName(x.folder) : undefined} aria-label={`Runs ${cloud ? 'in the cloud' : `on ${name}`}${folder ? `, folder ${folder}` : ''}`} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}><Icon n={cloud ? 'globe' : 'monitor'} z={13} /><span className="place-n">{name}{folder && ` · ${folder}`}</span><Icon n="chevron-down" z={11} /></button>
    {on && <SpotAbout task={task} shut={() => setOn(false)} />}</span>
}
export const Beside = ({ task }: { task: Task }) => (task.beside?.length ? <BesideLater task={task} /> : null)
export function Place({ task }: { task: Task }) {
  const p = world.projects.get(task.project)
  if (task.spot) return <SpotPlace task={task} />
  return direct(task) ? <PlaceLater task={task} /> : <small title={shownName(p?.folder ?? '')}>{shownName(p?.name ?? '')}</small>
}
