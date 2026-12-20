import assert from 'node:assert/strict'
import { withEdge, until } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  await p.open('?full&still')
  await until(p, () => document.querySelector('.nav.task[title^="Where do we"]'), 'example task')
  await p.run(() => {
    const button = document.querySelector('.nav.task[title^="Where do we"]')
    window.k = 'draft:' + button.dataset.key + ':follow'
    localStorage.setItem(k, JSON.stringify('Previously rescued words'))
    const remove = Storage.prototype.removeItem
    window.restore = () => Storage.prototype.removeItem = remove
    window.attempts = 0
    Storage.prototype.removeItem = function (key) {
      if (key === k) { attempts++; throw new DOMException('Unavailable', 'SecurityError') }
      return remove.call(this, key)
    }
    button.click()
  })
  const box = () => document.querySelector('.chat textarea')
  await until(p, () => document.querySelector('.chat textarea')?.value === 'Previously rescued words', 'restored text')
  await p.run(() => document.querySelector('.chat textarea').select())
  await p.key('Backspace')
  await until(p, () => attempts > 0, 'cleanup attempted')
  await p.key('n', {ctrl:true})
  await until(p, () => document.querySelector('.start textarea'), 'left chat')
  await p.run(() => document.querySelector('.nav.task[title^="Where do we"]').click())
  await until(p, box, 'returned to chat')
  assert.equal(await p.run(() => document.querySelector('.chat textarea').value), '', 'cleared words do not return')
  await p.run(() => restore())
  await p.key('n', {ctrl:true})
  await until(p, () => !localStorage.getItem(k), 'retry retires the saved copy')
  assert.deepEqual(p.errors, [])
})
