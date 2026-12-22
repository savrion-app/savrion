/// Which blocks of an answer are drawn instead of shown as code, and how high they will be. Small, because md.tsx has it at once:
/// what draws them (drawn.tsx) comes with the first one.
///
/// ```chart       a chart from data (the form is in chartdata.ts)
/// ```visual      HTML or SVG of its own, without scripts. ```visual 420 says how high it is, in pixels.
/// ```svg         a whole drawing. With a file name behind it, it's code of a project and stays code.
export type Kind = 'chart' | 'visual'
export function kindOf(info: string): Kind | null {
  const s = info.trim().toLowerCase()
  return s === 'chart' ? 'chart' : s === 'svg' || /^visual( \d{1,4})?$/.test(s) ? 'visual' : null
}
/// While its first line is still being written, a block can turn out to be a drawing: "cha" isn't a language, and "chart" can become chart.js.
export const unsure = (raw: string, info: string) => !raw.includes('\n') && (kindOf(info) !== null || ['chart', 'visual', 'svg'].some((k) => k.startsWith(info.trim().toLowerCase())))
/// What stands above it. The only words of a drawing that can be found with Ctrl F: the rest is a picture.
export function titleOf(kind: Kind, text: string): string {
  try { return (kind === 'chart' ? JSON.parse(/"title"\s*:\s*("(?:[^"\\]|\\.)*")/.exec(text)?.[1] ?? '""') : /<title[^>]*>([^<]*)</i.exec(text)?.[1] ?? '').replace(/\s+/g, ' ').trim() || (kind === 'chart' ? 'Chart' : isSvg(text) ? 'Drawing' : 'Visual') } catch { return '' }
}
/// Whether the block has its last line. Until then an answer is still writing it.
export function closed(raw: string) {
  const open = /^[ \t]*(`{3,}|~{3,})/.exec(raw)?.[1], last = raw.trimEnd().split('\n')
  return !open || (last.length > 1 && new RegExp(`^[ \\t]*\\${open[0]}{${open.length},}[ \\t]*$`).test(last.at(-1)!))
}

/// The height as CSS, from the first words of the block: so its place is right while the rest is still being written.
export const HEAD = 32, CHART = 300, SHARE = 96
const LOW = 80, HIGH = 800, USUAL = 320
export type Size = { w: number; h: number }
/// How large a drawing wants to be. One that only has a viewBox can be in any unit: a small one is an icon, the rest gets a fair width.
export function sizeOf(svg: string): Size | null {
  const tag = /<svg\b[^>]*>/i.exec(svg)?.[0]
  if (!tag) return null
  const n = (k: string) => { const m = new RegExp(`\\s${k}\\s*=\\s*["']?\\s*([\\d.]+)(?:px)?\\s*(?=["'\\s>/])`, 'i').exec(tag); return m ? +m[1] : 0 }
  const box = /\sviewBox\s*=\s*["']\s*[-\d.e]+[\s,]+[-\d.e]+[\s,]+([\d.e]+)[\s,]+([\d.e]+)/i.exec(tag)
  let w = n('width'), h = n('height')
  const vw = box ? +box[1] : 0, vh = box ? +box[2] : 0
  if (!(w > 0 && h > 0)) {
    if (!(vw > 0 && vh > 0)) return w > 0 || h > 0 ? { w: w || 300, h: h || 150 } : { w: 300, h: 150 }
    if (w > 0) h = (w * vh) / vw
    else if (h > 0) w = (h * vw) / vh
    else { const by = vw <= 64 ? 1 : Math.max(1, 480 / vw); w = vw * by; h = vh * by }
  }
  const by = h < 96 ? 96 / h : h > 480 ? 480 / h : 1
  return Number.isFinite(w * by) && w * by > 0 ? { w: Math.round(w * by), h: Math.round(h * by) } : null
}
export const isSvg = (text: string) => /^\s*(?:<\?xml[^>]*>\s*)?(?:<!doctype svg[^>]*>\s*)?(?:<!--[\s\S]*?-->\s*)*<svg\b/i.test(text)
/// A drawing isn't wider than it is, so that what lies behind it isn't either.
export const widthOf = (text: string) => { const s = isSvg(text) ? sizeOf(text) : null; return s ? `min(100%, ${s.w}px)` : '100%' }
/// The height of a visual itself, without the line above it. `cqw`: a drawing gets lower with a narrow window.
export function tall(text: string, info: string): string {
  if (isSvg(text)) { const s = sizeOf(text); return s ? `min(${s.h}px, ${((100 * s.h) / s.w).toFixed(2)}cqw)` : '96px' }
  const said = +(/\d+/.exec(info)?.[0] ?? USUAL)
  // Until it's clear which of the two it is, its place is low: one that grows is calm, one that shrinks isn't.
  return /^\s*(<(s|sv|[?!][\s\S]*)?)?$/i.test(text) || info.trim().toLowerCase() === 'svg' ? '96px' : `${Math.min(HIGH, Math.max(LOW, said))}px`
}
export function room(kind: Kind, text: string, info: string): string {
  if (kind === 'visual') return `calc(${HEAD}rem + ${tall(text, info)})`
  const type = /"type"\s*:\s*"(\w*)"/.exec(text)?.[1]?.toLowerCase()
  return `${type && type !== 'share' ? CHART : SHARE}rem`
}
