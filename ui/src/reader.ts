import { Lexer, type Token, Tokenizer } from 'marked'
import { extensions } from './mathin'

/// Reads Markdown as agents write it. Loaded apart, because typing doesn't need it.

/// Only ~~two~~ strike through. With one, "3~5 minutes, 7~9 hours" would.
class Own extends Tokenizer { del(...a: Parameters<Tokenizer['del']>) { return a[0].startsWith('~~') ? super.del(...a) : undefined } }
export const read = (text: string): Token[] => new Lexer({ gfm: true, tokenizer: new Own(), extensions }).lex(text)
