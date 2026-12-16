/// Addresses at `http://pic.localhost` for pictures the window gives out: what was pasted (`<data>/files/<id>/<name>`) and
/// pictures in the copy of a task (`copies/<task>/<path>`). The window checks every address again. This only makes the
/// ones it would give, with the same rules, so a path that an agent wrote can never point anywhere else.

/// The engine's own folder, as `/` path. Learned from what the engine says it kept, otherwise the usual place.
let data: string | null = null
const slash = (p: string) => p.replace(/\\/g, '/').replace(/\/+$/, '')
export const home = (folder: string) => { data ??= slash(folder) }
/// A path that the engine gave back for something it kept. That's exactly where its folder is.
export const learn = (kept: string) => { const m = /^(.+)\/files\/[A-Za-z0-9]+\/[^/]+$/.exec(slash(kept)); if (m) data = m[1] }

/// Not SVG: the window refuses it, because it can hold a program.
const PICTURE = /\.(png|jpe?g|gif|webp|bmp|ico|avif)$/i
const isId = (s: string) => /^[A-Za-z0-9]+$/.test(s)
/// Only ordinary names: no way up, no drive, no stream, no Git.
const odd = (p: string) => p === '' || p === '.' || p === '..' || /[\\/:\0]/.test(p) || p.toLowerCase() === '.git'
const join = (parts: string[]) => parts.map(encodeURIComponent).join('/')

/// A file of the copy of a task as a whole path, the way an agent and a message name it. Null: we don't know the folder yet.
export const inCopy = (task: string, path: string) => (data ? `${data}/copies/${task}/${path}`.replace(/\//g, '\\') : null)

/// `task`: `file` is a step's file, from the top of that task's copy with `/`. A whole path is outside the copy and gets none.
/// Without `task`, `file` is a whole path that must be in the engine's folder of kept files.
export function address(file: string, task?: string, folder = data): string | null {
  if (!PICTURE.test(file)) return null
  if (task !== undefined) {
    const parts = file.split('/')
    return isId(task) && !parts.some(odd) ? `http://pic.localhost/copies/${task}/${join(parts)}` : null
  }
  if (!folder) return null
  const f = slash(file), top = folder + '/files/', copies = folder + '/copies/'
  if (f.slice(0, copies.length).toLowerCase() === copies.toLowerCase()) { const [id, ...rest] = f.slice(copies.length).split('/'); return address(rest.join('/'), id, folder) }
  // Windows doesn't care about case in a folder name.
  if (f.length <= top.length || f.slice(0, top.length).toLowerCase() !== top.toLowerCase()) return null
  const parts = f.slice(top.length).split('/')
  return parts.length === 2 && isId(parts[0]) && !odd(parts[1]) ? `http://pic.localhost/files/${join(parts)}` : null
}
