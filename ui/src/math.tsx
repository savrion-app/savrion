import { createElement, type ReactNode } from 'react'
import temml from 'temml'
import 'temml/dist/Temml-Local.css'
import './math.css'

/// Draws a formula as MathML, which the browser itself sets with the mathematical font of Windows. Like all text of an agent it
/// never becomes HTML: what temml gives is read, and only the known elements are made again, without links, styles of its own or
/// anything that loads.

const TAGS = new Set('math mrow mi mn mo mtext mspace ms mfrac msqrt mroot mstyle merror mpadded mphantom menclose msub msup msubsup munder mover munderover mmultiscripts mprescripts none mtable mtr mtd semantics'.split(' '))
const ATTRS = new Set('display displaystyle scriptlevel mathvariant mathsize mathcolor mathbackground width height depth lspace rspace voffset stretchy symmetric fence separator largeop movablelimits accent accentunder linethickness minsize maxsize columnalign rowspacing columnspacing columnlines rowlines notation form side rowspan columnspan'.split(' '))
/// Only how something looks, and never from elsewhere.
const CSS = /^(?:(?:padding|margin|border|text-align|font-(?:style|weight|size|family)|color|background-color|width|height|min-width|vertical-align|math-(?:style|depth|shift))[\w-]*\s*:\s*[^;:()\\]+;?\s*)*$/i
const styleOf = (s: string) => Object.fromEntries(s.split(';').filter((x) => x.includes(':')).map((x) => { const i = x.indexOf(':'); return [x.slice(0, i).trim().replace(/-([a-z])/g, (_, c: string) => c.toUpperCase()), x.slice(i + 1).trim()] }))

function again(n: Node, key = 0): ReactNode {
  if (n.nodeType === Node.TEXT_NODE) return n.textContent
  if (!(n instanceof Element)) return null
  const tag = n.localName, inside = [...n.childNodes].map(again)
  if (tag === 'annotation') return null
  if (!TAGS.has(tag)) return inside
  const props: Record<string, unknown> = { key }
  for (const a of n.attributes) {
    if (a.name === 'class') props.className = a.value
    else if (a.name === 'style') { if (CSS.test(a.value) && !/margin[^;]*-\d/.test(a.value)) props.style = styleOf(a.value) } else if (ATTRS.has(a.name.toLowerCase())) props[a.name] = a.value
  }
  return createElement(tag, props, ...inside)
}

const made = new Map<string, ReactNode>()
/// Null: this isn't a formula that can be read.
export function formula(tex: string, block: boolean): ReactNode {
  const k = (block ? '$$' : '$') + tex, had = made.get(k)
  if (had !== undefined) return had
  let out: ReactNode = null
  try {
    const html = temml.renderToString(tex, { displayMode: block, throwOnError: true, trust: false, strict: false, maxExpand: 500, maxSize: [20, 20] } as Parameters<typeof temml.renderToString>[1])
    const math = new DOMParser().parseFromString(html, 'text/html').querySelector('math')
    if (math) out = again(math)
  } catch { /* the text itself then shows */ }
  if (made.size > 500) made.clear()
  made.set(k, out)
  return out
}
