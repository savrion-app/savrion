/// `@` and `/` in the message you are writing: where they begin, and how the name of a file stands in the message. Only text
/// in, text out.

/// What is being typed behind a sign, up to the cursor.
export type Typed = { kind: '@' | '/' | '#'; from: number; q: string; /** The name stands between quotes: `@"`. */ quoted: boolean; /** Opened with the plus button, so there is no sign in the text. */ bare?: true }
/// Where it ends: at the cursor.
export const endOf = (t: Typed) => t.from + (t.bare ? 0 : 1) + t.q.length

const code = (c: string) => [...Array(c.length).keys()].map((i) => '\\u' + c.charCodeAt(i).toString(16).padStart(4, '0')).join('')
/// What can't be seen, what turns the order of the text around, and signs that only look like a quote, a slash or an at sign.
const ODD = /[\p{C}\u034F\u115F\u1160\u17B4\u17B5\u180B-\u180F\u2800\u3164\uFE00-\uFE0F\uFFA0\u{E0100}-\u{E01EF}]|(?! )\p{Z}|[<>\u201C-\u201F\u2033\u2036\u02BA\u02DD\u301D-\u301F\uFF02\u2044\u2215\u2216\u29F5\u29F8\u29F9\uFF0F\uFF3C\uFF20\uFE6B]/gu
/// Nothing in these can be taken for the end of the name or for something else.
const PLAIN = /^[\w./+\-=~,%[\]()@!&$^]*[\w/\])]$/
/// The path as it stands in the message. One with a space or a sign that could be misread goes between quotes, written as JSON
/// does, so that it always stays one name, whatever somebody called the file. Codex reads `[$name` as something of its own.
export const inside = (path: string) => path.replace(/["\\]/g, '\\$&').replace(ODD, code).replace(/\[\$/g, '[\\u0024')
export const plain = (path: string) => PLAIN.test(path) && !path.includes('[$')
export const mention = (path: string) => (plain(path) ? '@' + path : `@"${inside(path)}"`)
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
