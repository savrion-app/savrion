/// Addresses at `http://pic.localhost` for pictures the window gives out: what was pasted (`<data>/files/<id>/<name>`) and
/// pictures in the copy of a task (`copies/<task>/<path>`). The window checks every address again. This only makes the
/// ones it would give, with the same rules, so a path that an agent wrote can never point anywhere else.

/// Keep the native root. A backslash can be a literal character in a Unix folder name.
let data: string | null = null
const windows = (p: string) => /^(?:[a-z]:[\\/]|\\\\)/i.test(p)
const slash = (p: string) => windows(p) ? p.replace(/\\/g, '/') : p
const root = (p: string) => slash(p).replace(/\/+$/, '')
export const home = (folder: string) => { data ??= folder }
export const dataFolder = () => data
/// Use the engine's original spelling, including the leading backslashes of network shares.
export const learn = (kept: string) => { const m = /^(.+)\/files\/[A-Za-z0-9]+\/[^/]+$/.exec(slash(kept)); if (m) data = kept.slice(0, m[1].length) }

/// And speech that Savrion had made. An SVG too: it's only ever drawn in an `<img>`, where nothing in it runs.
const PICTURE = /\.(png|jpe?g|gif|webp|bmp|ico|avif|svg|mp3)$/i
const isId = (s: string) => /^[A-Za-z0-9]+$/.test(s)
/// Only ordinary names: no way up, no drive, no stream, no Git.
const odd = (p: string) => p === '' || p === '.' || p === '..' || /[\\/:\0]/.test(p) || p.toLowerCase() === '.git'
const join = (parts: string[]) => parts.map(encodeURIComponent).join('/')

/// A Files row names a relative path in the current folder or a managed task copy.
export function inCopy(task: string, path: string, folder?: string | null): string | null {
  const top = folder || data
  if (!top || (!folder && !isId(task)) || path.split('/').some(odd)) return null
  const whole = root(top) + (folder ? '/' : '/copies/' + task + '/') + path
  return windows(top) ? whole.replace(/\//g, '\\') : whole
}

/// `task`: `file` is a step's file, from the top of that task's copy with `/`. A whole path is outside the copy and gets none.
/// Without `task`, `file` is a whole path that must be in the engine's folder of kept files.
export function address(file: string, task?: string, folder = data): string | null {
  if (!PICTURE.test(file)) return null
  if (task !== undefined) {
    const parts = file.split('/')
    return isId(task) && !parts.some(odd) ? `http://pic.localhost/copies/${task}/${join(parts)}` : null
  }
  if (!folder) return null
  const base = root(folder), win = windows(folder)
  const f = win ? slash(file) : file, top = base + '/files/', copies = base + '/copies/'
  const under = (prefix: string) => win ? f.slice(0, prefix.length).toLowerCase() === prefix.toLowerCase() : f.startsWith(prefix)
  if (under(copies)) { const [id, ...rest] = f.slice(copies.length).split('/'); return address(rest.join('/'), id, folder) }
  if (!under(top)) return null
  const parts = f.slice(top.length).split('/')
  return parts.length === 2 && isId(parts[0]) && !odd(parts[1]) ? `http://pic.localhost/files/${join(parts)}` : null
}
