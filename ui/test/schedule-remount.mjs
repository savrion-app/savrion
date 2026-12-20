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
  await p.run(() => document.querySelector('.nav.task[title^="Where do we"]').click())
  await until(p, () => document.querySelector('.nav.task.on[title^="Where do we"]') && !document.querySelector('.start'), 'new task unmounted')
  const expected = await p.run(() => {
    const key = 'draft:new:destination', draft = 'draft:scheduled-new'
    const owner = JSON.parse(localStorage[key]), replacement = JSON.parse(localStorage[draft])
    owner.account = owner.account ? '' : 'acc-work'
    replacement.draft.text = 'Another window owns this draft'
    for (const [k, value] of [[key, owner], [draft, replacement]]) {
      const oldValue = localStorage[k], newValue = JSON.stringify(value)
      localStorage.setItem(k, newValue)
      dispatchEvent(new StorageEvent('storage', { key: k, oldValue, newValue, storageArea: localStorage }))
    }
    return [localStorage[key], localStorage[draft]]
  })
  await p.run(() => document.querySelector('.side > .nav').click())
  await until(p, () => document.activeElement?.matches('.start textarea'), 'new task remounted')
  await p.run(() => window.release())
  await until(p, () => document.querySelector('.nav.task[title^="Schedule original"]'), 'original created')
  await p.run(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))))
  assert.deepEqual(await p.run(() => [localStorage['draft:new:destination'], localStorage['draft:scheduled-new']]), expected)
  assert.equal(await p.run(() => document.querySelector('.start textarea').value), 'Another window owns this draft')
  assert.ok(await p.run(() => !!document.querySelector('.start .pmt-wait')))
  assert.deepEqual(await p.run(() => window.commands), ['task.schedule'])
  assert.deepEqual(p.errors, [])
})
