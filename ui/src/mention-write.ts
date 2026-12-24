/// How the name of a file is written in a message. Only read when there is one to write; mention.ts still gives it on.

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
