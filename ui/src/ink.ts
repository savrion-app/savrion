import { useEffect, useState } from 'react'

/// Pictures without a ground of their own. Only read when there is a picture.

/// The picture once more, in a way that lets the page read what is in it. Another address, so that the browser doesn't give the
/// one it has, which it got without asking for that.
export function readable(src: string): Promise<HTMLImageElement> {
  return new Promise((yes, no) => {
    const i = new Image()
    if (!/^(data|blob):/.test(src)) { i.crossOrigin = 'anonymous'; src += (src.includes('?') ? '&' : '?') + 'read' }
    i.onload = () => yes(i); i.onerror = () => no(new Error('gone')); i.src = src
  })
}
export function draw(i: HTMLImageElement, w: number, h: number) {
  const c = document.createElement('canvas'), x = c.getContext('2d')!
  c.width = w; c.height = h; x.imageSmoothingQuality = 'high'; x.drawImage(i, 0, 0, w, h)
  return { c, x }
}

/// Black lines on nothing can't be seen in the dark, and white ones not in the light. Such a picture gets a ground that shows it.
const inks = new Map<string, string>()
export function useInk(src: string | null, name: string): string | undefined {
  const [ink, set] = useState(() => (src ? inks.get(src) : undefined))
  useEffect(() => {
    set(src ? inks.get(src) : undefined)
    if (!src || inks.has(src) || !/\.(svg|png|webp|gif)$/i.test(name)) return
    let here = true
    void readable(src).then((i) => {
      const { data } = draw(i, 32, 32).x.getImageData(0, 0, 32, 32)
      let some = 0, light = 0
      for (let n = 0; n < data.length; n += 4) { const a = data[n + 3] / 255; some += a; light += (a * (data[n] * 0.21 + data[n + 1] * 0.72 + data[n + 2] * 0.07)) / 255 }
      // Mostly covered: then it brings its own ground.
      const l = light / some, is = !some || some > 32 * 32 * 0.75 ? '' : l < 0.3 ? 'ink-dark' : l > 0.8 ? 'ink-light' : ''
      inks.set(src, is); if (here) set(is)
    }, () => {})
    return () => { here = false }
  }, [src, name])
  return ink || undefined
}
