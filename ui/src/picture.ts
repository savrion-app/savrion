import { keep } from './store'

/// Your own pictures: the background and the logo. They are read once, made small, and kept in Savrion's own data on this
/// computer. The file itself is never needed again, and nothing is sent anywhere.

export type Own = { data: string; name: string }
export const picture = { get: () => keep.get<Own | null>('picture', null), set: (p: Own | null) => keep.set('picture', p) }

/// Bigger than this and only looking at it takes more memory than a laptop has to spare.
const MOST = 80 * 1024 * 1024
async function open(file: File): Promise<HTMLImageElement> {
  if (file.size > MOST) throw new Error('This file is over 80 MB. Choose a smaller picture.')
  const at = URL.createObjectURL(file), img = new Image()
  try { img.src = at; await img.decode(); if (!img.naturalWidth) throw 0; return img } catch { throw new Error('This file can’t be read as a picture.') } finally { setTimeout(() => URL.revokeObjectURL(at), 1000) }
}
function drawn(w: number, h: number, draw: (c: CanvasRenderingContext2D) => void, quality: number): string {
  const c = document.createElement('canvas'), x = c.getContext('2d')!
  c.width = w; c.height = h; x.imageSmoothingQuality = 'high'; draw(x)
  try { return c.toDataURL('image/webp', quality) } catch { throw new Error('This picture can’t be copied. Save it as PNG or JPG first.') } finally { c.width = 0 }
}
/// The background: at most 1280 px, which is more than the glass shows. About 100 to 300 KB.
export async function background(file: File): Promise<Own> {
  const i = await open(file), k = Math.min(1, 1280 / Math.max(i.naturalWidth, i.naturalHeight)), w = Math.max(1, Math.round(i.naturalWidth * k)), h = Math.max(1, Math.round(i.naturalHeight * k))
  return { data: drawn(w, h, (x) => x.drawImage(i, 0, 0, w, h), 0.82), name: file.name }
}
/// The logo: a square of 160 px with the whole picture in it.
export async function logo(file: File): Promise<Own> {
  const i = await open(file), k = 160 / Math.max(i.naturalWidth, i.naturalHeight), w = i.naturalWidth * k, h = i.naturalHeight * k
  return { data: drawn(160, 160, (x) => x.drawImage(i, (160 - w) / 2, (160 - h) / 2, w, h), 0.92), name: file.name }
}
