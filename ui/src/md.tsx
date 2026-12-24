import { openHere } from './browse'
import { createContext, memo, type ReactNode, Suspense, useContext, useEffect, useMemo, useReducer, useState } from 'react'
import type { Token, Tokens } from 'marked'
import { B, cx } from './kit/kit'
// Small, and there at once: a block keeps its shape while what draws it comes.
import './codebox.css'
import { shownName, shownText } from './shown'
import { closed, type Kind, kindOf, room, titleOf, unsure } from './drawnkind'
import { later, part } from './part'
import { named, type Where } from './path'
import type { Formula } from './mathin'
import { keep, shell, Signal } from './store'
import { say, speak, unsayAs } from './ui'

/// Text of an agent. It never becomes HTML: every piece is drawn as an element, so nothing in it can run.

/// Opens a file that is named in the text, at that line. Set by the chat that is open.
/// `at`: where the open task works, for a whole path like `C:\work\app\src\a.ts`.
export const opens: { file: ((path: string, line?: number) => void) | null; at: () => Where | null } = { file: null, at: () => null }

/// For a Markdown file instead of a message: where its links lead from the top of the project, and its own pictures.
export const InFile = createContext<{ at: (href: string) => string; pic: (href: string, text: string) => ReactNode } | null>(null)
const safe = (u: string) => /^(https?:|mailto:)/i.test(u)
const LINE = /(?::|#L)(\d+)(?:(?::\d+)|-L?\d+)?$/
/// The path and the line of something like src/cart.js:19 or src/cart.js#L19-L25.
export const placeOf = (s: string) => ({ path: s.replace(LINE, ''), line: LINE.test(s) ? +LINE.exec(s)![1] : undefined })
const File = ({ at, children }: { at: string; children: ReactNode }) => <button type="button" className="path" data-file={at} onClick={() => { const p = placeOf(at); opens.file?.(p.path, p.line) }}>{children}</button>
/// A button when it's a file of the project, and `no` when it isn't.
export function Named({ of, no, children }: { of: string; no: ReactNode; children: ReactNode }) { const at = opens.file && named(of, opens.at()); return at ? <File at={at}>{children}</File> : no }
const decoded = (s: string) => { try { return decodeURIComponent(s) } catch { return s } }
/// A path, a command or something like it: there every sign counts, also one that you can't see.
const strict = (s: string) => !!named(s, null) || /[\\/]|^([$>]|[a-z][\w.-]*)\s/.test(s)
const plain = (s: string) => s.replace(/&(amp|lt|gt|quot|#39);/g, (_, n: string) => ({ amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'" })[n]!)

/// Sites that open without a question. Every other one asks the first time, with the whole address: text that looks like
/// `src/cart.js` can lead anywhere.
const KNOWN = ['github.com', 'gitlab.com', 'bitbucket.org', 'stackoverflow.com', 'developer.mozilla.org', 'learn.microsoft.com', 'npmjs.com', 'pypi.org', 'crates.io', 'docs.rs', 'nodejs.org', 'react.dev', 'vite.dev', 'typescriptlang.org', 'rust-lang.org', 'python.org']
export const hostOf = (href: string) => { try { const u = new URL(href); return u.protocol === 'mailto:' ? u.pathname : u.hostname } catch { return '' } }
const asked = new Set<string>(keep.get<string[]>('sites', []))
export const trust = (href: string) => { asked.add(hostOf(href).toLowerCase()); keep.set('sites', [...asked]) }
export const asksFirst = (href: string) => { const h = hostOf(href).toLowerCase(); return !KNOWN.some((k) => h === k || h.endsWith('.' + k)) && !asked.has(h) }
/// Whether the text of a link already is its address, so that the host needn't stand next to it.
export const sameAsText = (href: string, text: string) => { const bare = (x: string) => x.trim().replace(/^(https?:\/\/|mailto:)/i, '').replace(/\/$/, '').toLowerCase(); return bare(text) === bare(href) }
/// Asks before a website opens that you never went to from here.
const AskLater = later(() => import('./mdmore').then((m) => ({ default: m.AskSite })))
export const AskSite = (p: { href: string; close: () => void }) => <Suspense fallback={null}><AskLater {...p} /></Suspense>
export function Link({ href, text, children }: { href: string; text: string; children: ReactNode }) {
  const [ask, setAsk] = useState(false), file = useContext(InFile)
  if (!safe(href)) href = file?.at(href) ?? href
  if (!safe(href)) return <Named of={decoded(href).replace(/^(file:\/\/)?\/(?=[A-Za-z]:[\\/])/, '')} no={<>{children}</>}>{children}</Named>
  const host = hostOf(href)
  return <><a href={href} title={shownName(href)} onClick={(e) => { e.preventDefault(); /* Words of it were selected. */ if ((e.detail && !getSelection()!.isCollapsed) || openHere(href)) return; if (asksFirst(href)) setAsk(true); else shell()?.openUrl(href) }}>{children}{!sameAsText(href, text) && host && <small className="host"> {shownName(host)}</small>}</a>
    {ask && <AskSite href={href} close={() => setAsk(false)} />}</>
}

/// A picture from the internet would tell its owner that you read this, so that stays a link.
function Picture({ href, text }: { href: string; text: string }) { const f = useContext(InFile); return f?.pic(href, text) ?? <Link href={href} text={text || href}>{text || href}</Link> }
function inline(ts: Token[] | undefined): ReactNode {
  return ts?.map((t, i) => {
    switch (t.type) {
      case 'strong': return <strong key={i}>{inline(t.tokens)}</strong>
      case 'em': return <em key={i}>{inline(t.tokens)}</em>
      case 'del': return <del key={i}>{inline(t.tokens)}</del>
      case 'br': return <br key={i} />
      case 'codespan': return <Named key={i} of={t.text} no={<code>{strict(t.text) ? shownName(t.text) : shownText(t.text)}</code>}>{shownName(t.text)}</Named>
      case 'link': return <Link key={i} href={t.href} text={t.text}>{inline(t.tokens)}</Link>
      case 'image': return <Picture key={i} href={t.href} text={t.text} />
      // The only way to begin a new line in the cell of a table. Other HTML stays text.
      case 'html': return /^<br\s*\/?>$/i.test(t.raw) ? <br key={i} /> : t.raw
      case 'math': return <Tex key={i} f={t as Formula} />
      default: return 'tokens' in t && t.tokens ? <span key={i}>{inline(t.tokens)}</span> : plain('text' in t ? t.text : t.raw)
    }
  })
}

// What draws formulas is read when the first one comes. Until then, and when it can't be read, the formula shows as it was written.
let draws: typeof import('./math').formula | null = null
const Tex = ({ f }: { f: Formula }) => {
  const [draw, set] = useState(() => draws)
  useEffect(() => { if (draw) return; let here = true; void import('./math').then((m) => { draws = m.formula; if (here) set(() => draws) }, () => {}); return () => { here = false } }, [draw])
  const at = useMemo(() => draw?.(f.text, f.block), [draw, f.text, f.block]), raw = <code>{shownText(f.raw.trim())}</code>
  return f.block ? <div className="math-b" data-tex={f.text} tabIndex={at ? 0 : undefined}>{at ?? raw}</div> : <span className="math-i" data-tex={f.text}>{at ?? raw}</span>
}

// What colours code, and draws a block with its name, numbers and buttons, is read right after the first drawing. A chat comes
// after the engine answers, so it's almost always there first. Code that is there before it gets its box then.
let paint: typeof import('./hl') | null = null, Box: typeof import('./codebox').Code | null = null
const sPaint = new Signal()
export const colours = { read: () => Promise.all([import('./hl'), import('./codebox')]).then(([h, c]) => { paint = h; Box = c.Code; sPaint.fire() }), get paint() { return paint } }
export function Code({ text, info }: { text: string; info: string }) {
  const [, again] = useReducer((x: number) => x + 1, 0)
  // The box can come between the first drawing and this effect: then it is drawn now, instead of never.
  const drawn = !!Box
  useEffect(() => { if (Box) { if (!drawn) again(); return } return sPaint.sub(again) }, [])
  // Until the box is there, or when it can't load: Copy works, and a long block is as high as it will be folded, so nothing jumps.
  // Its name and lines wait a moment unseen (codebox.css), so when the box comes at once you never see them change.
  const long = !Box && text.split('\n').length > 22
  return Box ? <Box text={text} info={info} /> : <div className="codebox cb-wait"><div className="codebox-h"><span className="cb-lang">{info.split(/\s/)[0] || 'Code'}</span><span className="gap" /><CopyB lab="Copy the code" word text={() => text} /></div><div className="cb-b"><pre tabIndex={0} style={long ? { maxHeight: '16lh', overflow: 'auto' } : undefined}><code>{text}</code></pre></div></div>
}
/// A chart or a small visual (drawnkind.ts says which blocks). What draws it comes with the first one; its place is kept until then.
const Live = createContext(false)
type Drawing = { kind: Kind; text: string; info: string; open: boolean }
const Drawn = part<Drawing>(() => import('./drawn').then((m) => m.Drawn, () => Code))
function Fence({ t }: { t: Token }) {
  const live = useContext(Live), text = (t as Tokens.Code).text, info = (t as Tokens.Code).lang ?? '', kind = kindOf(info)
  if (live && unsure(t.raw, info)) return null
  if (!kind) return <Code text={text} info={info} />
  return <Suspense fallback={<div data-drawn style={{ height: room(kind, text, info), containerType: 'inline-size' }} />}><Drawn kind={kind} text={text} info={info} open={live && !closed(t.raw)} /></Suspense>
}
/// Once it works, the error is gone.
const noCopy = { as: 'copy', bad: true }
/// `md`: written by an agent. Then Word and mail get it formatted, and all else the same text as ever (rich.ts).
export const put = (t: string, md?: boolean) => { const plain = () => navigator.clipboard.writeText(t); return md ? import('./rich').then((m) => m.put(t)).catch(plain) : plain() }
/// Gets a tick for a moment, right where you look. `word`: says Copy next to the icon.
export function CopyB({ lab, text, h = 26, word, md }: { lab: string; text: () => string; h?: number; word?: boolean; md?: boolean }) {
  const [at, setAt] = useState(0)
  useEffect(() => { if (!at) return; const t = setTimeout(() => setAt(0), 1500); return () => clearTimeout(t) }, [at])
  return <B k="gho" h={h} className={cx(!!at && 'copied', word && 'copy-w')} icon={at ? 'check' : 'copy'} lab={word ? undefined : at ? 'Copied' : lab} {...(word ? { 'aria-label': at ? 'Copied' : lab } : {})} onClick={() => void put(text(), md).then(() => { setAt(Date.now()); speak('Copied'); unsayAs('copy') }, () => say('Couldn’t copy', noCopy))}>{word ? (at ? 'Copied' : 'Copy') : undefined}</B>
}
export const copy = (t: string, md?: boolean) => { void put(t, md).then(() => say('Copied', { as: 'copy' }), () => say('Couldn’t copy', noCopy)) }

const CopyTable = later(() => import('./mdmore').then((m) => ({ default: m.CopyTable })))

const Block = memo(({ t }: { t: Token }): ReactNode => {
  switch (t.type) {
    case 'code': return <Fence t={t} />
    case 'heading': return <h3 dir="auto" data-d={t.depth} className={t.depth > 2 ? 'small' : undefined}>{inline(t.tokens)}</h3>
    case 'blockquote': return <blockquote dir="auto">{(t.tokens ?? []).map((x, i) => <Block key={i} t={x} />)}</blockquote>
    case 'hr': return <hr />
    case 'list': {
      const L = t.ordered ? 'ol' : 'ul'
      return <L start={t.ordered && t.start !== 1 ? Number(t.start) : undefined}>{(t as Tokens.List).items.map((it, i) => (
        <li key={i} dir="auto" className={it.task ? 'todo' : undefined}>{it.task && <input type="checkbox" checked={!!it.checked} readOnly tabIndex={-1} aria-label={it.checked ? 'Done' : 'Not done'} />}
          {it.tokens.filter((x) => x.type !== 'checkbox').map((x, n) => x.type === 'text' ? <span key={n}>{inline(x.tokens ?? [x])}</span> : <Block key={n} t={x} />)}</li>))}</L>
    }
    case 'table': { const b = t as Tokens.Table; return <div className="tablewrap"><div className="tablebox"><table><thead><tr>{b.header.map((h, i) => <th key={i} dir="auto">{inline(h.tokens)}</th>)}</tr></thead>
      <tbody>{b.rows.map((r, i) => <tr key={i}>{r.map((x, n) => <td key={n} dir="auto">{inline(x.tokens)}</td>)}</tr>)}</tbody></table></div><Suspense fallback={null}><CopyTable t={b} /></Suspense></div> }
    case 'space': case 'def': return null
    case 'math': return <Tex f={t as Formula} />
    case 'paragraph': case 'text': return <p dir="auto">{inline(t.tokens ?? [t])}</p>
    default: return <p dir="auto">{t.raw}</p>
  }
  // The address of [a link][1] can stand below it, and come later than the words of this block. Code has no links.
}, (a, b) => a.t.raw === b.t.raw && a.t.type === b.t.type && (a.t === b.t || a.t.type === 'code' || !a.t.raw.includes('[') || JSON.stringify(a.t) === JSON.stringify(b.t)))

// The Markdown reader comes in a file of its own, asked for right at the start. A chat only arrives after the engine answers,
// so it's almost always there first. If not, the text shows as plain paragraphs for a moment.
let reader: ((text: string) => Token[]) | null = null, readOn: ((text: string) => Token[]) | null = null
const sReader = new Signal()
const load = (n: number): Promise<void> => import('./reader').then((m) => { reader = m.read; readOn = m.readOn; sReader.fire() }, () => (n ? new Promise<void>((r) => setTimeout(r, 1000)).then(() => load(n - 1)) : undefined))
export const mdReady = load(3)
const plainBlocks = (text: string) => text.split(/\n{2,}/).filter((p) => p.trim()).map((p) => ({ type: 'paragraph', raw: p, text: p, tokens: undefined }) as unknown as Token)
export const blocks = (text: string): Token[] => { if (!reader) return plainBlocks(text); try { return reader(text).filter((t) => t.type !== 'space') } catch { return [{ type: 'paragraph', raw: text, text, tokens: undefined } as unknown as Token] } }

/// Only the words, the way they are drawn: for finding something in them.
export const plainText = (text: string): string => blocks(text).map(words).filter(Boolean).join('\n')
export function words(t: Token): string {
  switch (t.type) {
    case 'code': { const k = kindOf(t.lang ?? ''); return k ? titleOf(k, t.text) : t.text }
    case 'codespan': return t.text
    case 'br': return ' '
    case 'space': case 'def': case 'hr': return ''
    case 'image': return t.text || t.href
    case 'html': return /^<br\s*\/?>$/i.test(t.raw) ? ' ' : t.raw
    case 'math': return t.raw.trim()
    case 'list': return (t as Tokens.List).items.map((x) => x.tokens.map(words).filter(Boolean).join('\n')).join('\n')
    case 'table': { const b = t as Tokens.Table; return [b.header, ...b.rows].flatMap((r) => r.map((c) => c.tokens.map(words).join(''))).join('\n') }
    case 'blockquote': return (t.tokens ?? []).map(words).filter(Boolean).join('\n')
    default: return 'tokens' in t && t.tokens?.length ? t.tokens.map(words).join('') : plain('text' in t ? t.text : t.raw)
  }
}

/// While an answer arrives, only its end is read again (`readOn` in reader.ts).
export const readLive = (text: string): Token[] => { if (!readOn) return blocks(text); try { return readOn(text).filter((t) => t.type !== 'space') } catch { return blocks(text) } }
/// Text that is finished is read once. While it arrives it's read again, but only the last block is drawn again (see `Block`).
const done = new Map<string, Token[]>()
function read(text: string, live: boolean): Token[] {
  const had = done.get(text)
  if (had) return had
  if (live) return readLive(text)
  const t = blocks(text)
  if (!live && reader) { if (done.size > 400) done.delete(done.keys().next().value!); done.set(text, t) }
  return t
}
export const Markdown = memo(({ text, live = false }: { text: string; live?: boolean }) => {
  // Drawn as plain text before the reader came: drawn again once it's there.
  const plain = !reader, [, again] = useReducer((n: number) => n + 1, 0)
  useEffect(() => { if (!plain) return; if (reader) again(); else return sReader.sub(again) }, [plain])
  return <Live value={live}><div className="md">{read(text, live).map((t, i) => <Block key={i} t={t} />)}</div></Live>
})
