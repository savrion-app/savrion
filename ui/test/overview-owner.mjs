// A first-day Overview acknowledgement cannot retire another writer's ordinary draft.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  await p.open('?empty&still&accounts')
  await until(p, () => document.documentElement.dataset.parts !== undefined && document.querySelector('.start textarea'), 'preloaded screens')
  await p.run(() => [...document.querySelectorAll('button.nav')].find(e => e.innerText.startsWith('Overview')).click())
  await until(p, () => document.querySelector('.ov-one .box textarea'), 'first-day Overview')
  await p.run(() => {
    const enqueue = window.queueMicrotask.bind(window)
    window.buffered = []
    window.sent = []
    window.heard = r => {
      if (['task.start', 'task.send', 'task.schedule'].includes(r.cmd)) sent.push(r.args)
      if (r.cmd === 'task.start') window.queueMicrotask = f => {
        if (String(f).includes('structuredClone')) buffered.push(f)
        else enqueue(f)
      }
    }
    window.release = () => {
      window.queueMicrotask = enqueue
      for (const f of buffered.splice(0)) enqueue(f)
    }
    document.querySelector('.ov-one textarea').focus()
  })
  await p.type('Personal message')
  await p.key('Enter')
  await until(p, () => buffered.length && sent.length === 1 && document.querySelector('.ov-one textarea')?.value === '', 'held Overview acknowledgement')
  assert.equal(await p.run(() => sent[0].account), '')
  await p.run(() => document.querySelector('.side > .nav').click())
  await until(p, () => document.querySelector('.start .box textarea')?.value === '', 'independent new message')
  // As in schedule-owner, model a shared storage write while the first send is blocked.
  const snapshot = await p.run(() => {
    const destination = JSON.parse(localStorage['draft:new:destination'])
    const other = {
      'draft:new': 'Written elsewhere',
      'draft:new:files': ['C:\\sample\\work-note.txt'],
      'draft:new:destination': { ...destination, account: 'acc-work' },
    }
    const writes = Object.entries(other).map(([key, value]) => {
      const oldValue = localStorage.getItem(key), newValue = JSON.stringify(value)
      localStorage.setItem(key, newValue)
      return new StorageEvent('storage', { key, oldValue, newValue, storageArea: localStorage })
    })
    for (const event of writes) dispatchEvent(event)
    window.saved = () => Object.fromEntries(Object.keys(other).map(k => [k, JSON.parse(localStorage.getItem(k))]))
    return saved()
  })
  assert.equal(snapshot['draft:new'], 'Written elsewhere')
  assert.equal(snapshot['draft:new:destination'].account, 'acc-work')
  await p.run(() => release())
  await until(p, () => document.querySelector('.nav.task[title="Personal message"]'), 'Overview request accepted')
  await p.run(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))))
  assert.equal(await p.run(() => sent.length), 1)
  assert.deepEqual(await p.run(() => saved()), snapshot, 'acknowledging the first send must preserve the newer ordinary draft')
  await p.open('?empty&still&accounts&keep', true)
  await until(p, () => document.querySelector('.start .box textarea'), 'reload')
  assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), 'Written elsewhere')
  await until(p, () => document.querySelector('.start .box .chip')?.textContent.includes('work-note.txt'), 'restored attachment loaded')
  assert.equal(await p.run(() => !!document.querySelector('.start .box .chip')), true)
  assert.equal(await p.run(() => JSON.parse(localStorage['draft:new:destination']).account), 'acc-work')
  assert.deepEqual(p.errors, [])
  console.log('ok  existing Overview acknowledgement preserves replacement ordinary draft')
})
