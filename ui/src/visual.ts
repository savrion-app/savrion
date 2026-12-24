import { isSvg } from './drawnkind'

/// A small HTML or SVG visual of an agent, made ready for its frame. What an agent writes can come from a web page or a file it read,
/// so it's treated as if a stranger wrote it. Three layers, and each one holds without the others (test/visual-safe.mjs):
/// 1. The frame is a sandbox that allows nothing: no scripts, no origin of its own, no forms, windows, downloads or other pages.
///    Never add allow-scripts. On Windows the start script of the app window is given to every frame in it that can run scripts.
/// 2. Its policy lets nothing be fetched, only pictures and fonts that are written in the visual itself.
/// 3. Only elements and attributes from the lists below go in. So no link, address or reload is left to go anywhere with.

export const RULES = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; form-action 'none'; base-uri 'none'"

/// What the frame may do: nothing. The only place that says so.
export const FRAME = { sandbox: '', referrerPolicy: 'no-referrer' } as const

const HTML = new Set(('html head body title style div span p h1 h2 h3 h4 h5 h6 ul ol li dl dt dd table caption colgroup col thead tbody tfoot tr th td section article header footer main aside nav hgroup figure figcaption ' +
  'blockquote pre code kbd samp var b strong i em u s small sub sup mark del ins q cite dfn abbr time data address bdi bdo ruby rt rp br hr wbr details summary label input button meter progress img').split(' '))
const SVG = new Set(('svg g defs symbol use path rect circle ellipse line polyline polygon text tspan textPath linearGradient radialGradient stop clipPath mask pattern marker image title desc style foreignObject ' +
  'filter feGaussianBlur feOffset feBlend feColorMatrix feComponentTransfer feFuncR feFuncG feFuncB feFuncA feComposite feFlood feMerge feMergeNode feMorphology feDropShadow').split(' '))
/// Their words stay, only what they do is gone.
const OPEN_UP = new Set(['a', 'form', 'font', 'center', 'fieldset', 'legend', 'picture', 'switch', 'big', 'tt', 'search'])
const NAMES = /^(class|id|style|title|lang|dir|role|aria-[a-z]+|data-[a-z\d-]+|alt|width|height|colspan|rowspan|span|scope|open|for|name|type|value|min|max|step|low|high|optimum|checked|disabled|start|reversed|datetime|align|valign|tabindex|hidden|color|size|bgcolor|border|cellpadding|cellspacing)$/
/// What an SVG element can have, besides `on…` and what goes somewhere.
const NOT_SVG = /^on|^(target|ping|download|action|formaction|srcset|srcdoc|nonce|autofocus|xml:base)$/i
const PICTURE = /^data:image\/(png|jpe?g|gif|webp|avif);base64,[a-z\d+/=\s]*$/i
export const isPicture = (v: string) => PICTURE.test(v)
export const answersMouse = (css: string) => /:(hover|checked|focus|active)\b/.test(css)
/// Whether it goes with the colours of the app: it names one of them, or none at all. A pattern with two runs of spaces next to each
/// other tries every way to part them, so in these a quote stands between them or there is one run (test/visual-hostile.mjs).
export const ownColours = (t: string, svg: boolean) => /currentcolor|light-dark\(|prefers-color-scheme/i.test(t) || (/var\(--(text|muted|line|surface|accent)\)/.test(t) && !/--(text|muted|line|surface|accent)\s*:/.test(t)) ||
  (!svg && !/#[\da-f]{3,8}\b|\b(rgb|hsl|oklch|oklab|lab|lch)a?\(|\b(color|background|fill|stroke)(-color)?\s*[:=]\s*(["']\s*)?[a-z]/i.test(t))
const SVG_NS = 'http://www.w3.org/2000/svg', HTML_NS = 'http://www.w3.org/1999/xhtml'

const known = (e: Element) => (e.namespaceURI === SVG_NS ? SVG : e.namespaceURI === HTML_NS ? HTML : null)?.has(e.localName) ?? false
function fits(e: Element, a: Attr): boolean {
  const n = a.name.toLowerCase(), v = a.value.trim()
  if (n === 'href' || n === 'xlink:href') return e.namespaceURI === SVG_NS && (v.startsWith('#') || (e.localName === 'image' && isPicture(v)))
  if (n === 'src') return e.localName === 'img' && isPicture(v)
  if (n === 'type' && e.localName === 'input') return /^(checkbox|radio|range)$/i.test(v)
  return e.namespaceURI === SVG_NS ? !NOT_SVG.test(n) && !/^\s*(javascript|https?):/i.test(v) : NAMES.test(n)
}
/// An input for words could ask for a password. It couldn't send it anywhere, but it doesn't belong in a picture.
const isField = (e: Element) => e.localName === 'input' && !/^(checkbox|radio|range)$/i.test(e.getAttribute('type')?.trim() ?? '')
const allOf = (d: Document) => [...d.documentElement.querySelectorAll('*')]

/// More than this isn't a small visual. One `use` can stand for thousands of shapes, so what it draws is counted, not what is written.
/// Deeper than DEEP isn't one either: a browser stops nesting elements at 512, but a chain of `use` can be as long as its text.
const LETTERS = 300_000, ELEMENTS = 5000, DRAWN = 20_000, DEEP = 600, COMMENTS = 2000
/// Comments are counted before the browser reads any of it: the time it takes for those in front of a page grows with their square, and
/// thirty thousand of them held the whole app up for seconds, each time their chat opened. Everything counts that can become one, wherever
/// it stands (`<!`, `<?`, and `</` without a name), so also in a style or in another comment: that only refuses more.
export function tooManyComments(t: string): boolean {
  let n = 0
  for (let i = t.indexOf('<'); i >= 0; i = t.indexOf('<', i + 1)) {
    const c = t[i + 1]
    if ((c === '!' || c === '?' || (c === '/' && !/[a-z]/i.test(t[i + 2] ?? ''))) && ++n > COMMENTS) return true
  }
  return false
}
/// Without a function that calls itself: a long chain would break it, and with it the whole chat.
export function tooMuch(d: Pick<Document, 'documentElement' | 'getElementById'>): boolean {
  type At = { e: Element; to: Element[]; i: number; n: number; deep: number }
  const had = new Map<Element, { n: number; deep: number }>(), at: At[] = [], NONE = { n: 0, deep: 0 }
  const enter = (e: Element) => {
    const to = [...e.children]
    for (const a of e.attributes) for (const m of a.value.matchAll(/^#(.+)$|url\(\s*["']?#([^"')]+)/g)) {
      const x = m[1] && !/href$/.test(a.name) ? null : d.getElementById((m[1] ?? m[2]).trim())
      if (x) to.push(x)
    }
    // A circle draws nothing the second time round.
    had.set(e, NONE); at.push({ e, to, i: 0, n: 1, deep: 1 })
  }
  enter(d.documentElement)
  while (at.length) {
    const now = at.at(-1)!, next = now.to[now.i]
    if (next && !had.has(next)) { if (at.length >= DEEP) return true; enter(next); continue }
    if (next) { const x = had.get(next)!; now.i++; now.n += x.n; now.deep = Math.max(now.deep, x.deep + 1); if (now.n > DRAWN || now.deep > DEEP) return true; continue }
    had.set(now.e, { n: now.n, deep: now.deep }); at.pop()
  }
  return false
}

/// `moves`: something in it answers to the mouse, so the frame has to get it. `own`: it goes with the colours of the app.
export type Ready = { body: string; css: string; title: string; svg: boolean; moves: boolean; own: boolean }
const NOT = (s: string) => ({ why: `This visual can’t be shown: ${s}, so here is its code.` })
export function ready(text: string): Ready | { why: string } {
  if (text.length > LETTERS || tooManyComments(text)) return NOT('it’s too large')
  // Read apart from the page: nothing in it runs or is fetched.
  const parse = (s: string) => new DOMParser().parseFromString(s, 'text/html'), d = parse(text.replace(/^\s*<\?xml[^>]*>/i, '')), all = allOf(d)
  if (all.length > ELEMENTS || tooMuch(d)) return NOT('it’s too large')
  if (all.some((e) => e.localName === 'script' || e.getAttributeNames().some((n) => /^on/i.test(n)))) return NOT('it needs a script, and Savrion doesn’t run scripts from answers')
  const title = (d.querySelector('title')?.textContent ?? d.querySelector('svg')?.getAttribute('aria-label') ?? '').replace(/\s+/g, ' ').trim().slice(0, 200)
  let css = ''
  for (const e of all) {
    if (!e.isConnected) continue
    if (e.localName === 'style') { css += e.textContent + '\n'; e.remove() }
    else if (e.localName === 'title' && e.namespaceURI === HTML_NS) e.remove()
    else if (OPEN_UP.has(e.localName)) e.replaceWith(...e.childNodes)
    else if (!known(e) || isField(e)) e.remove()
    else for (const a of [...e.attributes]) if (!fits(e, a)) e.removeAttributeNode(a)
  }
  // A drawing without a viewBox can't get smaller with a narrow window, and would be cut off.
  const top = d.body.firstElementChild, px = (n: string) => /^\s*([\d.]+)(px)?\s*$/.exec(top!.getAttribute(n) ?? '')?.[1]
  if (top?.localName === 'svg' && !top.hasAttribute('viewBox') && +(px('width') ?? 0) > 0 && +(px('height') ?? 0) > 0) top.setAttribute('viewBox', `0 0 ${px('width')} ${px('height')}`)
  // The body can have a style or a class of its own.
  const box = d.createElement('div')
  for (const a of ['class', 'id', 'style']) { const v = d.body.getAttribute(a); if (v !== null) box.setAttribute(a, v) }
  box.append(...d.body.childNodes)
  const body = box.attributes.length ? box.outerHTML : box.innerHTML
  // Text can turn into other elements when it's read a second time. The frame reads it a second time, so that is looked at here.
  const again = parse(body), rest = allOf(again)
  if (/<\/style/i.test(css) || again.head.children.length || rest.some((e) => !known(e) || isField(e) || e.localName === 'style' || [...e.attributes].some((a) => !fits(e, a)))) return NOT('something in it isn’t written the right way')
  if (!again.body.textContent!.trim() && !again.querySelector('svg :not(defs, title, desc), img, meter, progress, hr') && !css) return NOT('there is nothing in it')
  const written = css + body, svg = isSvg(body) && again.body.children.length === 1
  return {
    body, css, title, svg, moves: answersMouse(css) || !!again.querySelector('details, input, [title], svg title') || !svg,
    // Colours that were picked without looking at the app are picked for paper. Those stand on white, or dark words would be gone in the dark.
    own: ownColours(written, svg),
  }
}

const TOKENS = { text: '--t', muted: '--s', line: '--l2', surface: '--r', accent: '--ion' }
/// The whole page for the frame. What we say comes first: a policy only counts for what stands after it.
export function page(r: Ready, look: { dark: boolean; still: boolean; px: number; colour: (name: string) => string }): string {
  const dark = r.own && look.dark, vars = r.own ? Object.entries(TOKENS).map(([k, v]) => `--${k}:${look.colour(v)}`).join(';') : '--text:#16171A;--muted:#4C5058;--line:#CDD0D5;--surface:#F3F4F5;--accent:#6A4FE8'
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${RULES}"><meta http-equiv="x-dns-prefetch-control" content="off"><style>
:root{color-scheme:${dark ? 'dark' : 'light'};${vars}}*{box-sizing:border-box}html{background:${r.own ? 'transparent' : '#FFFFFF'};scrollbar-width:thin}
body{margin:0;padding:${r.svg ? 0 : r.own ? '2px' : '16px'};color:var(--text);font:${look.px}px/1.5 'Segoe UI',system-ui,sans-serif;overflow-wrap:break-word}img{max-width:100%}${r.svg ? 'html,body{height:100%;overflow:hidden}body>svg{display:block;width:100%;height:100%}' : ''}
</style><style>${r.css}</style>${look.still ? '<style>*,*::before,*::after{animation:none!important;transition:none!important}</style>' : ''}</head><body>${r.body}</body></html>`
}
