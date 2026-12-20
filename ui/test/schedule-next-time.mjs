import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  await p.open('?full&still&accounts')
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
  const before = await p.run(() => JSON.parse(localStorage['draft:scheduled-new']).hold.until)
  await later(true)
  await p.type('Next request for later')
  await until(p, () => localStorage['draft:scheduled-new']?.includes('Next request for later'), 'second draft saved')
  const hold = await p.run(() => JSON.parse(localStorage['draft:scheduled-new']).hold)
  assert.ok(hold?.until && hold.until !== before)
  await p.run(() => window.release())
  await until(p, () => document.querySelector('.chat .q.held') && !document.querySelector('.start'), 'original opened')
  const next = await p.run(() => JSON.parse(localStorage['draft:scheduled-new'] ?? 'null'))
  assert.equal(next?.draft.text, 'Next request for later')
  assert.deepEqual(next.hold, hold, 'the reply belongs to the first time only')
  await p.run(() => document.querySelector('.side > .nav').click())
  await until(p, () => document.querySelector('.start .pmt-wait'), 'second time restored')
  assert.equal(await p.run(() => document.querySelector('.start textarea').value), 'Next request for later')
  assert.deepEqual(await p.run(() => window.commands), ['task.schedule'])
  assert.deepEqual(p.errors, [])
})
