/// What you ask about, as quiet cards above the box (as in ChatQuote.png), and the same quotes in your message in the chat.
/// A file of its own, so that the first script stays small.
import { type RefObject, useEffect } from 'react'
import { B } from './kit/kit'
import { Linked } from './linked'
import { quotesOf } from './quotes'

export function QuoteCards({ quotes, out, el }: { quotes: string[]; out: (i: number) => void; el: RefObject<HTMLTextAreaElement | null> }) {
  // Backspace at the very start of the box takes the last quote out, as it would take a letter.
  useEffect(() => {
    const t = el.current, k = (e: KeyboardEvent) => { if (e.key === 'Backspace' && !e.isComposing && !t!.selectionStart && !t!.selectionEnd) { e.preventDefault(); out(quotes.length - 1) } }
    t?.addEventListener('keydown', k); return () => t?.removeEventListener('keydown', k)
  })
  return <ul className="qcs" aria-label="You ask about">{quotes.map((q, i) => <li key={i} className="qc"><i className="qm" aria-hidden /><span dir="auto" title={q.length > 120 ? q.slice(0, 600) : undefined}>{q}</span><B k="gho" h={24} icon="x" lab="Take this quote out" onClick={() => out(i)} /></li>)}</ul>
}
export function Said({ text }: { text: string }) {
  const q = quotesOf(text, true)
  return q.quotes.length ? <>{q.quotes.map((x, i) => <div key={i} className="bq"><i className="qm" aria-hidden /><span><Linked text={x} /></span></div>)}<Linked text={q.rest} /></> : <Linked text={text} />
}
