import type { Token, Tokens } from 'marked'
import { blocks, words } from './md'
import type { Row } from './rows'
import { asText } from './rows'
import { formula } from './table'

/// An answer as formatted text on the clipboard, for Word and mail. The words come from an agent, so nothing it wrote is taken as
/// HTML: every tag here is one of ours, and all else is escaped. No pictures, styles or scripts, and links only to the web or a mail.

const esc = (s: string) => s.replace(/[\0-\x08\x0B\x0C\x0E-\x1F]/g, '').replace(/[&<>"'`]/g, (c) => `&#${c.charCodeAt(0)};`)
function link(href: string, inner: string) {
  try { const u = new URL(href); return /^(https?|mailto):$/.test(u.protocol) ? `<a href="${esc(u.href)}">${inner}</a>` : inner } catch { return inner }
}
/// Excel takes every line as a cell. Text that would begin a formula there gets a space in front, as in table.ts.
const safe = (h: string) => h.split('<br>').map((x) => (formula(x.replace(/<[^>]*>/g, '').trim()) ? '&#160;' + x : x)).join('<br>')

/// `linked`: already inside a link.
const inline = (ts: Token[] | undefined, linked = false): string => ts?.map((t) => {
  switch (t.type) {
    case 'strong': return `<strong>${inline(t.tokens, linked)}</strong>`
    case 'em': return `<em>${inline(t.tokens, linked)}</em>`
    // Word takes <del> as a change that someone tracked.
    case 'del': return `<s>${inline(t.tokens, linked)}</s>`
    case 'br': return '<br>'
    case 'html': return /^<br\s*\/?>$/i.test(t.raw) ? '<br>' : esc(t.raw)
    case 'codespan': return `<code>${esc(t.text)}</code>`
    case 'link': return linked ? inline(t.tokens, true) : link(t.href, inline(t.tokens, true))
    case 'image': return linked ? esc(words(t)) : link(t.href, esc(words(t)))
    case 'checkbox': return ''
    default: return 'tokens' in t && t.tokens ? inline(t.tokens, linked) : esc(words(t))
  }
}).join('') ?? ''

function block(t: Token): string {
  switch (t.type) {
    case 'space': case 'def': return ''
    case 'code': return `<pre><code>${esc(t.text)}</code></pre>`
    case 'heading': return `<h${t.depth}>${safe(inline(t.tokens))}</h${t.depth}>`
    case 'blockquote': return `<blockquote>${(t.tokens ?? []).map(block).join('')}</blockquote>`
    case 'hr': return '<hr>'
    case 'list': {
      const l = t as Tokens.List, L = l.ordered ? 'ol' : 'ul'
      return `<${L}${l.ordered && Number(l.start) !== 1 ? ` start="${Number(l.start)}"` : ''}>${l.items.map((it) => `<li>${it.task ? (it.checked ? '☑ ' : '☐ ') : ''}${it.tokens.map((x) => (x.type === 'text' ? safe(inline(x.tokens ?? [x])) : x.type === 'checkbox' ? '' : block(x))).join('')}</li>`).join('')}</${L}>`
    }
    case 'table': {
      const b = t as Tokens.Table, row = (r: Tokens.TableCell[], c: string) => `<tr>${r.map((x) => `<${c}>${safe(inline(x.tokens))}</${c}>`).join('')}</tr>`
      return `<table><thead>${row(b.header, 'th')}</thead><tbody>${b.rows.map((r) => row(r, 'td')).join('')}</tbody></table>`
    }
    case 'math': return `<p>${safe(esc(words(t)))}</p>`
    case 'paragraph': case 'text': return `<p>${safe(inline(t.tokens ?? [t]))}</p>`
    default: return `<p>${safe(esc(t.raw))}</p>`
  }
}
export const html = (text: string) => blocks(text).map(block).join('')

/// The whole chat. Only what an agent wrote is Markdown; your own messages and the steps stay as they stand.
export const chatHtml = (list: Row[], agent: string) => list.map((r) => {
  if (r.k === 'say' || r.k === 'plan') return `<p><strong>${esc(agent)}:</strong></p>${r.k === 'plan' ? `<h2>${safe(esc(r.title))}</h2>` : ''}${html(r.text)}`
  const text = asText([r], agent)
  return text && `<p>${safe(esc(text).replace(/\r?\n/g, '<br>'))}</p>`
}).join('')

/// Both at once: a program that only takes text gets exactly what it always got.
export const put = (text: string, made = html(text)) => navigator.clipboard.write([new ClipboardItem({ 'text/plain': new Blob([text], { type: 'text/plain' }), 'text/html': new Blob([made], { type: 'text/html' }) })])
