/// `@` and `/` in the message you are writing: where they begin, and how the name of a file stands in the message. Only text
/// in, text out.

/// What is being typed behind a sign, up to the cursor.
export type Typed = { kind: '@' | '/' | '#'; from: number; q: string; /** The name stands between quotes: `@"`. */ quoted: boolean; /** Opened with the plus button, so there is no sign in the text. */ bare?: true }
/// Where it ends: at the cursor.
export const endOf = (t: Typed) => t.from + (t.bare ? 0 : 1) + t.q.length

/// Back from `inside`, also when it's only half typed.
export const outside = (text: string) => text.replace(/\\(?:u([0-9a-f]{4})|(["\\]))/gi, (_, u: string | undefined, c: string) => (u ? String.fromCharCode(parseInt(u, 16)) : c))

/// `plus`: where the cursor was when the plus button opened the list. What you type from there looks in it. A `/` by hand only counts at the start of the message, because that's where
/// a command stands, and a path such as /usr/bin isn't one.
export function typedAt(text: string, at: number, plus: number | null = null): Typed | null {
  const fits = (word: string) => !/[\n/]|^\s/.test(word) && word.length < 60
  if (plus !== null && at >= plus && fits(text.slice(plus, at)) && !/^[@#]/.test(text.slice(plus, at).trimStart())) return { kind: '/', from: plus, q: text.slice(plus, at), quoted: false, bare: true }
  const word = text.slice(1, at), command: Typed | null = at > 0 && text[0] === '/' && fits(word) ? { kind: '/', from: 0, q: word, quoted: false } : null
  const line = text.lastIndexOf('\n', at - 1) + 1, m = /(^|[\s([{<"'“‘«])@(?:"((?:[^"\\]|\\.)*)|([^\s"]*))$/.exec(text.slice(line, at))
  if (m) return { kind: '@', from: line + m.index + m[1].length, q: m[2] !== undefined ? outside(m[2]) : m[3], quoted: m[2] !== undefined }
  // A number or a word right behind `#`: an issue or a pull request. `# ` is a heading, and `a#b` is something else.
  const n = /(^|[\s([{"'“‘«])#(\d+|\p{L}[^\n#]{0,40})?$/u.exec(text.slice(line, at))
  return n ? { kind: '#', from: line + n.index + n[1].length, q: n[2] ?? '', quoted: false } : command
}
export { inside, mention, plain } from './mention-write.ts'
