import { use } from 'react'

type Module = typeof import('./schedule')
let api: Module | undefined, waiting: Promise<Module> | undefined
const load = () => waiting ??= import('./schedule').then(m => (api = m))
export const destinationKey = 'draft:new:destination'
export function scheduledVersion() {
  try {
    const draft = localStorage.getItem('draft:scheduled-new')
    // A second window can switch accounts without changing a single word.
    return draft === null ? null : JSON.stringify([draft, localStorage.getItem(destinationKey)])
  } catch { return undefined }
}
// Wait before mounting either new-task box when a scheduled draft already exists.
// A regular first task needs neither the review dialog nor the migration code.
export function useSchedule() {
  if (!api && scheduledVersion() !== null) use(load())
}
export const readSchedule = () => api?.scheduledDraft(api.scheduledStorage)
export const writeSchedule = (d: import('./schedule').Draft, h: import('./prompt').Hold | null) =>
  api?.saveScheduled(api.scheduledStorage, d, h) ?? false
export const setAsideSchedule = (rescue: Parameters<Module['setAsideDamaged']>[0]) => api?.setAsideDamaged(rescue) ?? false
export const loadSchedule = load
