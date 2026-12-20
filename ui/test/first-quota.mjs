// A failed write to the acknowledged chat must not consume the only saved follow-up.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

const cases = process.argv[2] ? [process.argv[2]] : ['before', 'after', 'retry', 'blocked']
for (const stage of cases) await withEdge(async p => {
  assert(['before', 'after', 'retry', 'blocked'].includes(stage))
  await p.size(1440, 900)
  await p.cdp('Network.enable')
  await p.cdp('Network.setCacheDisabled', { cacheDisabled: true })
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: 'window.requestIdleCallback = () => 1' })
  p.slow(/[\\/]task-title-[\w-]+\.js$/)
  try {
    await p.open('?empty&still')
    await until(p, () => document.activeElement?.matches('.start textarea'), 'new task')
    await p.run(() => {
      const enqueue = window.queueMicrotask.bind(window)
      window.buffered = []
      window.commands = []
      window.heard = r => {
        if (['task.start', 'task.send'].includes(r.cmd)) commands.push(r.args.text)
        if (r.cmd === 'task.start') window.queueMicrotask = fn => {
          if (String(fn).includes('structuredClone')) buffered.push(fn)
          else enqueue(fn)
        }
      }
      window.release = () => {
        window.queueMicrotask = enqueue
        for (const fn of buffered.splice(0)) enqueue(fn)
      }
    })
    await p.type('Open a task')
    await p.key('Enter')
    await until(p, () => buffered.length && document.activeElement?.matches('.box.waits textarea'), 'pending startup')
    const before = stage === 'before' || stage === 'blocked'
    if (before) {
      await p.type('Private follow up')
      assert.equal(await p.run(() => JSON.parse(localStorage['draft:new'])), 'Open a task\nPrivate follow up')
    }
    await p.run(() => buffered.shift()())
    await until(p, () => document.querySelector('.nav.task[title="Open a task"]'), 'registered task')
    const key = await p.run(() => 'draft:' + document.querySelector('.nav.task[title="Open a task"]').dataset.key)
    await p.run((k, blocked) => {
      const original = Storage.prototype.setItem
      window.rejected = 0
      window.restore = () => { Storage.prototype.setItem = original }
      Storage.prototype.setItem = function (name, value) {
        if (name === k || (blocked && name.startsWith(k + ':'))) {
          window.rejected++
          throw new DOMException('Full', 'QuotaExceededError')
        }
        return original.call(this, name, value)
      }
      release()
    }, key, stage === 'blocked')
    if (!before) {
      await until(p, () => !localStorage['draft:new'], 'acknowledged first prompt')
      await p.type('Private follow up')
    }
    await until(p, () => window.rejected > 0, 'target-specific storage rejection')
    assert.deepEqual(await p.run(() => commands), ['Open a task'])
    if (stage === 'retry') {
      await p.run(() => restore())
      await p.type(' edited')
      p.slow()
      await until(p, () => document.querySelector('.chat .box:not(.waits) textarea')?.value === 'Private follow up edited', 'restored editable chat')
      assert.equal(await p.run(k => JSON.parse(localStorage[k]), key), 'Private follow up edited')
    } else {
      // The title module is still held. Only durable drafts survive replacing this page.
      await p.open('?empty&still&keep', true)
      await until(p, () => document.querySelector('.start textarea'), 'reloaded')
    }
    const saved = await p.run(() => Object.keys(localStorage).filter(k => k.startsWith('draft:') && localStorage[k].includes('Private follow up')).map(k => [k, JSON.parse(localStorage[k])]))
    if (stage === 'blocked') assert.deepEqual(saved, [['draft:new', 'Open a task\nPrivate follow up']])
    else {
      assert.equal(saved.length, 1, 'exactly one durable follow-up')
      assert([key, key + ':follow'].includes(saved[0][0]))
      assert.equal(saved[0][1], stage === 'retry' ? 'Private follow up edited' : 'Private follow up')
      assert.equal(await p.run(() => localStorage.getItem('draft:new')), null)
    }
    assert.deepEqual(p.errors, [])
    console.log('ok  task draft write refused', stage)
  } finally { p.slow() }
})
