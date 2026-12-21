import { Lexer, type Token, Tokenizer, type Tokens } from 'marked'
import { extensions } from './mathin'

/// Reads Markdown as agents write it. Loaded apart, because typing doesn't need it.

/// Only ~~two~~ strike through. With one, "3~5 minutes, 7~9 hours" would.
class Own extends Tokenizer { del(...a: Parameters<Tokenizer['del']>) { return a[0].startsWith('~~') ? super.del(...a) : undefined } }
export const read = (text: string): Token[] => new Lexer({ gfm: true, tokenizer: new Own(), extensions }).lex(text)

/// While an answer arrives, only its end is read again: the blocks before the last two don't change by what comes after them.
/// The last two, because the first line of a block that is still being written can decide whether it joins the one before.
/// A text with a link defined in it is read whole, as other blocks can use that definition. A few answers can stream at once.
///
/// "Here is what I did:" with only "-" under it is a heading in Markdown, but while it arrives that is nearly always a list, a table or
/// a line that begins. So such a last line stays out until more comes. Once the answer has ended, `read` reads all of it.
const guess = (t: Token | undefined): boolean => !t ? false : t.type === 'heading' ? /\n[ \t]*(?:=+|-+)[ \t]*$/.test(t.raw)
  : t.type === 'list' ? guess((t as Tokens.List).items.at(-1)?.tokens.at(-1)) : t.type === 'blockquote' && guess(t.tokens?.at(-1))
const streaming: { text: string; all: Token[] }[] = []
export function readOn(text: string): Token[] {
  const i = streaming.findIndex((x) => text.startsWith(x.text)), was = i >= 0 ? streaming.splice(i, 1)[0] : null
  let cut = was ? was.all.length : 0
  for (let n = 0; n < 2 && cut > 0;) if (was!.all[--cut].type !== 'space') n++
  // A formula that is still open ($$ or \[) can close blocks further down and take all between into it.
  const keep = was && cut > 0 && !was.all.some((t, j) => t.type === 'def' || (j < cut && (t.type === 'paragraph' || t.type === 'text') && /\$\$|\\\[/.test(t.raw))) ? was.all.slice(0, cut) : []
  const tail = read(text.slice(keep.reduce((n, t) => n + t.raw.length, 0)))
  // A link defined at the end can be used above it: then all is read again.
  const all = keep.length && tail.some((t) => t.type === 'def') ? read(text) : [...keep, ...tail]
  if (guess(all.at(-1))) { if (was) streaming.unshift(was); return readOn(text.slice(0, text.lastIndexOf('\n'))) }
  streaming.unshift({ text, all }); streaming.length = Math.min(streaming.length, 4)
  return all
}
