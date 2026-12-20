import { until, withEdge, wait } from './edge.mjs'
import assert from 'node:assert/strict'

await withEdge(async p => {
  await p.size(1440, 900)
  await p.open('?empty&still')
  await until(p, () => document.activeElement?.matches('.start textarea'), 'new task')
  await p.run(() => {
    window.sent = []
    window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.sent.push(r.cmd) }
  })
  await p.type('/later')
  await until(p, () => document.querySelector('.pmt-i.on'), 'send later')
  await p.key('Enter')
  await until(p, () => document.querySelector('.pmt-hold'), 'time choices')
  await p.key('Enter')
  await until(p, () => document.querySelector('.pmt-wait'), 'time chosen')
  await p.type('Check this tomorrow')
  await p.key('Enter')
  await until(p, () => document.querySelector('[data-approve-schedule]'), 'confirmation')
  // A second view saves new words and its own attachment during review.
  await p.run(() => {
    const next = JSON.parse(localStorage['draft:scheduled-new'])
    next.draft.text = 'Written elsewhere'
    next.draft.files = ['C:\\sample\\note.txt']
    localStorage['draft:scheduled-new'] = JSON.stringify(next)
    document.querySelector('[data-approve-schedule]').click()
  })
  await until(p, () => !document.querySelector('[data-approve-schedule]'), 'review closed')
  await wait(550)
  assert.deepEqual(await p.run(() => window.sent), [])
  assert.equal(await p.run(() => JSON.parse(localStorage['draft:scheduled-new']).draft.text), 'Written elsewhere')
  await p.open('?empty&still&keep', true)
  await until(p, () => document.querySelector('.start textarea')?.value === 'Written elsewhere' && document.querySelector('.chip'), 'restored attachment')
  await p.run(() => { window.sent = []; window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.sent.push(r.cmd) } })
  await p.key('Enter')
  await until(p, () => document.body.innerText.includes('Remove the attachments'), 'attachment guidance')
  assert.deepEqual(await p.run(() => window.sent), [])
  assert.equal(await p.run(() => document.querySelector('.start textarea').value), 'Written elsewhere')
  assert.equal(await p.run(() => JSON.parse(localStorage['draft:scheduled-new']).draft.files.length), 1)
  assert.deepEqual(p.errors, [])
  console.log('ok   concurrent scheduled edits and restored attachments')
})
