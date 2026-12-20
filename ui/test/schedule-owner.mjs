// Run with SAVRION_DEMO pointing to a private demo build. No live agent calls.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  await p.open('?full&still&accounts')
  await until(p, () => document.querySelector('.start textarea'), 'new task')
  await p.run(() => {
    window.sent = []
    window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.sent.push(r.args.account) }
    document.querySelector('.start textarea').focus()
  })
  await p.type('/later')
  await until(p, () => document.querySelector('.pmt-i.on'), 'send later')
  await p.key('Enter')
  await until(p, () => document.querySelector('.pmt-hold'), 'time choices')
  await p.key('Enter')
  await until(p, () => document.querySelector('.pmt-wait'), 'time chosen')
  await p.type('Preserve the selected account')
  await p.key('Enter')
  await until(p, () => document.querySelector('[data-approve-schedule]'), 'confirmation')
  const expected = await p.run(() => {
    const key = 'draft:new:destination', before = localStorage.getItem(key)
    const owner = JSON.parse(before)
    owner.account = owner.account ? '' : 'acc-work'
    // Another window changes only the account. Text, files and time stay identical.
    const after = JSON.stringify(owner)
    localStorage.setItem(key, after)
    dispatchEvent(new StorageEvent('storage', { key, oldValue: before, newValue: after, storageArea: localStorage }))
    const saved = [after, localStorage.getItem('draft:scheduled-new')]
    document.querySelector('[data-approve-schedule]')?.click()
    return saved
  })
  await until(p, () => window.sent.length || /another window changed|check the folder, account/i.test(document.body.innerText), 'approval settled')
  assert.deepEqual(await p.run(() => window.sent), [], 'an old confirmation cannot send to the previous account')
  assert.deepEqual(await p.run(() => [localStorage.getItem('draft:new:destination'), localStorage.getItem('draft:scheduled-new')]), expected)
  assert.deepEqual(p.errors, [])
})
