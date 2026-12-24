// What a stranger can write in a chart or a visual to hold the app up: every pattern of these files gets the text that is worst for it.
// Nothing here may take 50 ms, because it is read each time its chat opens and with every word that arrives. Without a browser.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createServer } from 'vite'

const vite = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
test.after(() => vite.close())
const k = await vite.ssrLoadModule('/src/drawnkind.ts'), c = await vite.ssrLoadModule('/src/chartdata.ts'), v = await vite.ssrLoadModule('/src/visual.ts')
const MOST = 50, N = 200_000
const quick = (what, f) => { let best = Infinity; for (let i = 0; i < 3 && best >= MOST; i++) { const t = performance.now(); f(); best = Math.min(best, performance.now() - t) } assert.ok(best < MOST, `${what}: ${best.toFixed(0)} ms`) }

const s = ' '.repeat(N), many = (t) => t.repeat(Math.ceil(N / t.length))
const texts = {
  // Few enough that the old pattern gives an answer at all: its time doubled with each one.
  'comments, then a page': '<!--a-->'.repeat(22) + '<p>', 'thousands of comments': many('<!--a-->') + '<p>', 'comments that don’t close': many('<!--'), 'comments and spaces': many('<!-- -->\n ') + 'x',
  'a drawing that doesn’t close': many('<svg '), 'doctypes': many('<!doctype svg '), 'the first line of XML': many('<?xml '), 'titles': many('<title'), 'titles with a >': many('<title>a>'), 'a title and spaces': `<title>${s}`,
  'spaces': s, 'spaces and a word': s + 'x', 'spaces after a width': `<svg width=${s}x>`, 'widths': `<svg ${many(' width=')}>`, 'digits': `<svg width="${many('1')}x">`, 'dots': `<svg width="${many('1.')}x" height="${many('.')}">`,
  'a viewBox of spaces': `<svg viewBox="${s}">`, 'a viewBox of digits': `<svg viewBox="${many('1 ')}">`, 'viewBoxes': `<svg ${many(' viewBox="1')}>`, 'names without a value': `<svg ${many('a ')}>`, 'signs': `<svg ${many('=')}>`, 'quotes': `<svg ${many('"')}>`,
  'a chart without its title': '"title"' + s, 'a title with strokes': `{"title":"${many('\\"')}`, 'a type and spaces': `"type"${s}:${s}"`, 'types': many('"type":"a'), 'a long type': `"type":"${many('a')}`,
  'ticks': many('`'), 'ticks behind each other': '```\n' + many('``` '), 'ticks and spaces': '```\n```' + s + 'x', 'lines': many('\n'),
  'a colour and spaces': `<p color=${s}1`, 'colours': many('color='), 'a colour of ours and spaces': `var(--text)--text${s}`, 'brackets': many('rgb'), 'names with a stripe': many('stroke-color '),
}
test('which block it is, its title and its height', () => {
  for (const [name, t] of Object.entries(texts)) {
    quick(`isSvg: ${name}`, () => k.isSvg(t)); quick(`sizeOf: ${name}`, () => k.sizeOf(t)); quick(`widthOf: ${name}`, () => k.widthOf(t)); quick(`closed: ${name}`, () => k.closed(t)); quick(`closed, in a block: ${name}`, () => k.closed('```svg\n' + t))
    for (const kind of ['chart', 'visual']) { quick(`titleOf ${kind}: ${name}`, () => k.titleOf(kind, t)); quick(`room ${kind}: ${name}`, () => k.room(kind, t, kind)) }
    quick(`kindOf: ${name}`, () => k.kindOf(t)); quick(`kindOf visual: ${name}`, () => k.kindOf('visual' + t)); quick(`unsure: ${name}`, () => k.unsure(t, t)); quick(`tall: ${name}`, () => k.tall('<p>', t))
  }
})
/// As much of a document as counting needs. Each element: its id, its attributes, and what is in it.
const el = (attributes, children = []) => ({ attributes: Object.entries(attributes).map(([name, value]) => ({ name, value })), children })
const page = (...all) => { const ids = new Map(), see = (e) => { for (const a of e.attributes) if (a.name === 'id') ids.set(a.value, e); e.children.forEach(see) }; all.forEach(see); return { documentElement: el({}, all), getElementById: (id) => ids.get(id) ?? null } }
test('how much a visual draws is counted without breaking', () => {
  const chain = (n) => page(...Array.from({ length: n }, (_, i) => el({ id: `a${i}`, href: `#a${i + 1}` })), el({ id: `a${n}` }))
  for (const n of [2400, 40_000]) { let r; const d = chain(n); quick(`a chain of ${n}`, () => { r = v.tooMuch(d) }); assert.equal(r, true) }
  assert.equal(v.tooMuch(chain(100)), false)
  const bomb = (n) => page(el({ id: 'a0' }), ...Array.from({ length: n }, (_, i) => el({ id: `a${i + 1}` }, Array.from({ length: 10 }, () => el({ 'xlink:href': `#a${i}` })))))
  assert.equal(v.tooMuch(bomb(3)), false); assert.equal(v.tooMuch(bomb(8)), true)
  // Round in a circle, itself, somewhere that isn't there, and by a style.
  assert.equal(v.tooMuch(page(el({ id: 'a', href: '#b' }), el({ id: 'b', href: '#a' }), el({ id: 'c', href: '#c' }), el({ href: '#d' }), el({ fill: 'url(#a)', style: `mask: url( "#b") url('#c')` }), el({ title: '#a' }))), false)
  assert.equal(v.tooMuch(page(el({ id: 'a' }, Array.from({ length: 4000 }, () => el({})))) ), false); assert.equal(v.tooMuch(page(el({ id: 'a' }, Array.from({ length: 4000 }, () => el({}))), ...Array.from({ length: 5 }, () => el({ filter: 'url(#a)' })))), true)
})
test('the colours and the movement of a visual', () => { for (const [name, t] of Object.entries(texts)) { quick(`colours: ${name}`, () => v.ownColours(t, false)); quick(`moves: ${name}`, () => v.answersMouse(t)); quick(`picture: ${name}`, () => v.isPicture('data:image/png;base64,' + t)) } })
test('comments are counted before anything reads them', () => {
  for (const [name, t] of Object.entries(texts)) quick(`comments: ${name}`, () => v.tooManyComments(t))
  // Whatever a browser makes a comment of, and wherever it stands. Too many is refused, so counting one too many does no harm.
  const kinds = { 'plain': '<!--a-->', 'empty': '<!-->', 'with a >': '<!-- > -->', 'closed otherwise': '<!--a--!>', 'never closed': '<!--', 'a declaration': '<!a>', 'a doctype': '<!doctype html>', 'CDATA': '<![CDATA[a]]>', 'an instruction': '<?a>', 'an end without a name': '</ >', 'an end with a digit': '</1>', 'the last letters': '</' }
  for (const [name, one] of Object.entries(kinds)) for (const [where, a, b] of [['in front', '', '<p>x</p>'], ['behind a doctype', '<!doctype html>', '<p>x</p>'], ['in a style', '<style>', '</style>'], ['in a script', '<script>', '</script>'], ['in CDATA', '<svg><![CDATA[', ']]></svg>'], ['in a comment', '<!--', '-->']]) {
    assert.equal(v.tooManyComments(a + (one + ' ').repeat(2001) + b), true, `${name}, ${where}`); assert.equal(v.tooManyComments(a + (one + ' ').repeat(1990) + b), false, `${name}, ${where}: few enough`)
  }
  assert.equal(v.tooManyComments('<p>a</p><br/>a < b <'.repeat(12_000)), false, 'elements are no comments')
})
test('the data of a chart', () => {
  for (const [name, t] of Object.entries(texts)) for (const x of [{ type: 'bar', title: t, unit: t, labels: [t], values: [1] }, { type: 'line', labels: ['a'], series: [{ name: t, values: [1] }] }, { type: t, labels: ['a'], values: [1] }]) {
    const text = JSON.stringify(x); quick(`read: ${name}`, () => { const r = c.read(text); if (!('why' in r)) { c.inWords(r); c.asMarkdown(r); c.rows(r); c.onAxis(1, 1, r.unit) } })
  }
  // None of these is a word, and asking them for one breaks: too deep to write out, or nothing to write.
  for (const type of ['['.repeat(100_000) + ']'.repeat(100_000), '{"toString":1}', '["bar"]', '1', 'null']) assert.match(c.read(`{"type":${type},"labels":["a"],"values":[1]}`).why, /^This chart can’t be drawn: Savrion doesn’t know/)
})
test('they still say the same about what isn’t hostile', () => {
  for (const t of ['<svg>', ' \n<SVG width="1">', '<?xml version="1.0"?>\n<svg/>', '<?xml version="1.0"?><!DOCTYPE svg PUBLIC "a" "b">\n<!-- a > b -->\n<!----><svg\nid="a">', '<!-- a --><svg>']) assert.equal(k.isSvg(t), true, t)
  for (const t of ['', '<', '<sv', '<svgs>', '<p><svg>', '<!-- <svg> -->', '<!-- <svg>', '<!doctype html><svg>', 'a <svg>', '<!--a--><p>']) assert.equal(k.isSvg(t), false, t)
  for (const [t, w, h] of [[`<svg width='200' height='100'>`, 200, 100], ['<svg width=200 height=100>', 200, 100], ['<svg WIDTH = " 200px " height="100px"/>', 200, 100], ['<svg data-width="5" viewBox="0,0,200,100" width="200">', 200, 100], ['<svg width="50%" height="2em">', 300, 150], ['<svg width="1.2.3" height="100">', 300, 100], ['<svg height="100">', 300, 100], ['<svg viewBox="-1.5 -2e1 960 480">', 960, 480], ['<svg title="width=9 height=9" width="200" height="100">', 200, 100]]) assert.deepEqual(k.sizeOf(t), { w, h }, t)
  assert.equal(k.sizeOf('<svg width="200" height="100"'), null, 'not before the drawing says all of its first line')
  assert.equal(k.titleOf('visual', '<p>a</p><TITLE lang="en"> A\n map </TITLE>'), 'A map'); assert.equal(k.titleOf('visual', '<title>never ends'), 'Visual')
  // A page that begins with its doctype or a comment gets the height that the agent asked for.
  assert.equal(k.tall('<!doctype html><p>x', 'visual 420'), '420px'); assert.equal(k.tall('<!-- a --><p>x', 'visual 420'), '420px'); assert.equal(k.tall('<!-- a', 'visual 420'), '96px'); assert.equal(k.tall('<!doc', 'visual'), '96px')
  for (const [t, own] of [['<p style="color: red">', false], ['<p style="color:\n\'red">', false], ['<p color = "red">', false], ['<p style="color:var(--text)">', true], ['<p>x', true], ['<p style="background:#fff">', false], ['fill="none" stroke="currentColor"', true]]) assert.equal(v.ownColours(t, false), own, t)
})
