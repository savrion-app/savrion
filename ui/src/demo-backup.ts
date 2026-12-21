import type { BackingUp } from './backing-up'
import type { Link } from './link'

/// ?backup: the start of an upgrade that first copies the chats. The engine doesn't answer until the copy is done, and
/// `fromBackup` says what the window would. Like all of the recording it isn't in the real app (`connect` in link.ts).
export function backupOf(on: boolean): { ready: Promise<void> } & Pick<Link, 'onBackup'> {
  if (!on) return { ready: Promise.resolve() }
  let hear: (b: BackingUp) => void = () => {}, end = () => {}
  const ready = new Promise<void>((r) => { end = r })
  Object.assign(window, { fromBackup: (b: BackingUp) => { hear(b); if (!b.on) end() } })
  return { ready, onBackup: (f) => { hear = f } }
}
