// An answer that arrives is read on from where it was. What comes out is exactly what reading all of it at once gives, after every piece. Run with `node test/redraw.mjs`. ROUNDS=20000 for more.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createServer } from 'vite'
import { answer, pieces } from './redraw-stream.mjs'

const vite = await createServer({ server: { middlewareMode: true, hmr: false, ws: false }, appType: 'custom', logLevel: 'error' })
test.after(() => vite.close())
const { readOn } = await vite.ssrLoadModule('/src/reader.ts')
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
