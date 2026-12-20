import { until, withEdge } from './edge.mjs'
import assert from 'node:assert/strict'

// Failed partial saves cannot duplicate a message when the engine returns it again.
await withEdge(async p => {
  await p.open('?full&still')
  await until(p, () => document.documentElement.dataset.parts !== undefined, 'ready')
  await p.run(() => {
    const clone = window.structuredClone, set = Storage.prototype.setItem
    window.structuredClone = (val, options) => {
      const result = clone(val, options)
      for (const change of result.changes ?? []) if (change.event?.type === 'message.unsent') {
        const e = change.event
        e.data.files = ['sample-' + e.data.text + '.txt']
        window.taskKey = 'draft:' + e.task
        if (!window.seeded) {
          window.seeded = true
          localStorage[window.taskKey] = JSON.stringify('existing')
          localStorage[window.taskKey + ':files'] = JSON.stringify(['existing.txt'])
        }
      }
      return result
    }
    window.restore = () => { Storage.prototype.setItem = set }
    Storage.prototype.setItem = function(key, value) {
      if (key.startsWith('draft:') && key.endsWith(':files')) {
        window.refused = true
        throw new DOMException('Full', 'QuotaExceededError')
      }
      return set.call(this, key, value)
    }
    window.unsent('Where do we', 'first')
  })
  await until(p, () => window.refused, 'attachment write refused')
  const before = await p.run(() => JSON.parse(localStorage[window.taskKey]))
  await p.run(() => { window.restore(); window.unsent('Where do we', 'second') })
  await until(p, () => localStorage[window.taskKey].includes('second'), 'replayed')
  assert.equal(await p.run(() => JSON.parse(localStorage[window.taskKey])), 'existing\nfirst\nsecond')
  assert.equal(before, 'existing')
  assert.deepEqual(await p.run(() => JSON.parse(localStorage[window.taskKey + ':files'])), ['existing.txt', 'sample-first.txt', 'sample-second.txt'])
  assert.deepEqual(p.errors, [])
  console.log('ok   failed attachment writes restore previous text and retry exactly once')
})
