// Simulate title-bar close, disk quota and a paste that lasts longer than the old native timeout.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1000, 780)
  await p.open('?full&still')
  await until(p, () => document.querySelector('.nav.task[title^="Fix double"]'), 'sample task')
  const id = await p.run(() => document.querySelector('.nav.task[title^="Fix double"]').dataset.key)
  await p.open('?full&still&chat=' + encodeURIComponent(id))
  await until(p, () => window.fromWindow && document.querySelector('.box textarea'), 'detached chat')
  const answers = () => p.run(() => window.asked.filter(w => ['blocked', 'done'].includes(w.do)))
  // The queued message editor is separate from the composer. Don't destroy it on handover.
  await p.run(id => {
    const clone = window.structuredClone
    window.structuredClone = (value, opts) => {
      const result = clone(value, opts)
      if (result.t === 'snapshot') {
        const task = result.snapshot.tasks.find(t => t.id === id)
        task.queue = [{ id: 'sample-wait', text: 'Original', files: [], when: 'when_done', until: new Date(Date.now() + 3600000).toISOString(), limit: null }]
      }
      return result
    }
    window.restart()
  }, id)
  await until(p, () => document.querySelector('.q [data-pen]'), 'queued message')
  await p.run(() => document.querySelector('.q [data-pen]').click())
  await until(p, () => document.activeElement?.matches('.q.edit textarea'), 'edit queued message')
  await p.type(' locally changed')
  await p.run(() => window.fromWindow({ is: 'close', attempt: 8 }))
  await until(p, () => window.asked.some(w => w.attempt === 8), 'queued edit close response')
  assert.deepEqual(await answers(), [{ do: 'blocked', attempt: 8 }])
  assert.equal(await p.run(() => document.querySelector('.q.edit textarea').value), 'Original locally changed')
  // The fake agent doesn't know about our injected row. Hold its refusal while the user closes.
  await p.run(() => {
    const enqueue = window.queueMicrotask.bind(window)
    window.heard = r => {
      if (r.cmd !== 'queue.edit') return
      window.queueMicrotask = fn => {
        if (!String(fn).includes('structuredClone')) return enqueue(fn)
        window.queueMicrotask = enqueue
        window.releaseReply = fn
      }
    }
  })
  await p.key('Enter')
  await until(p, () => window.releaseReply && document.querySelector('.q.edit textarea')?.readOnly, 'saving the edit')
  await p.run(() => window.fromWindow({ is: 'close', attempt: 11 }))
  await until(p, () => window.asked.some(w => w.attempt === 11), 'pending edit response')
  assert.deepEqual((await answers())[1], { do: 'blocked', attempt: 11 })
  await p.run(() => window.releaseReply())
  await until(p, () => document.querySelector('.q.edit textarea')?.readOnly === false, 'edit refused')
  assert.equal(await p.run(() => document.querySelector('.q.edit textarea').value), 'Original locally changed')
  await p.key('Escape')
  await until(p, () => document.querySelector('.q [data-pen]'), 'explicitly discard the edit')
  await p.run(() => window.fromWindow({ is: 'close', attempt: 12 }))
  await until(p, () => window.asked.some(w => w.attempt === 12), 'clean window response')
  assert.equal((await answers())[2].do, 'done')
  await p.open('?full&still&chat=' + encodeURIComponent(id))
  await until(p, () => window.fromWindow && document.querySelector('.box textarea'), 'fresh detached chat')
  await p.run(() => {
    document.querySelector('.box textarea').focus()
    const set = Storage.prototype.setItem
    Storage.prototype.setItem = function (key, value) {
      if (key.startsWith('draft:')) throw new DOMException('Full', 'QuotaExceededError')
      return set.call(this, key, value)
    }
    window.freeSpace = () => { Storage.prototype.setItem = set }
  })
  await p.type('keep this text')
  await p.run(() => window.fromWindow({ is: 'close', attempt: 9 }))
  await until(p, () => window.asked.some(w => w.do === 'blocked'), 'cancel failed save')
  assert.deepEqual(await answers(), [{ do: 'blocked', attempt: 9 }])
  assert.equal(await p.run(() => document.querySelector('.box textarea').value), 'keep this text')
  await p.run(() => {
    window.freeSpace()
    const read = FileReader.prototype.readAsDataURL
    FileReader.prototype.readAsDataURL = function (file) {
      if (file.name !== 'pending.txt') return read.call(this, file)
      FileReader.prototype.readAsDataURL = read
      window.finishPaste = () => read.call(this, file)
    }
    const data = new DataTransfer()
    data.items.add(new File(['sample'], 'pending.txt', { type: 'text/plain' }))
    const field = document.querySelector('.box textarea')
    field.focus()
    field.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
  })
  await until(p, () => window.finishPaste && document.querySelector('.box').innerText.includes('Adding a file'), 'pending file')
  await p.run(() => window.fromWindow({ is: 'close', attempt: 10 }))
  await wait(1650)
  assert.equal((await answers()).length, 1)
  await p.run(() => window.finishPaste())
  await until(p, () => window.asked.some(w => w.do === 'done'), 'handover after the paste')
  const reply = (await answers())[1]
  assert.equal(reply.attempt, 10)
  assert.equal(JSON.parse(reply.draft['draft:' + id]), 'keep this text')
  assert.match(reply.draft['draft:' + id + ':files'], /pending\.txt/)
  // A stale local-storage view in the main window should not win over the actual saved draft.
  await p.open('?full&still')
  await until(p, () => document.documentElement.dataset.parts !== undefined && document.querySelector('.nav.task[title^="Fix double"]'), 'main window')
  const mainTask = await p.run(() => {
    const row = document.querySelector('.nav.task[title^="Fix double"]')
    row.click()
    return row.dataset.key
  })
  await until(p, () => document.querySelector('.title h1')?.innerText.startsWith('Fix double'), 'main window task')
  await p.key('n', { ctrl: true, shift: true })
  // The desktop says its list once more when it has the window. What comes back must come after that.
  await until(p, () => document.querySelector('.nav.task[title^="Fix double"] [aria-label="In its own window"]') && window.asked.some((w) => w.do === 'open'), 'task belongs to detached window')
  await p.run((task) => {
    localStorage.setItem('draft:' + task, JSON.stringify('old'))
    const set = Storage.prototype.setItem
    Storage.prototype.setItem = function (key, value) {
      if (key.startsWith('draft:')) throw new DOMException('Full', 'QuotaExceededError')
      return set.call(this, key, value)
    }
    window.fromWindow({ is: 'list', all: [] })
    window.fromWindow({ is: 'left', task, draft: { ['draft:' + task]: JSON.stringify('restored despite full storage') }, then: 'open' })
  }, mainTask)
  await until(p, () => document.querySelector('.box textarea')?.value === 'restored despite full storage', 'main window keeps the latest draft in memory')
  assert.deepEqual(p.errors, [])
  console.log('ok detached chat preserves blocked text and a slow paste on retry')
})
