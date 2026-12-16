/// Which words are a file of the project. The terminal looks for them in a line, an answer only in what stands between code marks.

/// A file in the output, with its line: `src/a.ts:18:5`, `a.ts(18,5)` or only a path that has a folder.
export const FILE = /(?:[A-Za-z]:[\\/])?(?:[\w@.+-]+[\\/])*[\w@+-][\w@.+-]*\.[A-Za-z][A-Za-z0-9]{0,7}(?:(?::(\d+)(?::\d+)?)|(?:\((\d+)(?:,\d+)?\)))?/g
/// Where a task works. Without a folder that is a copy of its own.
export type Where = { id: string; folder?: string | null }

/// The path and the line apart, with `/` between the names. Null when the path is a whole one to somewhere else.
export function within(found: string, at: Where): { path: string; line?: number } | null {
  const m = /^(.*?)(?::(\d+)(?:(?::|-)\d+)?|#L(\d+)(?:-L?\d+)?|\((\d+)(?:,\s?\d+)?\))?$/.exec(found)!, line = m[2] ?? m[3] ?? m[4]; let p = m[1].replace(/\\/g, '/').replace(/^\.\//, '')
  if (/^[A-Za-z]:\//.test(p)) { const top = at.folder ? at.folder.replace(/\\/g, '/').replace(/\/*$/, '/') : `/copies/${at.id}/`, i = p.toLowerCase().indexOf(top.toLowerCase()); if (i < 0 || (at.folder && i)) return null; p = p.slice(i + top.length) }
  return p.split('/').includes('..') ? null : { path: p, line: line ? +line : undefined }
}
/// For the terminal, where a name without a folder or a line is too little to go by.
export function fileIn(found: string, task: string, folder?: string | null) { const f = within(found, { id: task, folder }); return f && (f.line || f.path.includes('/')) ? f : null }

// Names as Windows allows them, also with spaces and letters like é. `node src/a.js` is a command and no path, and neither is `build.sh src/a.ts`.
const NAMES = /^(?:[^\s\\/:*?"<>|`$%&;,={}!](?:[^\\/:*?"<>|`$&;={}]*[^\s\\/:*?"<>|`$&;={}])?\/)*[^\s\\/:*?"<>|`$%&;,={}!](?:[^\\/:*?"<>|`$&;={}]*[^\s\\/:*?"<>|`$&;={}])?\.[a-z]\w{0,7}$/i
const COMMAND = /^[a-z@][\w@.-]*\s|\.\w+\s+\S|\s-/
/// The whole text is a file: `src/a.ts:12`, `C:\work\app\src\a.ts`, `src\My page.tsx` or `b.cs(12,5)`. With `/` and `:line`, as the rest reads it.
export function named(text: string, at: Where | null): string | null {
  const whole = /^[A-Za-z]:[\\/]/.test(text)
  if (text.length > 1000 || /^[\\/]|\s$/.test(text) || (whole && !at)) return null
  const f = within(text, at ?? { id: '' })
  return f && NAMES.test(f.path) && !(/\s/.test(f.path) && COMMAND.test(f.path)) ? f.path + (f.line ? `:${f.line}` : '') : null
}
