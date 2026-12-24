import type { ReactNode } from 'react'

/// Colours for code. One small reader for all languages: comments, text, keywords, numbers, calls, types and keys.
/// It isn't a real parser, but it's right where it matters, works on half written code and costs almost nothing.

type Kind = 'c' | 's' | 'k' | 'n' | 'f' | 't' | 'p'
/// `keys`: which names are keys (YAML and TOML at the start of a line, JSON before a colon, CSS properties). `tags`: HTML.
/// `vars`: $names. `nocase`: keywords in any case. `types`: names with a capital are types.
type Lang = { line: string | null; block: [string, string] | null; multi: string; words: Set<string>; text?: boolean; keys?: 'conf' | 'json' | 'css'; tags?: boolean; vars?: boolean; nocase?: boolean; types?: boolean; md?: boolean }
const words = (s: string) => new Set(s.split(' '))
const C = '//', HASH = '#'
const ts = words('abstract as async await break case catch class const continue declare default delete do else enum export extends false finally for from function get if implements import in instanceof interface is keyof let namespace new null of private protected public readonly return satisfies set static super switch this throw true try type typeof undefined var void while with yield')
const rs = words('as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while')
const py = words('and as assert async await break class continue def del elif else except False finally for from global if import in is lambda None nonlocal not or pass raise return True try while with yield match case')
const go = words('break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var nil true false')
const cs = words('abstract as async await base bool break byte case catch char class const continue decimal default delegate do double else enum event explicit extern false final finally float for foreach func get goto if implements implicit import in int interface internal is lock long namespace new null object operator out override package params private protected public readonly record ref return sealed set short sizeof static string struct super switch this throw throws true try typeof uint ulong unsafe ushort using var virtual void volatile while include define template typename auto nullptr unsigned signed let val fun when by companion data')
const sql = words('add all alter and as asc begin between by cascade case check column commit constraint create default delete desc distinct drop else end exists foreign from group having if in index inner insert into is join key left like limit not null on or order outer primary references returning right rollback select set table then union unique update using values view when where with')
const sh = words('if then else elif fi for while do done case esac function in return export local set unset')
const css = words('important')
const rb = words('begin break case class def do else elsif end ensure false for if in module next nil not or redo require rescue retry return self super then true undef unless until when while yield')
const none = words('true false null yes no')
const ps = words('begin break catch class continue data default do dynamicparam else elseif end enum exit filter finally for foreach function if in param process return switch throw trap try until using while -eq -ne -gt -ge -lt -le -like -notlike -match -notmatch -and -or -not -is -isnot -contains -in -notin $true $false $null')
/// Built-in types that start with a small letter.
const builtin = words('string number boolean any unknown never object bigint symbol i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 bool char str int float double long short byte void')
const js: Lang = { line: C, block: ['/*', '*/'], multi: '`', words: ts, types: true }, c: Lang = { ...js, multi: '', words: cs }
const langs: Record<string, Lang> = {
  js, rs: { ...js, multi: '"', words: rs }, go: { ...js, words: go }, c,
  py: { line: HASH, block: null, multi: '"""', words: py, types: true }, rb: { line: HASH, block: null, multi: '', words: rb, types: true },
  sql: { line: '--', block: ['/*', '*/'], multi: '', words: sql, nocase: true }, sh: { line: HASH, block: null, multi: '', words: sh, vars: true },
  ps: { line: HASH, block: ['<#', '#>'], multi: '', words: ps, vars: true, nocase: true },
  css: { line: null, block: ['/*', '*/'], multi: '', words: css, keys: 'css' }, html: { line: null, block: ['<!--', '-->'], multi: '', words: none, tags: true },
  conf: { line: HASH, block: null, multi: '', words: none, keys: 'conf' }, json: { line: C, block: null, multi: '', words: none, keys: 'json' },
  md: { line: null, block: null, multi: '', words: words(''), md: true },
  text: { line: null, block: null, multi: '', words: words(''), text: true },
}
const also: Record<string, string> = {
  ts: 'js', tsx: 'js', jsx: 'js', mjs: 'js', cjs: 'js', mts: 'js', javascript: 'js', typescript: 'js', vue: 'js', svelte: 'js', rust: 'rs', python: 'py', ruby: 'rb', golang: 'go',
  h: 'c', cpp: 'c', cc: 'c', hpp: 'c', cs: 'c', java: 'c', kt: 'c', swift: 'c', dart: 'c', php: 'c', scala: 'c', lua: 'c', bash: 'sh', shell: 'sh', zsh: 'sh', ps1: 'ps', psm1: 'ps', powershell: 'ps', pwsh: 'ps', console: 'sh',
  scss: 'css', less: 'css', xml: 'html', svg: 'html', htm: 'html', yml: 'conf', yaml: 'conf', toml: 'conf', ini: 'conf', dockerfile: 'conf', gitignore: 'conf', env: 'conf', jsonc: 'json', diff: 'text', markdown: 'md', mdx: 'md', txt: 'text',
}
export const langOf = (name: string): Lang => { const x = name.slice(Math.max(name.lastIndexOf('.'), name.lastIndexOf('/')) + 1).toLowerCase(); return langs[also[x] ?? x] ?? langs.text }

// Every pattern here is sticky and reads forward once from where it is set, so a line costs about its length, however hostile.
const WORD = /[A-Za-z_$][\w$]*/y, NUM = /\d[\w.]*/y, SPACE = /[^\w$"'`/#<*-]+/y, TAG = /<\/?([A-Za-z][\w:.-]*)/y, VAR = /\$(?:\{[^}]{0,200}\}|[\w:]+|[?$!#@*])/y
const HASH_SPACE = /[^\w$"'`#]+/y
const COLON = /\s*:/y, CMD = /-[A-Za-z]\w*/y
const at = (r: RegExp, s: string, i: number) => { r.lastIndex = i; return r.exec(s) }
/// Lines longer than this aren't coloured: minified files and data, where colour helps nobody.
export const LONG = 5000
/// Where the next line starts inside of, after a line too long to colour. A guess that reads the line once.
function after(s: string, l: Lang, inside: Inside): Inside {
  if (l.md) { const f = /^\s*(`{3,}|~{3,})/.exec(s); return inside ? (f && f[1][0] === inside[0] && f[1].length >= inside.length ? '' : inside) : f ? f[1] : '' }
  if (inside) return s.includes(inside) ? '' : inside
  return l.block && s.lastIndexOf(l.block[0]) > s.lastIndexOf(l.block[1]) ? l.block[1] : ''
}
/// What a line starts inside of: '' is plain code, otherwise the sign that ends it.
export type Inside = string
/// Colours one line. Gives from, to, kind for each piece, and where the next line starts inside of.
export function line(s: string, l: Lang, inside: Inside): [(number | Kind)[], Inside] {
  const out: (number | Kind)[] = []
  if (l.text) return [out, '']
  if (s.length > LONG) return [out, after(s, l, inside)]
  if (l.md) return mdLine(s, inside)
  // `apos`: an apostrophe found no partner up to the end, so later ones won't either. `opens`: a CSS line that opens a block.
  // Without block comments, these languages can skip /, <, * and - as ordinary punctuation.
  const space = l.line === HASH && !l.block ? HASH_SPACE : SPACE
  let i = 0, apos = false, opens: boolean | undefined, brace = -1
  if (inside) {
    const e = s.indexOf(inside), kind: Kind = l.block && inside === l.block[1] ? 'c' : 's'
    if (e < 0) return [s ? [0, s.length, kind] : out, inside]
    i = e + inside.length; out.push(0, i, kind); inside = ''
  }
  if (l.keys === 'conf' && !inside) {
    // A key at the start of a line: `name:` in YAML, `name =` in TOML. A [section] of TOML.
    const m = /^(\s*(?:-\s+)?)([A-Za-z_][\w.-]*|"[^"]*"|'[^']*')(?=\s*(?::(?:\s|$)|=))/.exec(s), t = /^\s*\[\[?[^\]]+\]\]?\s*(#.*)?$/.exec(s)
    if (t) { const e = t[1] ? s.indexOf(t[1]) : s.length; out.push(0, e, 'k'); if (t[1]) out.push(e, s.length, 'c'); return [out, ''] }
    if (m) { i = m[1].length + m[2].length; out.push(m[1].length, i, 'p') }
  }
  while (i < s.length) {
    const ch = s[i]
    // Skip a single separator without trying each token pattern. SPACE handles longer runs.
    if (ch === ' ' || ch === '\t') {
      i += s[i + 1] === ch ? at(space, s, i)![0].length : 1
      continue
    }
    if (l.tags && ch === '<') {
      const t = at(TAG, s, i)
      if (t) { const a = i + t[0].length - t[1].length; out.push(a, (i = a + t[1].length), 'k'); continue }
    }
    // Reuse the next closing brace. Repeated unfinished shell variables otherwise
    // make the pattern search the next 200 characters at every dollar sign.
    const braced = l.vars && ch === '$' && s[i + 1] === '{'
    if (braced && brace < i) {
      brace = s.indexOf('}', i + 2)
      if (brace < 0) brace = Infinity
    }
    if (l.vars && ch === '$' && (!braced || brace <= i + 202)) {
      const v = at(VAR, s, i), w = v?.[0].toLowerCase()
      if (v && !(l.nocase && l.words.has(w!))) { out.push(i, (i += v[0].length), 'p'); continue }
    }
    if (l.line && s.startsWith(l.line, i) && (ch !== '#' || !i || /\s/.test(s[i - 1]))) { out.push(i, s.length, 'c'); break }
    if (l.block && s.startsWith(l.block[0], i)) {
      const e = s.indexOf(l.block[1], i + l.block[0].length)
      if (e < 0) { out.push(i, s.length, 'c'); return [out, l.block[1]] }
      out.push(i, (i = e + l.block[1].length), 'c'); continue
    }
    if (ch === "'" && apos) { i++; continue }
    if (ch === '"' || ch === "'" || ch === '`') {
      const q = l.multi && s.startsWith(l.multi, i) ? l.multi : ch
      let e = i + q.length
      while (e < s.length && !s.startsWith(q, e)) e += s[e] === '\\' ? 2 : 1
      if (e >= s.length) {
        if (q === l.multi) { out.push(i, s.length, 's'); return [out, q] }
        // An apostrophe in plain words, or a lifetime in Rust, isn't text.
        if (ch === "'") { apos = true; i++; continue }
        e = s.length
      }
      const to = Math.min(s.length, e + q.length)
      out.push(i, (i = to), l.keys === 'json' && at(COLON, s, to) ? 'p' : 's'); continue
    }
    WORD.lastIndex = NUM.lastIndex = space.lastIndex = i
    let m = WORD.exec(s)
    if (m) {
      const w = m[0], e = i + w.length
      const dash = l === langs.ps && s[i - 1] === '-' ? 1 : 0, key = (dash ? '-' : '') + (l.nocase ? w.toLowerCase() : w)
      // A command of PowerShell: Verb-Noun.
      const cmd = l === langs.ps && !dash ? at(CMD, s, e) : null
      if (cmd) { out.push(i, (i = e + cmd[0].length), 'f'); continue }
      if (l.words.has(key) && s[i - 1] !== '.') out.push(i - dash, e, 'k')
      else if (s[e] === '(') out.push(i, e, 'f')
      else if ((l.keys === 'css' && at(COLON, s, e) && !(opens ??= s.trimEnd().endsWith('{'))) || (l.tags && s[e] === '=')) out.push(i, e, 'p')
      else if (l.types && (builtin.has(w) || (/^[A-Z][a-z0-9]/.test(w) && /[a-z]/.test(w)))) out.push(i, e, 't')
      i = e; continue
    }
    m = NUM.exec(s)
    if (m) { out.push(i, (i += m[0].length), 'n'); continue }
    i += space.exec(s)?.[0].length ?? 1
  }
  return [out, inside]
}
/// Markdown: headings, lists and quotes, `code`, and whole blocks of code. `inside` is the fence of an open block.
function mdLine(s: string, inside: Inside): [(number | Kind)[], Inside] {
  const out: (number | Kind)[] = [], fence = /^\s*(`{3,}|~{3,})/.exec(s)
  if (inside) { if (fence && fence[1][0] === inside[0] && fence[1].length >= inside.length) return [[0, s.length, 'c'], '']; return [s ? [0, s.length, 's'] : out, inside] }
  if (fence) return [[0, s.length, 'c'], fence[1]]
  if (/^\s{0,3}#{1,6}(\s|$)/.test(s)) return [[0, s.length, 'k'], '']
  const lead = /^(\s*)([-*+]|\d+[.)]|>)\s/.exec(s)
  if (lead) out.push(lead[1].length, lead[1].length + lead[2].length, 'k')
  // `code` and [links](to), read forward once. `close` is the next ], and `to` the ) of the link it would end, so a run of [ reads them once.
  let i = 0, close = -1, to = -1, stop = -1
  while (i < s.length) {
    const ch = s[i]
    if (ch === '`') {
      let k = i
      while (s[k] === '`') k++
      const j = s.indexOf('`', k)
      if (j < 0) { i = k; continue }
      let m = j
      while (s[m] === '`') m++
      const n = Math.min(k - i, m - j)
      out.push(k - n, j + n, 's'); i = j + n; continue
    }
    if (ch === '[') {
      if (close < i) {
        close = s.indexOf(']', i + 1); to = -1
        if (close < 0) break
        // The (to) part ends at the first ) or space; `stop` remembers it, so links that overlap don't read it again.
        if (s[close + 1] === '(') { if (stop < close + 2) { stop = close + 2; while (stop < s.length && s[stop] !== ')' && !/\s/.test(s[stop])) stop++ } if (s[stop] === ')') to = stop }
      }
      if (to >= 0) { out.push(close + 2, to, 'f'); i = to + 1; continue }
    }
    i++
  }
  return [out, '']
}
export function paint(s: string, c: (number | Kind)[]): ReactNode {
  if (!c.length) return s
  const o: ReactNode[] = []
  let p = 0
  for (let i = 0; i < c.length; i += 3) {
    const a = c[i] as number, b = c[i + 1] as number
    if (a > p) o.push(s.slice(p, a))
    o.push(<span key={i} className={'h-' + c[i + 2]}>{s.slice(a, b)}</span>); p = b
  }
  if (p < s.length) o.push(s.slice(p))
  return o
}
export function code(text: string, name: string): ReactNode {
  const l = langOf(name)
  let inside = ''
  if (l.text) return text
  return text.split('\n').map((s, i) => { const r = line(s, l, inside); inside = r[1]; return <span key={i}>{i ? '\n' : ''}{paint(s, r[0])}</span> })
}
/// Colours lines that are drawn one by one, such as the lines of a block in an answer. Each keeps where the last one ended.
/// `was`: what this gave for the same block before. The lines at its begin that are still the same objects aren't coloured again.
export type Painted = { name: string; lines: { text: string }[]; nodes: ReactNode[]; ends: Inside[] }
export function lines(all: { text: string }[], name: string, was?: Painted | null): Painted {
  const l = langOf(name)
  let n = was?.name === name ? Math.min(was.lines.length, all.length) : 0
  while (n && was!.lines[n - 1] !== all[n - 1]) n--
  const nodes = was?.nodes.slice(0, n) ?? [], ends = was?.ends.slice(0, n) ?? []
  for (let i = n; i < all.length; i++) { const s = all[i].text, r = line(s, l, ends[i - 1] ?? ''); ends.push(r[1]); nodes.push(l.text ? s : paint(s, r[0])) }
  return { name, lines: all, nodes, ends }
}
