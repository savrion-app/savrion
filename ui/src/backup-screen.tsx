import { type BackingUp, backupNote } from './backing-up'

/// The start screen while the engine backs up the chats (main.tsx): what happens, why, and how far it is.
export function Backup({ b }: { b: BackingUp }) {
  const n = backupNote(b)
  if (!n) return null
  return <div className="first"><div className="first-in" role="status" aria-live="polite" data-backup>
    <h1>{n.title}</h1><p>{n.text}</p>
    <div className="first-r first-c"><span><small>{n.detail}</small></span>
      <i className="first-bar" role="progressbar" aria-label="How far the backup is" aria-valuemin={0} aria-valuemax={100} aria-valuenow={n.percent ?? undefined}><i style={{ width: `${n.percent ?? 4}%` }} /></i></div>
  </div></div>
}
