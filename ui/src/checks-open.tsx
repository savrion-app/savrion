import { Suspense } from 'react'
import { later } from './part'
import { Signal, useSignal } from './store'
import type { Id } from './types'

/// The window with the list of the user's own checks, opened from Review or from the project's menu. Only one at a time.
/// Only this is in the first file: the window itself, and the rest of the checks, come when they are needed.
const setup = { project: null as Id | null }, sSetup = new Signal()
export const openChecks = (project: Id) => { setup.project = project; sSetup.fire() }
const Setup = later(() => import('./checks').then((m) => ({ default: m.ChecksSetup })))
export function ChecksHost() {
  useSignal(sSetup)
  return setup.project ? <Suspense fallback={null}><Setup key={setup.project} project={setup.project} close={() => { setup.project = null; sSetup.fire() }} /></Suspense> : null
}
