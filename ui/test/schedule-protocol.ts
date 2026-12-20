import type { Call, Request, Queued, Setting } from '../src/protocol'

// Both the front-end command and the flattened request are emitted by ts-rs.
// A deadline on task.start would allow an older engine to send it immediately.
type Start = Extract<Call, { cmd: 'task.start' }>['args']
type Scheduled = Extract<Call, { cmd: 'task.schedule' }>
type Wire = Extract<Request, { cmd: 'task.schedule' }>
type Same<A, B> = [A] extends [B] ? [B] extends [A] ? true : false : false
type Assert<T extends true> = T

export type ScheduledMessageChecks = [
  Assert<Same<Scheduled['args'], Start & { at: number }>>,
  Assert<Same<keyof Scheduled['args'], keyof Start | 'at'>>,
  Assert<Same<Wire, Scheduled & { id: number }>>,
  Assert<Same<Wire['args'], Scheduled['args']>>,
  Assert<'at' extends keyof Start ? false : true>,
  Assert<Start extends Scheduled['args'] ? false : true>,
  Assert<(Start & { at: string }) extends Scheduled['args'] ? false : true>,
]

type Approve = Extract<Call, { cmd: 'queue.approve' }>['args']
export type ScheduledReleaseChecks = [
  Assert<Same<Approve, { task: string; queued: string; revision: string }>>,
  Assert<Same<NonNullable<Queued['schedule']>['after_plan'], Setting | null | undefined>>,
  Assert<Same<NonNullable<Queued['schedule']>, { at: number; review: boolean; revision: string; after_plan?: Setting | null }>>,
]
