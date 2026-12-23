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
const flow = (name) => readFileSync(new URL(`../../.github/workflows/${name}.yml`, import.meta.url), 'utf8').replaceAll('\r', '')
test('the names of the jobs are those that it looks for, and both files name the same kinds', () => {
  assert.match(flow('mac-free'), /name: Free \(\$\{\{ matrix\.label \}\}\)/)
  for (const name of ['mac-free', 'mac-runner']) assert.match(flow(name), /default: '\["macos-26","macos-15"\]'/)
})
test('nothing waits for a kind that never comes', () => {
  assert.doesNotMatch(flow('mac-runner'), /matrix/, 'who needs the choice would wait for every kind')
  for (const name of ['mac-build', 'mac-trial', 'real-window', 'self-update', 'self-update-next']) {
    assert.match(flow(name), /uses: \.\/\.github\/workflows\/mac-free\.yml/, name); assert.match(flow(name), /uses: \.\/\.github\/workflows\/mac-runner\.yml/, name)
    assert.doesNotMatch(flow(name), /needs: (free|\[[^\]]*\bfree\b)/, `${name} waits for all kinds`)
  }
})
