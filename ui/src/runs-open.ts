import { part } from './part'

/// Read only when a task has a program that goes on.
export const Runs = part(() => import('./runs').then((m) => m.Runs))
