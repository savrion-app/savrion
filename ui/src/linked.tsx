import { memo, type ReactNode, useMemo } from 'react'
import { hostOf, Link } from './md'
import { shown } from './shown'

/// Addresses in text that isn't Markdown: your own message, what a command said, an error. Only the address becomes a link, by the
/// same rules as in an answer (`Link` in md.tsx), and every other sign stays as it is.

/// Every part of it has an end, so that no text can make this slow (test/links.mjs). Something like `file://x` or `ssh://git@x` is
/// taken too, so that nothing inside it looks like an address of its own.
const FIND = /(?<![a-z0-9+.-])(?:[a-z][a-z0-9+.-]{1,19}:\/\/|www\.|mailto:)[^\s<>"`“”„«»。，、；：！？「」『』【】《》（）\p{Cc}\p{Cf}]{1,4001}|(?<![\w.+\-:/@])[\w.+-]{1,64}@[a-z0-9-]{1,63}(?:\.[a-z0-9-]{1,63}){0,8}\.[a-z]{2,24}(?![\w@-]|:[\w/~])/giu
/// Nobody presses the five hundredth. What comes after it stays text, so that a log full of addresses opens as fast as any other.
const MOST = 500, TRIES = 2000, LONGEST = 4000
const LAST = new Set([...'.,;:!?\'’‘*_~|\\…([{'].map((c) => c.charCodeAt(0)))
/// Where the address ends: before a bracket that closes something from before it, and without the signs of the sentence around it.
function ends(s: string) {
  const open = [0, 0, 0]
  let n = s.length
  for (let i = 0; i < n; i++) { const c = s.charCodeAt(i); if (c === 40) open[0]++; else if (c === 91) open[1]++; else if (c === 123) open[2]++; else if ((c === 41 && !open[0]--) || (c === 93 && !open[1]--) || (c === 125 && !open[2]--)) n = i }
  const cut = n
  while (n && LAST.has(s.charCodeAt(n - 1))) n--
  return [n, cut]
}
export type Address = { href: string; text: string }
export function addresses(text: string): (string | Address)[] {
  const out: (string | Address)[] = []
  let from = 0, links = 0, tries = 0
  FIND.lastIndex = 0
  for (let m = FIND.exec(text); m && links < MOST && tries++ < TRIES; m = FIND.exec(text)) {
    if (m[0].length > LONGEST) continue
    const [n, cut] = ends(m[0]), s = m[0].slice(0, n), web = /^https?:\/\/[\p{L}\p{N}[]/iu.test(s), www = /^www\.[^./]+\.[^.]/i.test(s), mail = /^(mailto:)?[^/:@]+@[^/:@]+$/i.test(s)
    // What stands after such a bracket can hold the next one.
    if (cut) FIND.lastIndex = m.index + cut
    if (!(web || www || mail)) continue
    const href = www ? 'http://' + s : web || /^mailto:/i.test(s) ? s : 'mailto:' + s
    if (!hostOf(href)) continue
    if (m.index > from) out.push(text.slice(from, m.index))
    out.push({ href, text: s }); links++; from = m.index + s.length
  }
  if (from < text.length || !out.length) out.push(text.slice(from))
  return out
}
export const Linked = memo(({ text }: { text: string }): ReactNode => {
  const all = useMemo(() => addresses(text), [text])
  return all.map((x, i) => (typeof x === 'string' ? x : <Link key={i} href={x.href} text={x.text}>{x.text}</Link>))
})

/// Text with `code` in it, as the agent wrote it. Plan steps and what you said about them. `links`: not inside a button.
export const inline = (t: string, links = true) => t.split(/(`[^`]+`)/).map((x, i) => (x.startsWith('`') && x.endsWith('`') && x.length > 2 ? <code key={i}>{shown(x.slice(1, -1))}</code> : links ? <Linked key={i} text={shown(x)} /> : shown(x)))
