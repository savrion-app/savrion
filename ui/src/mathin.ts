import type { TokenizerExtensionFunction } from 'marked'

/// Where a formula begins and ends in Markdown: $...$, $$...$$, \(...\) and \[...\]. Drawing them is math.tsx, read when there is one.
/// An amount such as "$5 and $10", a variable such as $HOME and an escaped \[bracket\] stay text.

export type Formula = { type: 'math'; raw: string; text: string; block: boolean }
const make = (raw: string, text: string, block: boolean): Formula => ({ type: 'math', raw, text: text.trim(), block })
/// Words of three letters and more are prose, unless something stands there that only a formula has.
const prose = (t: string) => !/\\[A-Za-z,;!{]|\^|_\{/.test(t) && /[A-Za-z]{3}/.test(t)
const signs = (t: string) => /\\[A-Za-z]|[\^_=+<>|]/.test(t)

/// `before`: the sign in front of it.
export function inlineAt(src: string, before = ''): Formula | undefined {
  let m = /^\$\$((?:[^$\\]|\\[\s\S]){1,20000}?)\$\$/.exec(src)
  if (m) return m[1].trim() && !prose(m[1]) ? make(m[0], m[1], true) : undefined
  m = /^\\\(((?:[^\\]|\\(?!\))[\s\S]){1,20000}?)\\\)/.exec(src)
  if (m) return m[1].trim() && !prose(m[1]) ? make(m[0], m[1], false) : undefined
  m = /^\\\[((?:[^\\]|\\(?!\])[\s\S]){1,20000}?)\\\]/.exec(src)
  if (m) return signs(m[1]) && !prose(m[1]) ? make(m[0], m[1], true) : undefined
  // No space inside the signs, and no letter or digit against the outside.
  if (/[\p{L}\p{N}$\\]/u.test(before)) return
  m = /^\$(?![\s$])((?:[^$\\\n]|\\[^\n]|\n(?!\s*\n)){1,2000}?)\$(?![\p{L}\p{N}$])/u.exec(src)
  return m && !/\s$/.test(m[1]) && !prose(m[1]) ? make(m[0], m[1], false) : undefined
}
export function blockAt(src: string): Formula | undefined {
  const m = /^ {0,3}(?:\$\$([\s\S]{1,20000}?)\$\$|\\\[([\s\S]{1,20000}?)\\\])[ \t]*(?:\n+|$)/.exec(src), t = m?.[1] ?? m?.[2]
  return m && t?.trim() && !prose(t) && (m[1] !== undefined || signs(t)) ? make(m[0], t, true) : undefined
}
const at = (n: number) => (n < 0 ? undefined : n)
const inline: TokenizerExtensionFunction = (src, tokens) => inlineAt(src, (tokens as { raw: string }[]).at(-1)?.raw.slice(-1)) as ReturnType<TokenizerExtensionFunction>
const block: TokenizerExtensionFunction = (src) => blockAt(src) as ReturnType<TokenizerExtensionFunction>
/// For the reader of Markdown.
export const extensions = {
  renderers: {}, childTokens: {}, inline: [inline], block: [block],
  startInline: [(s: string) => at(s.search(/\$|\\[([]/))], startBlock: [(s: string) => { const n = s.search(/\n {0,3}(?:\$\$|\\\[)/); return n < 0 ? undefined : n + 1 }],
}
