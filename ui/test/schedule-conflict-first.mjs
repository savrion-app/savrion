// A competing window wins just before the first autosave. No earlier quota failure.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

const modes = process.argv[2] ? [process.argv[2]] : ['task', 'overview', 'reload']
await withEdge(async p => {
  await p.size(1440, 900)
  for (const mode of modes) {
    const query = (mode === 'task' ? '?full' : '?empty') + '&still&accounts'
    await p.open(query)
    await until(p, () => document.activeElement?.matches('.start textarea'), 'new task')
    await p.type('/later')
    await until(p, () => document.querySelector('.pmt-i.on'), 'send later')
    await p.key('Enter')
    await until(p, () => document.querySelector('.pmt-hold'), 'time choices')
    await p.key('Enter')
    await until(p, () => document.querySelector('.pmt-wait'), 'time chosen')
    await p.type('My original')
    await until(p, () => JSON.parse(localStorage['draft:scheduled-new'])?.draft.text === 'My original', 'original persisted')
    const expected = await p.run(() => {
      const key = 'draft:new:destination', draft = 'draft:scheduled-new'
      const owner = JSON.parse(localStorage[key]), replacement = JSON.parse(localStorage[draft])
      owner.account = owner.account ? '' : 'acc-work'
      replacement.draft.text = 'Another account'
      for (const [k, value] of [[key, owner], [draft, replacement]]) {
        const oldValue = localStorage[k], newValue = JSON.stringify(value)
        localStorage.setItem(k, newValue)
        dispatchEvent(new StorageEvent('storage', { key: k, oldValue, newValue, storageArea: localStorage }))
      }
      return [localStorage[key], localStorage[draft]]
    })
    await p.type(' and local edits')
    await p.run(() => window.dropFiles(['C:\\sample\\local.txt']))
    await until(p, () => document.querySelector('.start textarea')?.value === 'My original and local edits' &&
      document.querySelector('.start .box')?.innerText.includes('local.txt'), 'local words and file before leaving')
    if (mode === 'task') {
      await p.run(() => document.querySelector('.nav.task[title^="Where do we"]').click())
      await until(p, () => document.querySelector('.nav.task.on[title^="Where do we"]') && !document.querySelector('.start'), 'chat open')
    } else if (mode === 'overview') {
      await p.run(() => [...document.querySelectorAll('button.nav')].find(e => e.innerText.startsWith('Overview')).click())
      await until(p, () => document.querySelector('.ov-one') && !document.querySelector('.start'), 'Overview open')
    }
    const check = async () => {
      await until(p, () => document.querySelector('.start textarea')?.value === 'Another account', 'replacement restored')
      assert.deepEqual(await p.run(() => [localStorage['draft:new:destination'], localStorage['draft:scheduled-new']]), expected)
      assert.equal(await p.run(() => !!document.querySelector('.start .box .chip')), false)
      await until(p, () => document.querySelector('[data-recovered-start]'), 'recovery card')
      assert.deepEqual(await p.run(() => [...document.querySelectorAll('[data-recovered-start]')].map(e => [
        e.querySelector('textarea')?.value, [...e.querySelectorAll('.chip-m')].map(f => f.title),
      ])), [['My original and local edits', ['C:\\sample\\local.txt']]], 'keep the unsaved draft once and separate from the other account')
    }
    if (mode === 'reload') await p.open(query + '&keep', true)
    else await p.run(() => document.querySelector('.side > .nav').click())
    await check()
    await p.open(query + '&keep', true)
    await check()
    assert.deepEqual(p.errors, [])
    console.log('ok  first autosave conflict', mode)
  }
})
