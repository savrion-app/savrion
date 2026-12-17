// A later edit makes a check old, whether it passed or failed.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  await p.size(1440, 900)
  const review = async (checks) => {
    await p.open('?full&still')
    await until(p, 'window.savrionDemo && document.querySelector(".nav.task")', 'demo')
    await p.run((checks) => {
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const reply = copy(value, options)
        if (reply.t === 'snapshot') {
          const task = reply.snapshot.tasks.find(t => t.title.startsWith('Fix double'))
          task.checks = checks.map(([kind, ok, edited_after]) => ({
            ...task.checks[0], kind, ok, edited_after, command: 'pnpm ' + kind, step: kind, code: ok ? 0 : 1,
          }))
          window.structuredClone = copy
          window.prepared = true
        }
        return reply
      }
      window.restart()
    }, checks)
    await until(p, 'window.prepared', 'checks in the snapshot')
    await p.run(() => [...document.querySelectorAll('.nav.task')].find(b => b.title.startsWith('Fix double')).click())
    await until(p, 'document.querySelector(".review-l .checks > .nav")', 'checks in Review')
    return p.run(() => document.querySelector('.review-l .checks > .nav').innerText.replace(/\s+/g, ' ').trim())
  }
  const failedBefore = ['test', false, true], passedBefore = ['types', true, true]
  const passed = ['lint', true, false], failed = ['build', false, false]
  assert.equal(await review([failedBefore]), 'Checks 1 earlier')
  await p.run(() => document.querySelector('.review-l .checks > .nav[aria-expanded=false]')?.click())
  await until(p, 'document.querySelector(".review-l .agent-run .chk")', 'earlier result')
  assert.match(await p.run(() => document.querySelector('.review-l .agent-run .chk').innerText), /failed before the last change/)
  assert.equal(await review([failedBefore, passedBefore, passed]), 'Lint passed 2 earlier')
  assert.equal(await review([passedBefore, failed, passed]), '1 of 2 checks failed 1 earlier')
  assert.equal(await review([passed]), 'Lint passed')
  assert.deepEqual(p.errors, [])
  console.log('ok   earlier results stay separate from current passes and failures')
})
