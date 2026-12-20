// An Overview send can settle after a different account owns New task.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

const modes = process.argv[2] ? [process.argv[2]] : ['refused', 'empty', 'accepted']
await withEdge(async p => {
  await p.size(1440, 900)
  for (const mode of modes) {
    await p.open('?empty&still&accounts' + (mode === 'accepted' ? '' : '&refuse'))
    await until(p, () => document.documentElement.dataset.parts !== undefined && document.querySelector('.start textarea'), 'preloaded screens')
    await p.run(() => [...document.querySelectorAll('button.nav')].find(e => e.innerText.startsWith('Overview')).click())
    await until(p, () => document.querySelector('.ov-one .box textarea'), 'first-day Overview')
    await p.run(() => window.dropFiles(['C:\\example\\private-note.txt']))
    await until(p, () => localStorage['draft:new:files']?.includes('private-note.txt'), 'private attachment')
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
    await p.run(() => document.querySelector('.start [aria-label^="Model:"]').click())
    await until(p, () => document.querySelector('[data-account=acc-work]'), 'Work account')
    await p.run(() => document.querySelector('[data-account=acc-work]').click())
    await until(p, () => document.querySelector('[data-account=acc-work][aria-checked=true]'), 'Work selected')
    await p.key('Escape')
    await until(p, () => !document.querySelector('.models'), 'menu closed')
    if (mode !== 'empty') {
      await p.run(() => document.querySelector('.start textarea').focus())
      await p.type('Different Work task')
      await until(p, () => localStorage['draft:new']?.includes('Different Work task'), 'saved Work text')
      if (mode === 'refused') {
        assert.equal(await p.run(() => JSON.parse(localStorage['draft:new'])), 'Different Work task')
        assert.equal(await p.run(() => localStorage.getItem('draft:new:files')), null)
      }
    }
    await p.run(() => release())
    if (mode === 'accepted') {
      await until(p, () => document.querySelector('.nav.task[title="Personal message"]'), 'original task created')
      await p.run(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))))
      assert.equal(await p.run(() => localStorage.getItem('draft:starting')), null)
    } else {
      await until(p, () => document.querySelector('[data-recovered-start]') || document.querySelector('.start textarea')?.value.includes('Personal message'), 'refused message recovered')
      assert.equal(await p.run(() => document.querySelector('[data-recovered-start] textarea')?.value), 'Personal message')
      assert(await p.run(() => document.querySelector('[data-recovered-start]')?.textContent.includes('private-note.txt')))
    }
    assert.equal(await p.run(() => document.querySelector('.start .box textarea')?.value), mode === 'empty' ? '' : 'Different Work task')
    assert.equal(await p.run(() => !!document.querySelector('.start .box .chip')), false)
    assert.equal(await p.run(() => localStorage.getItem('draft:new:files')), null)
    if (mode !== 'empty') {
      assert.equal(await p.run(() => JSON.parse(localStorage['draft:new'])), 'Different Work task')
      assert.equal(await p.run(() => JSON.parse(localStorage['draft:new:destination']).account), 'acc-work')
    }
    assert.equal(await p.run(() => sent.length), 1)
    assert.deepEqual(p.errors, [])
    console.log('ok  Overview handoff', mode)
  }
})
