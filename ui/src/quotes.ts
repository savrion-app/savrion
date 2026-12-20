import { piece } from './part'

/// Words you ask about stand at the top of your message as `>` quotes, each followed by an empty line. The box shows them as
/// cards above what you type, and your message in the chat shows them the same way. What is sent stays plain text.
/// `sent`: a message as it was sent, trimmed, so the last quote may end the text.
export function quotesOf(text: string, sent = false) {
  const head = (sent ? /^(?:(?:>.*(?:\n|$))+(?:\n|$))+/ : /^(?:(?:>.*\n)+\n)+/).exec(text)?.[0] ?? ''
  return { head, rest: text.slice(head.length), quotes: head.split(/\n\n/).filter((b) => b.trim()).map((b) => b.trim().replace(/^> ?/gm, '')) }
}
export const quoted = (t: string) => `> ${t.trim().replace(/\n/g, '\n> ')}\n\n`
/// They come in a file of their own, read right after the first drawing with the other pieces of a chat.
export const QuoteCards = piece(() => import('./quotecards').then((m) => m.QuoteCards))
/// Your message: what you asked about first, quiet, then your own words. Until its file is there, the words as they are.
export const Said = piece(() => import('./quotecards').then((m) => m.Said), ({ text }: { text: string }) => text)
