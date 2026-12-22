/// Which blocks of an answer are drawn instead of shown as code, and how high they will be. Small, because md.tsx has it at once:
/// what draws them (drawn.tsx) comes with the first one.
///
/// ```chart       a chart from data (the form is in chartdata.ts)
/// ```visual      HTML or SVG of its own, without scripts. ```visual 420 says how high it is, in pixels.
/// ```svg         a whole drawing. With a file name behind it, it's code of a project and stays code.
///
/// A stranger can have written it, and it's read each time its chat is drawn. So nothing here may take longer than its text is long:
/// loops from left to right instead of patterns that try again, and only the first LOOK letters where that is enough
/// (test/visual-hostile.mjs).
export type Kind = 'chart' | 'visual'
const LOOK = 8000
export function kindOf(info: string): Kind | null {
  const s = info.trim().toLowerCase()
  return s === 'chart' ? 'chart' : s === 'svg' || /^visual( \d{1,4})?$/.test(s) ? 'visual' : null
}
/// While its first line is still being written, a block can turn out to be a drawing: "cha" isn't a language, and "chart" can become chart.js.
export const unsure = (raw: string, info: string) => !raw.includes('\n') && (kindOf(info) !== null || ['chart', 'visual', 'svg'].some((k) => k.startsWith(info.trim().toLowerCase())))
/// What stands above it. The only words of a drawing that can be found with Ctrl F: the rest is a picture.
export function titleOf(kind: Kind, text: string): string {
  const t = text.slice(0, 300_000)
  try { return (kind === 'chart' ? JSON.parse(/"title"\s*:\s*("(?:[^"\\]|\\.)*")/.exec(t)?.[1] ?? '""') : inTitle(t)).replace(/\s+/g, ' ').trim() || (kind === 'chart' ? 'Chart' : isSvg(text) ? 'Drawing' : 'Visual') } catch { return '' }
}
/// When the first one never ends, no later one does.
function inTitle(t: string): string {
  const at = t.search(/<title/i), from = at < 0 ? -1 : t.indexOf('>', at), to = from < 0 ? -1 : t.indexOf('<', from)
  return to < 0 ? '' : t.slice(from + 1, to)
}
/// Whether the block has its last line. Until then an answer is still writing it.
export function closed(raw: string) {
  const blank = (c: string) => c === ' ' || c === '\t', ticks = (s: string) => { let a = 0; while (blank(s[a])) a++; let b = a; while (b < s.length && s[b] === s[a]) b++; return (s[a] === '`' || s[a] === '~') && b - a > 2 ? { c: s[a], n: b - a, end: b } : null }
  const open = ticks(raw)
  if (!open) return true
  const all = raw.trimEnd(), at = all.lastIndexOf('\n'), last = at < 0 ? null : ticks(all.slice(at + 1))
  return !!last && last.c === open.c && last.n >= open.n && at + 1 + last.end === all.length
}

/// The height as CSS, from the first words of the block: so its place is right while the rest is still being written.
export const HEAD = 32, CHART = 300, SHARE = 96
const LOW = 80, HIGH = 800, USUAL = 320
export type Size = { w: number; h: number }
/// What a block begins with, behind the first line of XML, a doctype and comments: a drawing (`at`: where), a page, or still nothing.
function begin(text: string): { is: 'svg' | 'page' | null; at: number } {
  const t = text.slice(0, LOOK), end = t.length < text.length ? 'page' : null
  let at = 0
  const skip = () => { at += t.length - at - t.slice(at).trimStart().length }, says = (w: string) => t.slice(at, at + w.length).toLowerCase() === w
  const past = (w: string) => { const i = t.indexOf(w, at); if (i < 0) return false; at = i + w.length; skip(); return true }
  skip()
  for (const w of ['<?xml', '<!doctype svg']) if (says(w) && !past('>')) return { is: end, at }
  while (says('<!--')) if (!past('-->')) return { is: end, at }
  if (says('<svg')) return { is: /\w/.test(t[at + 4] ?? '') ? 'page' : 'svg', at }
  const rest = t.slice(at).toLowerCase()
  return { is: ['<svg', '<!--', '<?xml', '<!doctype svg'].some((w) => w.startsWith(rest)) ? end : 'page', at }
}
export const isSvg = (text: string) => begin(text).is === 'svg'
/// The attributes of an element whose name ends at `i`. The first of two with the same name counts, as in a browser.
function attributes(tag: string, i: number): Map<string, string> {
  const all = new Map<string, string>(), space = (c: string) => c <= ' ' || c === '/'
  while (i < tag.length) {
    while (i < tag.length && space(tag[i])) i++
    let from = i; while (i < tag.length && !space(tag[i]) && (tag[i] !== '=' || i === from)) i++
    const name = tag.slice(from, i).toLowerCase()
    let v = i; while (tag[v] <= ' ') v++
    if (tag[v] === '=') {
      v++; while (tag[v] <= ' ') v++
      const q = tag[v]
      if (q === '"' || q === "'") { from = v + 1; i = tag.indexOf(q, from); if (i < 0) i = tag.length } else { from = i = v; while (i < tag.length && tag[i] > ' ') i++ }
      if (name && !all.has(name)) all.set(name, tag.slice(from, i).trim())
      if (q === '"' || q === "'") i++
    } else if (name && !all.has(name)) all.set(name, '')
  }
  return all
}
/// How large a drawing wants to be. One that only has a viewBox can be in any unit: a small one is an icon, the rest gets a fair width.
export function sizeOf(svg: string): Size | null {
  const { is, at } = begin(svg), end = is === 'svg' ? svg.slice(0, LOOK).indexOf('>', at) : -1
  if (end < 0) return null
  const all = attributes(svg.slice(at, end), 4), n = (k: string) => +(/^([\d.]+)(px)?$/i.exec(all.get(k) ?? '')?.[1] ?? 0)
  const box = (all.get('viewbox') ?? '').split(/[\s,]+/).map(Number)
  let w = n('width'), h = n('height')
  const [vw, vh] = box.length === 4 ? box.slice(2) : [0, 0]
  if (!(w > 0 && h > 0)) {
    if (!(vw > 0 && vh > 0)) return w > 0 || h > 0 ? { w: w || 300, h: h || 150 } : { w: 300, h: 150 }
    if (w > 0) h = (w * vh) / vw
    else if (h > 0) w = (h * vw) / vh
    else { const by = vw <= 64 ? 1 : Math.max(1, 480 / vw); w = vw * by; h = vh * by }
  }
  const by = h < 96 ? 96 / h : h > 480 ? 480 / h : 1
  return Number.isFinite(w * by) && w * by > 0 ? { w: Math.round(w * by), h: Math.round(h * by) } : null
}
/// A drawing isn't wider than it is, so that what lies behind it isn't either.
export const widthOf = (text: string) => { const s = isSvg(text) ? sizeOf(text) : null; return s ? `min(100%, ${s.w}px)` : '100%' }
/// The height of a visual itself, without the line above it. `cqw`: a drawing gets lower with a narrow window.
export function tall(text: string, info: string): string {
  const { is } = begin(text)
  if (is === 'svg') { const s = sizeOf(text); return s ? `min(${s.h}px, ${((100 * s.h) / s.w).toFixed(2)}cqw)` : '96px' }
  const said = +(/\d+/.exec(info)?.[0] ?? USUAL)
  // Until it's clear which of the two it is, its place is low: one that grows is calm, one that shrinks isn't.
  return !is || info.trim().toLowerCase() === 'svg' ? '96px' : `${Math.min(HIGH, Math.max(LOW, said))}px`
}
export function room(kind: Kind, text: string, info: string): string {
  if (kind === 'visual') return `calc(${HEAD}rem + ${tall(text, info)})`
  const type = /"type"\s*:\s*"(\w*)"/.exec(text)?.[1]?.toLowerCase()
  return `${type && type !== 'share' ? CHART : SHARE}rem`
}
