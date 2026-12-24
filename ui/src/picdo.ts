import { pasted } from './files-show'
import { draw, readable } from './ink'
import { shownName } from './shown'
import { shell } from './store'
import type { Problem } from './types'
import { say } from './ui'

/// What you can do with a picture that is on the screen: copy it and save it.
/// Only read when there is a picture.

async function png(src: string): Promise<Blob> {
  const i = await readable(src), w = i.naturalWidth || 1024, h = i.naturalHeight || 1024
  // A drawing has no size of its own, so it's copied large enough to use.
  const k = /\.svg(?:[?#]|$)/i.test(src) ? Math.max(1, 1024 / Math.max(w, h)) : 1
  const { c } = draw(i, Math.round(w * k), Math.round(h * k))
  return new Promise((yes, no) => c.toBlob((b) => (b ? yes(b) : no(new Error('empty'))), 'image/png'))
}
/// As a picture, for a mail, a chat or a drawing program. True: it's on the clipboard.
export async function copyPicture(src: string): Promise<boolean> {
  try { await navigator.clipboard.write([new ClipboardItem({ 'image/png': png(src) })]); return true } catch { say('Couldn’t copy this picture'); return false }
}
/// The file itself, as it is. The window asks where to. True: it was saved.
export async function savePicture(src: string): Promise<boolean> {
  // What was pasted shows from memory. Its file has an address too.
  const kept = src.startsWith('blob:') ? [...pasted].find(([, at]) => at === src)?.[0] : undefined, from = kept ? shell()?.picture(kept) : src
  try {
    const name = from ? await shell()?.savePicture?.(from) : undefined
    if (name === undefined) say('Couldn’t save this picture')
    if (!name) return false
    say(`Saved as ${shownName(name)}`); return true
  } catch (e) { say((e as Problem)?.text ?? 'Couldn’t save this picture'); return false }
}
