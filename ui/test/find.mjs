// Search: any order of words, accents, typos, and fast enough to keep up with typing. Run with `node test/find.mjs`.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createServer } from 'vite'

// The screens ask the browser for a few things while they load. Here every answer is the same empty thing.
const any = new Proxy(function () {}, { get: (_, k) => (k === Symbol.toPrimitive ? () => 1 : k === Symbol.iterator ? undefined : any), apply: () => any, set: () => true })
Object.assign(globalThis, { document: any, matchMedia: any, getComputedStyle: any, addEventListener() {}, innerWidth: 1440, innerHeight: 900, localStorage: { getItem: () => null, setItem() {} } })
const vite = await createServer({ server: { middlewareMode: true, hmr: false, ws: false }, appType: 'custom', logLevel: 'error' })
test.after(() => vite.close())
const { Finder, fold, marks, typos, taskFinder } = await vite.ssrLoadModule('/src/palette.tsx'), { world } = await vite.ssrLoadModule('/src/store.ts')

const f = new Finder(), names = ['Fix double charge on retry', 'Add CSV export to attendance', 'Rate-limit the login endpoint', 'Retry failed emails', 'Crème brûlée für später', 'Upgrade to Vite 8']
f.list = names.map((n) => f.entry(n, n, n.includes('login') ? 'tidepool Codex' : 'coach-app Claude'))
const find = (q) => f.find(q, 9).map((x) => x.of)

test('two letters in the middle of a word you don’t see find nothing', () => {
  const g = new Finder(); g.list = [g.entry('hi', 'hi', 'chats answered'), g.entry('d', 'd', 'chats archive')]
  assert.deepEqual(g.find('hi', 9).map((x) => x.of), ['hi']); assert.deepEqual(g.find('arch', 9).map((x) => x.of), ['d']); assert.deepEqual(g.find('chive', 9).map((x) => x.of), ['d'])
})

test('any order, half words, accents and numbers', () => {
  assert.deepEqual(find('retry double'), ['Fix double charge on retry'])
  assert.deepEqual(find('exp atten'), ['Add CSV export to attendance'])
  assert.deepEqual(find('BRULEE'), ['Crème brûlée für später'])
  assert.deepEqual(find('vite8'), ['Upgrade to Vite 8'])
  assert.deepEqual(find('tidepool'), ['Rate-limit the login endpoint'])
  assert.deepEqual(find('retry').sort(), ['Fix double charge on retry', 'Retry failed emails'])
})
test('typos, but not for short words', () => {
  assert.deepEqual(find('doubel'), ['Fix double charge on retry'])
  assert.deepEqual(find('atendence'), ['Add CSV export to attendance'])
  assert.deepEqual(find('enpoint lgoin'), ['Rate-limit the login endpoint'])
  assert.deepEqual(find('zzz'), []); assert.deepEqual(find('  '), []); assert.deepEqual(find('.*('), [])
  assert.equal(typos('retyr', 'retry', 1), 1)
})
test('bold parts sit on the real letters', () => {
  assert.deepEqual(marks('Crème brûlée', 'bru'), [[6, 9]])
  assert.equal(fold('İstanbul ß').length, 'İstanbul ß'.length)
})
test('5,000 tasks in under 5 ms', (t) => {
  const a = 'Fix Add Move Rewrite Remove Test Show Hide Speed Explain Rename Split'.split(' '), b = 'charge login calendar invoice photo price hosting payments search report phone sessions teacher parent lesson bill export import cache build deploy network cookie token form button menu chart table filter'.split(' ')
  for (let i = 0; i < 5000; i++) world.tasks.set('t' + i, { id: 't' + i, project: 'p', title: `${a[i % 12]} the ${b[(i * 7) % 30]} ${b[(i * 13 + 5) % 30]} of part${(i * 31) % 997} ${i}`, agent: i % 2 ? 'codex' : 'claude', state: 'merged', since: new Date(1.7e12 + i * 6e4).toISOString(), question: null, lines: { files: 0 } })
  const s0 = performance.now(); taskFinder().find('a', 7); const cold = performance.now() - s0
  const times = []
  for (const q of ['f', 'fi', 'fix', 'fix the', 'invoice', 'invioce', 'part claude', 'calendar fix', 'calender fxi part', 'teacehr paretn lesosn exprot', 'qqqqqqqqqq', 'e', 'the of the of']) {
    let best = 1e9; const all = []
    for (let i = 0; i < 25; i++) { const s = performance.now(); taskFinder().find(q, 7); all.push(performance.now() - s) }
    all.sort((x, y) => x - y); best = all[12]; times.push([q, best])
  }
  t.diagnostic(`first time ${cold.toFixed(1)} ms, then ${times.map(([q, x]) => `${q} ${x.toFixed(2)}`).join(', ')}`)
  for (const [q, x] of times) assert.ok(x < 5, `"${q}" took ${x.toFixed(1)} ms`)
})
