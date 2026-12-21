/// The one long wait of an upgrade: before a new version changes how the chats are saved, the engine copies them all
/// (crates/engine/src/backup.rs). With thousands of chats that takes minutes. The window says so (link.rs `Backup`),
/// and the start screen shows it, so that it can't be taken for a window that hangs.

/// What the window says: `on` while the backup runs, `done` how far it is as [done, of], null while it counts files.
export type BackingUp = { on: boolean; done: [number, number] | null }

/// What the start screen says. Null: nothing to say, the backup isn't running.
export function backupNote(b: BackingUp | null): { title: string; text: string; percent: number | null; detail: string } | null {
  if (!b?.on) return null
  const [done, of] = b.done ?? [0, 0]
  const percent = of > 0 ? Math.min(100, Math.floor((done / of) * 100)) : null
  return {
    title: 'Making a backup of your chats',
    text: 'This version saves chats in a new way. First it copies them, once, so that nothing can get lost. With many chats that takes a few minutes. You can leave this window open.',
    percent,
    detail: percent === null ? 'Counting your files' : `${percent}%`,
  }
}
