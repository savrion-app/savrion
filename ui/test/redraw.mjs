// An answer that arrives is read on from where it was, never whole. What comes out is exactly what reading all of it at once gives,
// after every piece: the blocks, the lines of code and their colours. Run with `node test/redraw.mjs`. ROUNDS=20000 for more.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createServer } from 'vite'
import { answer, pieces } from './redraw-stream.mjs'

const vite = await createServer({ server: { middlewareMode: true, hmr: false, ws: false }, appType: 'custom', logLevel: 'error' })
test.after(() => vite.close())
const { readOn } = await vite.ssrLoadModule('/src/reader.ts'), { longer, shape } = await vite.ssrLoadModule('/src/codeshape.ts'), { lines } = await vite.ssrLoadModule('/src/hl.tsx')
// Forgets what it read before, so the next text is read whole.
const forget = () => { for (let i = 0; i < 4; i++) readOn('\u0000' + i) }
const rounds = +(process.env.ROUNDS ?? 1500), str = JSON.stringify

test('blocks', () => {
  for (let seed = 1; seed <= rounds; seed++) {
    const all = pieces(answer(seed), seed), got = []
    let text = ''
    forget(); for (const x of all) got.push([text += x, str(readOn(text))])
    for (const [t, was] of got) { forget(); assert.equal(was, str(readOn(t)), `answer ${seed}, after ${str(t.slice(-80))}`) }
  }
})
test('lines of code and their colours', () => {
  let on = 0
  for (let seed = 1; seed <= rounds; seed++) {
    const all = pieces(answer(seed).replace(/^[`~]{3,}.*\n?/, ''), seed), info = ['ts', '', 'src/a.ts', 'py', 'src/a.ts:12', 'diff', 'html', 'css', 'sh'][seed % 9]
    let text = '', was = null, c = null, p = null
    for (const x of all) {
      const old = text; text += x
      const more = c && longer(c, old, text, info); if (more) on++
      c = more || shape(text, info); p = lines(c.lines, c.lang, p)
      const { lines: l, nodes, ends } = lines(shape(text, info).lines, c.lang)
      assert.equal(str(c), str(shape(text, info)), `lines ${seed}`); assert.equal(str([p.nodes, p.ends]), str([nodes, ends]), `colours ${seed}`); assert.equal(l.length, c.lines.length)
    }
  }
  assert.ok(on > rounds, 'read on instead of whole')
})
