/// What a block of code in an answer is: the file it comes from when the answer says so, whether it is a change with + and −
/// lines, and the number of each line. Only from what the agent wrote; nothing is guessed from the code itself.

export type CodeLine = { text: string; n: number | null; k: '' | 'add' | 'del' | 'hunk' | 'note' | 'file' }
export type Shape = {
  /// The file, without a line. `line`: where it starts in that file, when the name said so (`a.ts:12`, `a.ts#L12`).
  name: string | null; line: number | null
  /// What colours it: the language word of the block, or the name of the file.
  lang: string; diff: boolean; numbered: boolean; lines: CodeLine[]
  /// What Copy gives: a change as written, otherwise the code without a first line that only named the file.
  copy: string; added: number; removed: number
  /// A change of several files names each in a line of its own.
  files?: number
}

const EXT = /\.[A-Za-z][A-Za-z0-9]{0,7}$/
/// A file name, with folders and maybe a line: `src/a.ts`, `a.ts:12`, `src\b.py#L3-L9`. Never a command or a sentence.
const PATH = /^(?:\.{0,2}[\\/])?(?:[\w@.+-]+[\\/])*[\w@+-][\w@.+-]*\.[A-Za-z][A-Za-z0-9]{0,7}(?::\d+(?:[-:]\d+)?|#L\d+(?:-L?\d+)?)?$/
const LINE = /(?::(\d+)(?:[-:]\d+)?|#L(\d+)(?:-L?\d+)?)$/
/// Languages whose blocks are commands or what a program said: numbers would only be in the way there.
const BARE = new Set(['', 'sh', 'bash', 'shell', 'zsh', 'console', 'ps', 'ps1', 'powershell', 'pwsh', 'cmd', 'bat', 'text', 'txt', 'output', 'log', 'plaintext', 'terminal'])
/// Words that only are a language, also with a dot such as `.env`: never taken for a file.
const isPath = (s: string) => PATH.test(s) && (/[\\/]/.test(s) || EXT.test(s.replace(LINE, '')))

const split = (s: string) => { const m = LINE.exec(s); return { name: s.replace(LINE, '').replace(/\\/g, '/').replace(/^\.\//, ''), line: m ? +(m[1] ?? m[2]) : null } }
const titled = /\b(?:title|file|filename|name|path)=(?:"([^"]+)"|'([^']+)'|(\S+))/

/// The words after the three marks: ```ts title="a.ts"```, ```ts:src/a.ts```, ```src/a.ts```, ```ts diff```.
function info(s: string): { lang: string; name: string | null; diff: boolean } {
  const t = titled.exec(s), words = s.replace(titled, ' ').trim().split(/\s+/).filter(Boolean)
  let name = t ? (t[1] ?? t[2] ?? t[3]) : null, lang = (words[0] ?? '').toLowerCase(), diff = false
  const colon = /^([\w+#-]+):(.+)$/.exec(words[0] ?? '')
  if (colon && isPath(colon[2])) { lang = colon[1].toLowerCase(); name ??= colon[2] }
  else if (words[0] && isPath(words[0]) && /[\\/.]/.test(words[0].slice(1))) { name ??= words[0]; lang = '' }
  for (const w of words.slice(1)) { if (/^(diff|patch)$/i.test(w)) diff = true; else if (!name && isPath(w)) name = w }
  if (lang === 'diff' || lang === 'patch') { diff = true; lang = '' }
  return { lang, name, diff }
}

/// A first line that only names the file, as `// src/a.ts`, `# scripts/seed.py` or `<!-- index.html -->`.
const FIRST = /^\s*(?:\/\/|#|--|;|\/\*|<!--)\s*(?:file(?:name)?:\s*)?(\S+?)\s*(?:\*\/|-->)?\s*$/
const HUNK = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@ ?(.*)$/
const HEAD = /^(?:diff --git |index [0-9a-f]+\.\.|(?:new|deleted) file mode |similarity index |rename (?:from|to) |old mode |new mode )/
/// A block without a language that still is a change: it has a part like `@@ -12,5 +12,6 @@`, or `---` and `+++` names.
const looksLikeDiff = (text: string) => /^@@ -\d+(?:,\d+)? \+\d+(?:,\d+)? @@/m.test(text) || /^--- \S.*\n\+\+\+ \S/m.test(text)

/// A chat draws only what can be seen, so a block is read again when it scrolls back into sight. The last ones are kept.
const kept = new Map<string, Shape>()
export function shape(text: string, infoString: string): Shape {
  const key = infoString + '\n' + text, had = kept.get(key)
  if (had) return had
  const s = read(text, infoString)
  if (kept.size > 300) kept.delete(kept.keys().next().value!)
  kept.set(key, s)
  return s
}
/// The same block with more written behind it, as while an answer arrives. The lines that were whole stay the same objects, so what
/// was coloured and drawn for them stays too. Null: `shape` has to read all of it.
export function longer(was: Shape, old: string, text: string, infoString: string): Shape | null {
  const at = old.lastIndexOf('\n'), i = info(infoString)
  // Before the second line begins, the first can still become a name.
  if (was.diff || at < 0 || !text.startsWith(old) || (!i.lang && looksLikeDiff(text.slice(at && old.lastIndexOf('\n', at - 1) + 1)))) return null
  const lines = was.lines.slice(0, -1), start = was.lines[0].n!
  for (const t of text.slice(at + 1).split('\n')) lines.push({ text: t, n: start + lines.length, k: '' })
  return { ...was, lines, numbered: was.name ? was.line !== null : !BARE.has(i.lang) && lines.length >= 3, copy: was.name && !i.name ? text.slice(text.indexOf('\n') + 1) : text }
}
function read(text: string, infoString: string): Shape {
  const i = info(infoString), raw = text.split('\n')
  if (i.diff || (!i.lang && looksLikeDiff(text))) return change(raw, i, text)
  let name = i.name, from = 0
  // A name in the first line goes to the top of the block, and isn't drawn twice.
  if (!name && raw.length > 1) { const m = FIRST.exec(raw[0]); if (m && isPath(m[1]) && EXT.test(m[1].replace(LINE, ''))) { name = m[1]; from = 1 } }
  const at = name ? split(name) : null, start = at?.line ?? 1, shown = raw.slice(from)
  // Numbers of a file only when the agent said where the block starts. Without a file they count the block itself.
  const numbered = at ? at.line !== null : !BARE.has(i.lang) && shown.length >= 3
  return { name: at?.name ?? null, line: at?.line ?? null, lang: i.lang || at?.name || '', diff: false, numbered, lines: shown.map((t, n) => ({ text: t, n: start + n, k: '' })), copy: from ? shown.join('\n') : text, added: 0, removed: 0 }
}

function change(raw: string[], i: { lang: string; name: string | null }, text: string): Shape {
  const out: CodeLine[] = [], files: [number, string][] = []
  // `lo`, `ln`: lines of the part still to come on each side, from its @@ line. Once both are 0, `---` and `+++` name the next file.
  let old = 0, now = 0, lo = 0, ln = 0, parts = 0, was: string | null = null, added = 0, removed = 0, fresh = true
  for (let n = 0; n < raw.length; n++) {
    const s = raw[n], h = HUNK.exec(s), inside = lo > 0 || ln > 0
    // Lines of a part start with a space, + , − or \, so Git's own lines are never code. Every file of a change starts with them.
    if (HEAD.test(s)) continue
    // The names of both sides: the new one, or the old one when the file went away.
    if (s.startsWith('--- ') && raw[n + 1]?.startsWith('+++ ') && (!inside || HUNK.test(raw[n + 2] ?? ''))) { was = s.slice(4).replace(/^a\//, '').replace(/\t.*$/, ''); continue }
    if (s.startsWith('+++ ') && was !== null) { const b = s.slice(4).replace(/^b\//, '').replace(/\t.*$/, ''); files.push([out.length, b === '/dev/null' ? was : b]); was = null; fresh = true; lo = ln = 0; continue }
    if (h) { old = +h[1]; now = +h[3]; lo = +(h[2] ?? 1); ln = +(h[4] ?? 1); if (out.length && !fresh) out.push({ text: h[5], n: null, k: 'hunk' }); fresh = false; parts++; continue }
    const c = s[0], body = s.slice(1), n2 = parts > 0
    if (c === '+') { out.push({ text: body, n: n2 ? now++ : null, k: 'add' }); added++; ln-- }
    else if (c === '-') { out.push({ text: body, n: n2 ? old++ : null, k: 'del' }); removed++; lo-- }
    else if (c === '\\') out.push({ text: s, n: null, k: 'note' })
    else { out.push({ text: c === ' ' ? body : s, n: n2 ? now++ : null, k: '' }); if (n2) old++; lo--; ln-- }
  }
  // An empty last line is the end of the text, not a line of the change.
  if (out.length && !out.at(-1)!.text && !out.at(-1)!.k) out.pop()
  // Several files: each gets a line with its name, and the block has no name of its own.
  if (files.length > 1) for (const [at, f] of files.toReversed()) out.splice(at, 0, { text: f, n: null, k: 'file' })
  const name = i.name ?? (files.length === 1 ? files[0][1] : null), at = name && name !== '/dev/null' ? split(name) : null
  return { name: at?.name ?? null, line: null, lang: i.lang || at?.name || files[0]?.[1] || '', diff: true, numbered: parts > 0, lines: out, copy: text, added, removed, files: files.length }
}
