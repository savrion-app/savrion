// What an answer turns into: paths, formulas, crossed out words and lines in a table. Without a browser.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { createServer } from 'vite'

const keep = new Map()
Object.assign(globalThis, {
  localStorage: { getItem: (k) => keep.get(k) ?? null, setItem: (k, v) => keep.set(k, v), removeItem: (k) => keep.delete(k), clear: () => keep.clear() },
  location: { search: '?full&still' }, document: { hidden: true, documentElement: { dataset: {}, style: { setProperty() {}, getPropertyValue: () => '' }, toggleAttribute() {} }, body: {} }, window: globalThis, innerWidth: 1440, innerHeight: 900,
  getComputedStyle: () => ({ fontSize: '13px' }), matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame: (f) => setTimeout(f),
})
const vite = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
const load = (f) => vite.ssrLoadModule('/src/' + f)
test.after(() => vite.close())
const md = await load('md.tsx'); await md.mdReady
const html = (text) => renderToStaticMarkup(createElement(md.Markdown, { text }))
const formulas = (text) => [...html(text).matchAll(/data-tex="([^"]*)"/g)].map((m) => m[1].replace(/&#x27;/g, "'").replace(/&amp;/g, '&').replace(/&lt;/g, '<'))

test('only two tildes cross words out', () => {
  assert.doesNotMatch(html('It takes 3~5 minutes, 7~9 hours at most'), /<del/)
  assert.match(html('It takes 3~5 minutes, 7~9 hours at most'), /3~5 minutes, 7~9 hours/)
  assert.match(html('~~gone~~ stays'), /<del>gone<\/del>/)
})
test('<br> is a new line, and other HTML stays text', () => {
  assert.match(html('| a |\n|---|\n| one<br>two<br/>three<BR />four |'), /one<br\/>two<br\/>three<br\/>four/)
  assert.match(html('| a |\n|---|\n| <b>x</b><br onclick=1> |'), /&lt;b&gt;x&lt;\/b&gt;&lt;br onclick=1&gt;/)
})
test('money, variables and code are no formulas', () => {
  for (const t of ['It costs $5 and $10', 'From $5 to $10, or US$3', 'Between $1,000 and $2,000 a month', 'Set $HOME and $PATH first', 'Use `$x$` here', 'A price of 5$ and 6$ there', '$100/month vs $80/month', 'echo $A$B', 'Pay \\$5 or \\$6', '```sh\necho $x $y $\n```']) assert.deepEqual(formulas(t), [], t)
})
test('formulas are found in every way agents write them', () => {
  assert.deepEqual(formulas('So $x^2 + y^2 = z^2$ holds'), ['x^2 + y^2 = z^2'])
  assert.deepEqual(formulas('So \\(a_1 < b\\) and $n$'), ['a_1 < b', 'n'])
  assert.deepEqual(formulas('Then\n\n$$\n\\frac{a}{b}\n$$\n\nand\n\n\\[\nE = mc^2\n\\]\n\nend'), ['\\frac{a}{b}', 'E = mc^2'])
  assert.deepEqual(formulas('$a*b*c$ and _x_'), ['a*b*c'])
  assert.deepEqual(formulas('- in a list $\\alpha$'), ['\\alpha'])
  // While it's still being written it stays as it is.
  assert.deepEqual(formulas('Then $$\\frac{a}'), [])
})
test('a formula that has not been drawn shows as it was written', () => assert.match(html('So $x^2$ holds'), /<code>\$x\^2\$<\/code>/))

test('paths of Windows are links, commands are not', async () => {
  const { named, fileIn } = await load('path.ts'), own = { id: 't1', folder: 'C:\\Work\\My app' }, copy = { id: 't1', folder: null }
  for (const [text, to] of [['src/a.ts', 'src/a.ts'], ['a.tsx:41', 'a.tsx:41'], ['src\\b.ts', 'src/b.ts'], ['.\\src\\b.ts:3:9', 'src/b.ts:3'], ['b.cs(12,5)', 'b.cs:12'], ['C:\\Work\\My app\\src\\a.ts', 'src/a.ts'], ['c:/work/my app/src/a.ts:7', 'src/a.ts:7'],
    ['src/My page.tsx', 'src/My page.tsx'], ['My notes.md', 'My notes.md'], ['app/[id]/(group)/page.tsx', 'app/[id]/(group)/page.tsx'], ['café/één.ts', 'café/één.ts'], ['src/a.ts#L19-L25', 'src/a.ts:19'], ['src/a.ts:19-25', 'src/a.ts:19']]) assert.equal(named(text, own), to, text)
  for (const text of ['C:\\Windows\\win.ini', 'C:\\Work\\My app2\\a.ts', '..\\x.ts', 'node src/a.js', 'npm run build.js', 'tool.sh src/a.ts', 'Get-Content a.ts; b.ts', '\\\\server\\share\\a.ts', '/etc/x.conf', '$x/a.ts', 'a b', 'x ', 'https://a.b/c.ts', 'git add -A a.ts']) assert.equal(named(text, own), null, text)
  assert.equal(named('D:\\Savrion\\copies\\t1\\src\\a.ts', copy), 'src/a.ts')
  assert.equal(named('D:\\Savrion\\copies\\t2\\src\\a.ts', copy), null)
  assert.equal(named('C:\\a\\b.ts', null), null)
  assert.deepEqual(fileIn('src\\a.ts(3,1)', 't1', null), { path: 'src/a.ts', line: 3 }); assert.equal(fileIn('a.ts', 't1', null), null)
})
test('an answer shows them as links only between code marks', () => {
  md.opens.file = () => {}; md.opens.at = () => ({ id: 't', folder: 'C:\\a' })
  assert.match(html('See `C:\\a\\src\\b.ts:4`'), /data-file="src\/b.ts:4"[^>]*>C:\\a\\src\\b.ts:4</)
  assert.match(html('See [b](/C:/a/src/b%20c.ts)'), /data-file="src\/b c.ts"/)
  assert.doesNotMatch(html('See C:\\a\\src\\b.ts'), /data-file/)
  md.opens.file = null
})

test('a table for Excel: cells, and nothing an agent wrote runs as a formula', async () => {
  const { forExcel, forChat } = await load('table.ts')
  const rows = [['Name', 'Amount'], ['<b>', '1,200'], ['=HYPERLINK("http://x")', '-5'], ['007', '3-4']], x = forExcel(rows, [null, 'right'])
  assert.match(x.html, /<th>Name<\/th><th style="text-align:right">Amount/); assert.match(x.html, /&lt;b&gt;/)
  assert.match(x.html, /<td style="mso-number-format:'\\@'">=HYPERLINK/); assert.match(x.html, /mso-number-format:'\\@'">007/); assert.match(x.html, /mso-number-format:'\\@';text-align:right">3-4/)
  assert.match(x.html, /<td style="text-align:right">-5/)
  assert.deepEqual(x.text.split('\n').map((r) => r.split('\t')[1]), ['Amount', '1,200', '-5', '3-4']); assert.match(x.text, /^ =HYPERLINK/m)
  // For a chat app every row is as wide, also with signs that take two places.
  assert.equal(forChat([['Name', 'n'], ['日本', '1'], ['x', '20']], [null, 'right']), '```\nName   n\n----  --\n日本   1\nx     20\n```')
})
test('earlier versions of a message', async () => {
  const u = await load('undo.ts')
  u.wrote('a', '', 'one', true); u.wrote('a', 'one', 'one and a much longer piece of text', true)
  assert.equal(u.other('b', 'x', true), null)
  u.settle('a')
  const long = 'one and a much longer piece of text'
  assert.equal(u.other('a', long, true), 'one'); assert.equal(u.other('a', 'one', true), ''); assert.equal(u.other('a', '', true), null)
  assert.equal(u.other('a', '', false), 'one'); assert.equal(u.other('a', 'one', false), long)
  u.sent('a'); assert.equal(u.other('a', '', true), null)
})
