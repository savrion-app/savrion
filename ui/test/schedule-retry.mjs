import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  for (const refused of [false, true]) {
    await p.open('?full&still&accounts' + (refused ? '&refuse' : ''))
    await until(p, () => document.activeElement?.matches('.start textarea'), 'new task')
    await p.run(() => {
      const enqueue = window.queueMicrotask.bind(window)
      window.buffered = []
      window.commands = []
      window.heard = r => {
        if (!['task.start', 'task.schedule'].includes(r.cmd)) return
        window.commands.push(r.cmd)
        // Delay only the demo transport, as in first-send.mjs. Editing stays live.
        window.queueMicrotask = fn => {
          if (String(fn).includes('structuredClone')) window.buffered.push(fn)
          else enqueue(fn)
        }
      }
      window.release = () => {
        window.queueMicrotask = enqueue
        for (const fn of window.buffered.splice(0)) enqueue(fn)
      }
    })
    const later = async morning => {
      await p.run(() => document.querySelector('.start textarea').focus())
      await p.type('/later')
      await until(p, () => document.querySelector('.pmt-i.on'), 'send later')
      await p.key('Enter')
      await until(p, () => document.querySelector('.pmt-hold'), 'time choices')
      if (morning) await p.key('ArrowDown')
      await p.key('Enter')
      await until(p, () => document.querySelector('.pmt-wait'), 'time chosen')
    }
    await later(false)
    await p.type('Schedule original request')
    await p.key('Enter')
    await until(p, () => document.querySelector('[data-approve-schedule]'), 'confirmation')
    await p.run(() => document.querySelector('[data-approve-schedule]').click())
    await until(p, () => window.buffered.length && !document.querySelector('[data-approve-schedule], .pmt-wait'), 'scheduled and awaiting reply')

    await p.run(() => {
      const set = Storage.prototype.setItem
      Storage.prototype.setItem = function(key, value) {
        if (key === 'draft:scheduled-new') {
          window.failedWrite = true
          throw new DOMException('Full', 'QuotaExceededError')
        }
        return set.call(this, key, value)
      }
      window.restore = () => { Storage.prototype.setItem = set }
      document.querySelector('.start textarea').focus()
    })
    await p.type('This one has no schedule')
    await until(p, () => window.failedWrite && localStorage['draft:starting']?.includes('Schedule original request'), 'only the first copy fits')
    await until(p, () => window.updatesAsked?.some(w => w.do === 'state'), 'restart listener')
    const flush = n => p.run(n => {
      window.askTyped(n)
      const result = window.updatesAsked.find(w => w.probe === n)
      return result && !!result.saving
    }, n)
    assert.equal(await flush(120), true, 'the unsaved second draft still prevents a restart')
    await p.run(() => window.release())
    if (refused) {
      await until(p, () => document.querySelector('[data-recovered-start] textarea'), 'earlier draft recovered')
      assert.equal(await p.run(() => document.querySelector('[data-recovered-start] textarea').value), 'Schedule original request')
    } else {
      await until(p, () => document.querySelector('.chat .q.held') && !document.querySelector('.start'), 'original opened')
      await p.run(() => document.querySelector('.side > .nav').click())
      await until(p, () => document.querySelector('.start textarea')?.value === 'This one has no schedule', 'unsaved draft restored')
    }
    await p.run(() => window.restore())
    assert.equal(await flush(121), false, 'retry saved the second draft')
    const next = await p.run(() => JSON.parse(localStorage['draft:scheduled-new']))
    assert.equal(next.draft.text, 'This one has no schedule')
    assert.equal(next.hold, null, 'a retried save must not attach the first request time')
    assert.equal(await p.run(() => !!document.querySelector('.start .pmt-wait')), false)
    assert.deepEqual(await p.run(() => window.commands), ['task.schedule'])
    assert.deepEqual(p.errors, [])
  }
})
