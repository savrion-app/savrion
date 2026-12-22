import { ask, keep, Signal, world } from './store'
import type { AgentKind, Call, Computers, Id, Reply, SpotKind, Task } from './types'

/// Where a new task runs when that isn't this computer: another computer of yours, a Linux in WSL, or the cloud of the agent.
/// Small, because New task reads it at the start. The menus, the folders there and the page in Settings come later.

export type To = { on: Id; kind: SpotKind; /** On that computer. For the cloud it's the folder you chose here. */ folder: string }
export const spots = {
  /// None: not asked yet, or this engine doesn't know it.
  list: null as Computers | null,
  /// None: this computer. Until Savrion closes, so that a new day starts here again.
  to: null as To | null,
  s: new Signal(),
  go(to: To | null) { this.to = to; this.s.fire() },
  got(r: Reply | null) {
    if (r?.is !== 'computers') return
    this.list = r.computers
    if (this.to && this.to.kind !== 'cloud' && !this.of(this.to.on)) this.to = null
    this.s.fire()
  },
  of(id: Id) { return this.list?.all.find((c) => c.id === id) },
}
let asked = false
/// Once. It connects to nothing.
export function readSpots() {
  if (asked) return
  asked = true
  void ask({ cmd: 'computers.read', args: { look: false } }).then((r) => spots.got(r), () => { asked = false })
}
export const inCloud = (a?: AgentKind) => !!a && !!spots.list?.cloud.includes(a)
/// Something else than this computer can be chosen.
export const canGo = (a?: AgentKind) => !!spots.to || !!spots.list?.all.length || inCloud(a)
/// What it's called on screen now. The name can have changed since the task began.
export const spotName = (t: { on: Id; kind: SpotKind; name?: string }) => (t.kind === 'cloud' ? 'Cloud' : spots.of(t.on)?.name ?? t.name ?? 'A computer that is gone')
export const lastPart = (folder: string) => folder.split('/').filter(Boolean).at(-1) ?? folder

type First = Extract<Call, { cmd: 'task.start' }>['args']
/// The same task, but there. None: it's for this computer.
export function spotCall(a: First): Extract<Call, { cmd: 'task.start_at' }> | null {
  const { to } = spots
  if (!to) return null
  const { text, files, agent, model, effort, setting, send } = a, cloud = to.kind === 'cloud'
  return { cmd: 'task.start_at', args: { on: to.on, folder: cloud ? world.projects.get(a.project)?.folder ?? '' : to.folder, text, files, agent, model, effort, setting, ...(send && { send }), account: cloud ? a.account ?? null : null } }
}
/// A folder that was chosen there comes first the next time, also before the engine tells it.
export const remember = (on: Id, folder: string) => keep.set('spotFolder', { ...keep.get('spotFolder', {}), [on]: folder })
export const remembered = (on: Id) => spots.of(on)?.folders[0] ?? (keep.get('spotFolder', {}) as Record<Id, string>)[on] ?? ''
/// "Connecting to Studio" says more than "Starting Claude" while ssh is still on its way.
export const startsAt = (t: Task) => (!t.spot ? null : t.spot.kind === 'cloud' ? 'Starting in the cloud' : `Connecting to ${spotName(t.spot)}`)
