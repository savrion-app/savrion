import type { Token, Tokens } from 'marked'
import { words } from './md'
import { say } from './ui'

/// A table of an answer on the clipboard: as cells for Excel, Word and mail, or as text that stays straight in chat apps.

const line = (s: string) => s.replace(/<br\s*\/?>/gi, ' ').replace(/\s+/g, ' ').trim()
const cell = (c: Tokens.TableCell) => line(c.tokens.map((t: Token) => words(t)).join(''))
export const cells = (t: Tokens.Table): string[][] => [t.header, ...t.rows].map((r) => r.map(cell))

const html = (s: string) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!)
/// A number as Excel understands it, also with a sign, a unit of money or %. Not 007 or a long number: Excel would change those.
const number = (s: string) => /^[-+−]?[€$£¥]? ?(?!0\d)\d[\d.,  ]*%?$/.test(s) && s.replace(/\D/g, '').length < 16
/// Text of an agent must never become a formula that runs, and 1-2 must not become a date.
const asText = (s: string) => /^[=+\-@−\t\r]/.test(s) || /^\d/.test(s)
const keepText = (s: string) => asText(s) && !number(s)

/// What a program could take for a formula, with nothing in front of it.
export const formula = (s: string) => /^[=+\-@−]/.test(s) && !number(s)

export function forExcel(rows: string[][], align: (string | null)[]) {
  const td = (s: string, i: number, head: boolean) => { const css = [keepText(s) && "mso-number-format:'\\@'", align[i] && `text-align:${align[i]}`].filter(Boolean).join(';'), k = head ? 'th' : 'td'; return `<${k}${css ? ` style="${css}"` : ''}>${html(s)}</${k}>` }
  return {
    html: `<table>${rows.map((r, n) => `<tr>${r.map((s, i) => td(s, i, !n)).join('')}</tr>`).join('')}</table>`,
    // For programs that only take text. A space in front keeps a formula from running there too.
    text: rows.map((r) => r.map((s) => (formula(s) ? ' ' + s : s)).join('\t')).join('\n'),
  }
}

const letters = new Intl.Segmenter(undefined, { granularity: 'grapheme' })
/// Signs from Asia and emoji take two places.
const wide = (s: string) => { let n = 0; for (const { segment: c } of letters.segment(s)) n += /\p{Extended_Pictographic}|[ᄀ-ᅟ⺀-꓏가-힣豈-﫿︰-﹏＀-｠￠-￦]/u.test(c) ? 2 : 1; return n }
/// Between ``` the letters are all as wide in WhatsApp, Slack, Discord and Teams, so the columns stay straight.
export function forChat(rows: string[][], align: (string | null)[]) {
  const all = rows.map((r) => r.map((s) => s.replace(/`{3,}/g, "'''"))), w = (all[0] ?? []).map((_, i) => Math.max(1, ...all.map((r) => wide(r[i] ?? ''))))
  const put = (r: string[]) => w.map((n, i) => { const s = r[i] ?? '', room = n - wide(s), left = align[i] === 'right' ? room : align[i] === 'center' ? room >> 1 : 0; return ' '.repeat(left) + s + ' '.repeat(room - left) }).join('  ').trimEnd()
  return ['```', put(all[0] ?? []), w.map((n) => '-'.repeat(n)).join('  '), ...all.slice(1).map(put), '```'].join('\n')
}

export async function copyTable(t: Tokens.Table, how: 'excel' | 'chat') {
  const rows = cells(t)
  try {
    if (how === 'chat') await navigator.clipboard.writeText(forChat(rows, t.align))
    else { const x = forExcel(rows, t.align); await navigator.clipboard.write([new ClipboardItem({ 'text/html': new Blob([x.html], { type: 'text/html' }), 'text/plain': new Blob([x.text], { type: 'text/plain' }) })]) }
    say(how === 'excel' ? 'Copied. Paste it in Excel, Word or a mail' : 'Copied as text')
  } catch { say('Couldn’t copy', { bad: true }) }
}
