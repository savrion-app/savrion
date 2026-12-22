import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { choose } from './runner.mjs'

const L = ['macos-26', 'macos-15'], job = (label, conclusion) => ({ name: `Which Mac / Free (${label})`, status: conclusion ? 'completed' : 'queued', conclusion: conclusion ?? null })
test('the first kind is taken as soon as it answers, and another one only when the first takes too long or says no', () => {
  assert.equal(choose([], L, 0, 5), null, 'the jobs aren’t there yet')
  assert.equal(choose([job(L[0]), job(L[1])], L, 90, 5), null, 'nobody answered')
  assert.equal(choose([job(L[0], 'success'), job(L[1], 'success')], L, 0, 5), L[0])
  assert.equal(choose([job(L[0]), job(L[1], 'success')], L, 4.9, 5), null, 'the first still has its time')
  assert.equal(choose([job(L[0]), job(L[1], 'success')], L, 5, 5), L[1])
  assert.equal(choose([job(L[0], 'failure'), job(L[1], 'success')], L, 1, 5), L[1])
  assert.equal(choose([job(L[0], 'failure'), job(L[1])], L, 60, 5), null, 'the second can still come')
  assert.throws(() => choose([job(L[0], 'failure'), job(L[1], 'cancelled')], L, 1, 5), /No Mac was free/)
})
test('the names of the jobs are those that it looks for', () => {
  const file = readFileSync(new URL('../../.github/workflows/mac-runner.yml', import.meta.url), 'utf8')
  assert.match(file, /name: Free \(\$\{\{ matrix\.label \}\}\)/); assert.match(file, /default: '\["macos-26","macos-15"\]'/)
})
