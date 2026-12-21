// Real check results belong beside the files. A result from before an edit is not evidence for the latest changes.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  async function show(checks, running = false) {
    await p.open('?full&still')
    await until(p, 'window.savrionDemo && document.querySelector(".nav.task")', 'demo')
    await p.run((checks, running) => {
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const reply = copy(value, options)
        if (reply.t === 'snapshot') {
          const task = reply.snapshot.tasks.find(t => t.title.startsWith('Fix double'))
          task.checks = checks.map(([kind, ok, edited_after]) => ({
            ...task.checks[0], kind, ok, edited_after, command: 'pnpm ' + kind, step: kind, code: ok ? 0 : 1,
          }))
          if (running) task.running_checks = { commands: ['test', 'lint'], at: 1, began: new Date().toISOString() }
          window.structuredClone = copy
          window.prepared = true
        }
        return reply
      }
      window.restart()
    }, checks, running)
    await until(p, 'window.prepared && document.querySelector(".nav.task")', 'prepared task')
    await p.run(() => [...document.querySelectorAll('.nav.task')].find(b => b.title.startsWith('Fix double')).click())
    await until(p, 'document.querySelector(".review .bar .b")', 'Review')
    await p.run(() => [...document.querySelectorAll('.review .bar .b')].find(b => b.innerText === 'Chat').click())
    await until(p, 'document.querySelector(".panel-s .file-h")', 'files in Changes')
    return p.run(() => document.querySelector('.panel-s .change-checks')?.innerText.replace(/\s+/g, ' ').trim())
  }
  const pass = ['test', true, false], fail = ['build', false, false], stale = ['types', false, true]
  assert.equal(await show([pass]), 'Tests passed')
  await p.run(() => document.querySelector('.change-checks').focus())
  await p.key('Enter')
  await until(p, 'document.querySelector(".review-l .checks")', 'keyboard opens Review')
  assert.equal(await show([fail, stale, pass]), '1 of 2 checks failed 1 earlier')
  assert.equal(await show([stale]), '1 check before the last change')
  assert.equal(await show([pass], true), 'Running check 2 of 2')
  assert.equal(await show([]), undefined)
  assert.deepEqual(p.errors, [])
  console.log('ok  Changes shows current, earlier and running checks and opens Review')
})
