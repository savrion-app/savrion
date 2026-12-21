import test from 'node:test'
import assert from 'node:assert/strict'
import { ensureIdle } from '../src/idle.ts'

test('a window without requestIdleCallback (WebKit) gets one, and one that has it keeps its own', async () => {
  const own = () => 7, kept = { requestIdleCallback: own, setTimeout, clearTimeout }
  assert.equal(ensureIdle(kept), false)
  assert.equal(kept.requestIdleCallback, own)
  const webkit = { setTimeout, clearTimeout }
  assert.equal(ensureIdle(webkit), true)
  const ran = await new Promise((ok) => webkit.requestIdleCallback((d) => ok(d), { timeout: 1000 }))
  assert.equal(ran.didTimeout, false)
  assert(ran.timeRemaining() >= 0 && ran.timeRemaining() <= 50)
  let late = false
  webkit.cancelIdleCallback(webkit.requestIdleCallback(() => { late = true }))
  await new Promise((ok) => setTimeout(ok, 20))
  assert.equal(late, false, 'cancelled')
})

test('the page sets it up before anything else of it runs', async () => {
  const { readFileSync } = await import('node:fs')
  const main = readFileSync(new URL('../src/main.tsx', import.meta.url), 'utf8')
  assert.match(main, /^import '\.\/idle'\n/, 'the first line of main.tsx')
})
