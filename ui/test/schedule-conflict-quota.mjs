import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  await p.open('?full&still&accounts')
  await until(p, () => document.activeElement?.matches('.start textarea'), 'new task')
  await p.type('/later')
  await until(p, () => document.querySelector('.pmt-i.on'), 'send later')
  await p.key('Enter')
  await until(p, () => document.querySelector('.pmt-hold'), 'time choices')
  await p.key('Enter')
  await until(p, () => document.querySelector('.pmt-wait'), 'time chosen')
  await p.type('Local draft')
  await until(p, () => JSON.parse(localStorage['draft:scheduled-new'])?.draft.text === 'Local draft', 'scheduled draft')
  await until(p, () => window.updatesAsked?.some(w => w.do === 'state'), 'restart listener')
  const flush = n => p.run(n => {
    window.askTyped(n)
    const result = window.updatesAsked.find(w => w.probe === n)
    return result && !!result.saving
  }, n)
  await p.run(() => {
    const set = Storage.prototype.setItem
    window.restore = () => { Storage.prototype.setItem = set }
    Storage.prototype.setItem = function(key, value) {
      if (key === 'draft:scheduled-new' || key === 'draft:starting') {
        window.refused = true
        throw new DOMException('Full', 'QuotaExceededError')
      }
      return set.call(this, key, value)
    }
    // A different window has its own Storage prototype.
    window.replace = () => {
      const key = 'draft:new:destination', draft = 'draft:scheduled-new'
      const owner = JSON.parse(localStorage[key]), replacement = JSON.parse(localStorage[draft])
      owner.account = owner.account ? '' : 'acc-work'
      replacement.draft.text = 'Different account'
      for (const [k, value] of [[key, owner], [draft, replacement]]) {
        const oldValue = localStorage[k], newValue = JSON.stringify(value)
        set.call(localStorage, k, newValue)
        dispatchEvent(new StorageEvent('storage', { key: k, oldValue, newValue, storageArea: localStorage }))
      }
      return [localStorage[key], localStorage[draft]]
    }
  })
  await p.type(' with unsaved edits')
  assert.equal(await flush(141), true)
  assert.ok(await p.run(() => window.refused))
  const expected = await p.run(() => window.replace())
  await p.run(() => document.querySelector('.nav.task[title^="Where do we"]').click())
  await until(p, () => document.querySelector('.nav.task.on[title^="Where do we"]') && !document.querySelector('.start'), 'editor unmounted')
  assert.equal(await flush(142), true, 'restart waits for the unsaved copy')
  await p.run(() => window.restore())
  assert.equal(await flush(143), false, 'retry saved the local edits outside the new account')
  const check = async () => {
    await until(p, () => document.querySelector('.start textarea')?.value === 'Different account', 'replacement restored')
    assert.deepEqual(await p.run(() => [localStorage['draft:new:destination'], localStorage['draft:scheduled-new']]), expected)
    await until(p, () => document.querySelector('[data-recovered-start]'), 'recovery card')
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('[data-recovered-start] textarea')].map(e => e.value)),
      ['Local draft with unsaved edits'])
  }
  await p.run(() => document.querySelector('.side > .nav').click())
  await check()
  await p.open('?full&still&accounts&keep', true)
  await check()
  assert.deepEqual(p.errors, [])
})
