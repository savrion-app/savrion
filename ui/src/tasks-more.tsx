import { lazy, Suspense } from 'react'
import { shownText } from './shown'
import { stoppable, useSignal, world } from './store'
import { asking } from './tasks'
import { longDay } from './times-read'
import type { Task } from './types'
import { baseOf } from './works-more'

/// What only the screens after the first one say about a task.

/// Where a merge goes: the branch, or in a folder without Git the folder itself, by its name.
export const intoOf = (t: Task) => { const p = world.projects.get(t.project); return t.merge?.into ?? baseOf(t) ?? shownText(p?.name ?? 'your folder') }
export const mergeNow = (t: Task, into = intoOf(t)) => (t.merge && !t.merge.started ? 'Checking…' : `Merging into ${into}…`)
/// Deleted tasks stay for 30 days.
export const day = (from: number) => longDay(from + 30 * 864e5)
export const goneOn = (t: Task) => day(Date.parse(t.deleted!))
export const deleteWord = (ts: Task[]) => (ts.some(stoppable) ? 'Stop and delete' : 'Delete')
/// Says what goes and what stays, before work goes that isn't merged.
const DeletingLater = lazy(() => import('./deleting').then((m) => ({ default: m.DeletingDialog })))
export function Deleting() { useSignal(asking.s); return asking.ts.length ? <Suspense fallback={null}><DeletingLater asking={asking.ts} /></Suspense> : null }
