import type { Where } from './path'

/// Which file of the task a picture in an answer is. An agent wrote the address, so it's only ever a name below the folder of
/// the task. The window judges it again before it reads anything (apps/desktop/src/files.rs).

const decoded = (s: string) => { try { return decodeURIComponent(s) } catch { return s } }
/// The path from the top of the task's folder, with `/`. Null: it's on the internet, or somewhere else on this computer.
export function pictureAt(href: string, at: Where): string | null {
  const top = (at.folder ?? '').replace(/\\/g, '/').replace(/\/+$/, ''), drive = /^[a-z]:/i.test(top) || !top
  let p = decoded(href.trim().replace(/(\.(?:png|jpe?g|gif|webp|bmp|ico|avif|svg))[?#].*$/i, '$1')).replace(/\\/g, '/')
  // `file:///C:/x` and `file:///home/x`. With a name of a computer after the `//` it stays an address, and gives nothing.
  p = p.replace(/^file:\/\/(?:localhost)?(?=\/)/i, '')
  // `/C:/x`, and `/c/x` as a shell on Windows writes it.
  if (drive) p = p.replace(/^\/([a-z]:\/)/i, '$1').replace(/^\/([a-z])\//i, '$1:/')
  if (/^(?:[a-z]:)?\//i.test(p)) {
    const same = (s: string) => (drive || top.startsWith('//') ? s.toLowerCase() : s)
    if (top) { if (!same(p).startsWith(same(top) + '/')) return null; p = p.slice(top.length + 1) }
    else { const copy = `/copies/${at.id}/`, i = /^[a-z]:/i.test(p) ? p.indexOf(copy) : -1; if (i < 0) return null; p = p.slice(i + copy.length) }
  }
  const out: string[] = []
  for (const x of p.split('/')) {
    // One step too far up is another folder, not the top of this one.
    if (x === '..') { if (!out.length) return null; out.pop() } else if (x && x !== '.') out.push(x)
  }
  return out.length && !/[:\0]/.test(p) ? out.join('/') : null
}
