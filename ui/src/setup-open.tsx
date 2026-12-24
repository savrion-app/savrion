import { Suspense } from 'react'
import { later } from './part'
import { Signal, useSignal } from './store'
import type { Id } from './types'

/// The window with what gets new tasks of a project ready: from the project's menu, from a chat and from Settings. Only
/// this is in the first file, the window itself comes when it's needed.
const on = { project: null as Id | null }, sOn = new Signal()
export const openSetup = (project: Id) => { on.project = project; sOn.fire() }
const Window = later(() => import('./setup').then((m) => ({ default: m.SetupDialog })))
/// The question of a new task, in its chat.
export const SetupCard = later(() => import('./setup').then((m) => ({ default: m.SetupCard })))
export function SetupHost() {
  useSignal(sOn)
  return on.project ? <Suspense fallback={null}><Window key={on.project} project={on.project} close={() => { on.project = null; sOn.fire() }} /></Suspense> : null
}
