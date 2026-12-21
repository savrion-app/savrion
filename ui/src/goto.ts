import { ask, shell } from './store'
import { say } from './ui'

/// The first line a change touches, as the file is now: where an editor opens a changed file. Lines that were taken out
/// count as the line that now stands where they were. None: no change in it, or no text that can be read as one.
export function firstChanged(raw: string): number | null {
  let now = 0, on = false
  for (const s of raw.split('\n')) {
    const h = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(s)
    if (h) { now = +h[1]; on = true; continue }
    if (!on) continue
    if (s[0] === '+' || s[0] === '-') return Math.max(1, now)
    if (s[0] === ' ') now++
  }
  return null
}

/// A file of a task in the user's own editor, at a line when it is known. A changed file without a line opens at its first
/// change, when the change can be read; otherwise at the top. Older windows ignore the line.
export async function editAt(task: string, path: string, at: { line?: number | null; changed?: boolean } = {}) {
  const s = shell()
  if (!s?.openEditor) return
  let line = at.line ?? null
  if (!line && at.changed) line = await ask({ cmd: 'task.diff', args: { task, file: path, from: null } }).then((a) => (a.is === 'text' ? firstChanged(a.text) : null), () => null)
  await s.openEditor({ task, path, ...(line ? { line } : {}) }).catch((e: { text?: string }) => say(e?.text ?? 'Couldn’t open the file', { bad: true }))
}
