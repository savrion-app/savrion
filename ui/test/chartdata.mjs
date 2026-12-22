// The data of a chart in an answer: what is drawn, what falls back to code, and the numbers on the axis. Without a browser.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createServer } from 'vite'

const vite = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
test.after(() => vite.close())
const c = await vite.ssrLoadModule('/src/chartdata.ts'), k = await vite.ssrLoadModule('/src/drawnkind.ts')
const read = (x) => c.read(typeof x === 'string' ? x : JSON.stringify(x)), week = { type: 'bar', labels: ['Mon', 'Tue'], series: [{ name: 'A', values: [1, 2] }] }

test('the form that the guide describes', () => {
  assert.deepEqual(read({ ...week, title: ' Visits\na week ', unit: '$' }), { type: 'bar', title: 'Visits a week', unit: '$', labels: ['Mon', 'Tue'], series: [{ name: 'A', values: [1, 2] }] })
  assert.deepEqual(read({ type: 'line', labels: [2025, 2026], values: [1, null] }).series, [{ name: '', values: [1, null] }])
})
test('broken and unknown data says so in one sentence', () => {
  for (const x of ['', '{', '[]', 'null', '"x"', '{"type":"bar","labels":["a"],', { type: 'radar', labels: ['a'], values: [1] }, { type: 'bar' }, { type: 'bar', labels: [], series: [] }, { ...week, series: [{ values: [1] }] }, { ...week, series: [null] },
    { ...week, series: [{ values: ['1', 2] }] }, { ...week, series: [{ values: [null, null] }] }, '{"type":"bar","labels":["a"],"values":[1e999]}', { type: 'share', labels: ['a', 'b'], values: [1, -1] }, { type: 'share', labels: ['a'], values: [0] },
    { type: 'line', labels: Array(2001).fill('a'), values: Array(2001).fill(1) }, 'x'.repeat(300_001)]) {
    const r = read(x); assert.match(r.why ?? '', /^This chart can’t be drawn: [^.]+, so here is its code\.$/, JSON.stringify(x).slice(0, 80))
  }
})
test('round numbers on the axis, and bars begin at 0', () => {
  assert.deepEqual(c.steps(3, 97, true), [0, 20, 40, 60, 80, 100])
  assert.deepEqual(c.steps(1000, 1010, false), [1000, 1002, 1004, 1006, 1008, 1010])
  assert.deepEqual(c.steps(0, 402, true), [0, 100, 200, 300, 400, 500])
  for (const [a, b, z] of [[0, 0, true], [7, 7, false], [-7, -7, true], [0.1, 0.3, false], [1e20, 9e20, true], [-1e-9, 1e-9, false], [5, 5, true]]) {
    const s = c.steps(a, b, z); assert.ok(s.length >= 2 && s.length <= 8 && s.every(Number.isFinite) && s[0] <= a && s.at(-1) >= b, `${a} ${b}: ${s}`)
  }
})
test('small parts go together, and shares count to the whole', () => {
  const p = c.parts(read({ type: 'share', labels: [...'abcdefghij'], values: [50, 1, 9, 8, 7, 6, 5, 4, 3, 2] }))
  assert.equal(p.length, 8); assert.equal(p.at(-1).name, 'Other (3)'); assert.equal(p.at(-1).v, 6); assert.ok(Math.abs(p.reduce((n, x) => n + x.share, 0) - 1) < 1e-9)
  assert.deepEqual([0.001, 0.5, 0.999, 1, 0].map(c.percent), ['<1%', '50%', '>99%', '100%', '0%'])
})
test('words and a table say the same as the picture', () => {
  assert.match(c.inWords(read({ ...week, title: 'Visits' })), /^Bar chart: Visits\. From Mon to Tue\. A: highest 2 at Tue, lowest 1 at Mon\.$/)
  assert.equal(c.asMarkdown(read({ ...week, labels: ['a|b', '[x](https://evil.dev)'] })), '|  | A |\n|---|--:|\n| a\\|b | 1 |\n| \\[x\\](https://evil.dev) | 2 |')
})
test('a very large table shows its first part and says so, and Copy has everything', () => {
  const big = (rows, cols, type = 'line') => read({ type, labels: Array.from({ length: rows }, (_, i) => `r${i}`), series: Array.from({ length: cols }, (_, j) => ({ name: `s${j}`, values: Array.from({ length: rows }, (_, i) => (i + j) % 10) })) })
  const cells = (x) => { const f = c.fits(x).c; return [f.labels.length, f.series.length, ...new Set(f.series.map((s) => s.values.length))] }
  const all = big(2000, 50); assert.deepEqual(cells(all), [200, 20, 200]); assert.equal(c.fits(all).left, 'This shows the first 200 of 2,000 rows and 20 of 50 series. Copy the numbers to get all of them.')
  assert.equal(c.fits(big(2000, 1)).left, 'This shows the first 500 of 2,000 rows. Copy the numbers to get all of them.'); assert.equal(c.fits(big(5, 30)).left, 'This shows the first 20 of 30 series. Copy the numbers to get all of them.')
  // A year of days, and what people make by hand, is whole.
  for (const [r, k] of [[366, 3], [12, 20], [500, 8]]) { const x = big(r, k); assert.equal(c.fits(x).c, x); assert.equal(c.fits(x).left, '') }
  const t = performance.now(), copied = c.asMarkdown(all).split('\n'); assert.equal(copied.length, 2002); assert.ok(copied.at(-1).startsWith('| r1999 | 9 | 0 |') && copied.at(-1).endsWith('| 8 |')); const ms = performance.now() - t; assert.ok(ms < 1500, `Copy is there at once: ${Math.round(ms)} ms`)
  // The shares stay those of the whole.
  const parts = read({ type: 'share', labels: Array(1000).fill('a'), values: Array(1000).fill(1) }); assert.equal(c.rows(c.fits(parts).c, false, parts)[1].at(-1), '<1%')
})
test('only blocks that ask for it are drawn', () => {
  assert.deepEqual(['chart', 'visual', 'visual 420', 'SVG'].map(k.kindOf), ['chart', 'visual', 'visual', 'visual'])
  assert.deepEqual(['', 'html', 'json', 'svg title="logo.svg"', 'svg:logo.svg', 'chart.js', 'visuals'].map(k.kindOf), Array(7).fill(null))
})
test('Ctrl F finds a drawing by its title', () => {
  assert.equal(k.titleOf('chart', '{ "type": "bar", "title": "Visits \\"a\\" week" }'), 'Visits "a" week'); assert.equal(k.titleOf('chart', '{}'), 'Chart')
  assert.equal(k.titleOf('visual', '<svg><title>A map</title></svg>'), 'A map'); assert.equal(k.titleOf('visual', '<svg></svg>'), 'Drawing')
})
test('a block whose first line is still being written waits', () => {
  for (const [raw, info] of [['```', ''], ['```ch', 'ch'], ['```chart', 'chart'], ['```visual 4', 'visual 4']]) assert.equal(k.unsure(raw, info), true, raw)
  for (const [raw, info] of [['```\n', ''], ['```chart\n', 'chart'], ['```ts', 'ts'], ['```chart.js', 'chart.js']]) assert.equal(k.unsure(raw, info), false, raw)
})
test('a block is done with its last line', () => {
  assert.equal(k.closed('```chart\n{}\n```'), true); assert.equal(k.closed('```chart\n{}\n```\n\n'), true); assert.equal(k.closed('~~~~chart\n{}\n~~~~'), true)
  assert.equal(k.closed('```chart\n{}'), false); assert.equal(k.closed('```chart'), false); assert.equal(k.closed('````chart\n```'), false)
})
test('the place is known early, and never shrinks while the rest arrives', () => {
  assert.deepEqual(k.sizeOf('<svg width="200" height="100">'), { w: 200, h: 100 }); assert.deepEqual(k.sizeOf('<svg viewBox="0 0 24 24">'), { w: 96, h: 96 })
  assert.deepEqual(k.sizeOf('<svg width="100%" viewBox="0 0 960 1920">'), { w: 240, h: 480 })
  const px = (kind, text, info) => { const s = k.room(kind, text, info), h = /min\((\d+)px/.exec(s) ?? /\+ (\d+)px/.exec(s) ?? /^(\d+)rem/.exec(s); return +h[1] }
  for (const [kind, info, text] of [['chart', 'chart', '{ "type": "line", "labels": [] }'], ['chart', 'chart', '{ "type": "share", "labels": [] }'], ['visual', 'svg', '<svg width="300" height="200"><rect/></svg>'], ['visual', 'visual', '<svg width="300" height="200"><rect/></svg>'], ['visual', 'visual 400', '<p>Hello</p>'], ['visual', 'visual', '<style>p{}</style>']]) {
    let was = 0; for (let i = 0; i <= text.length; i++) { const h = px(kind, text.slice(0, i), info); assert.ok(h >= was, `${text.slice(0, i)}: ${was} to ${h}`); was = h }
  }
})
