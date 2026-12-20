// Ctrl K must not replace the message, attachments or account of another draft.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

const modes = process.argv[2] ? [process.argv[2]] : ['work', 'file', 'active', 'quota', 'timed', 'empty', 'blank']
await withEdge(async p => {
  await p.size(1440, 900)
  for (const mode of modes) {
    await p.open('?full&still&accounts&copies')
    await until(p, () => document.querySelector('.start [aria-label^="Model:"]')?.innerText.includes('Opus 5.5'), 'new task')
    await p.run(() => {
      window.sent = []
      window.heard = r => { if (['task.start', 'task.schedule', 'task.send'].includes(r.cmd)) sent.push(r.args.text) }
      window.drafts = () => Object.fromEntries(Object.keys(localStorage).filter(k => k.startsWith('draft:')).map(k => [k, localStorage[k]]))
    })
    if (mode === 'work' || mode === 'file') {
      await p.run(() => document.querySelector('.start [aria-label^="Model:"]').click())
      await until(p, () => document.querySelector('[data-account=acc-work]'), 'Work account')
      await p.run(() => document.querySelector('[data-account=acc-work]').click())
      await until(p, () => document.querySelector('[data-account=acc-work][aria-checked=true]'), 'Work selected')
      await p.key('Escape')
      await until(p, () => !document.querySelector('.models'), 'menu closed')
      await p.run(() => window.dropFiles(['C:\\example\\private-note.txt']))
      await until(p, () => localStorage['draft:new:files']?.includes('private-note.txt') &&
        JSON.parse(localStorage['draft:new:destination'] || '{}').account === 'acc-work', 'attachment saved with Work account')
    }
    if (mode === 'work' || mode === 'active') {
      await p.run(() => document.querySelector('.start textarea').focus())
      await p.type('Preserve this private draft')
      await until(p, () => localStorage['draft:new']?.includes('Preserve this private draft'), 'original draft saved')
    }
    if (mode !== 'active' && mode !== 'blank') {
      await p.run(() => document.querySelector('.nav.task[title^="Where do we"]').click())
      await until(p, () => document.querySelector('.nav.task.on[title^="Where do we"]') && document.querySelector('.chat textarea'), 'different chat')
    }
    if (mode === 'timed') await p.run(() => { localStorage['draft:scheduled-new'] = '{"saved":"another window"}' })
    if (mode === 'quota') await p.run(() => {
      const set = Storage.prototype.setItem
      Storage.prototype.setItem = function (k, v) {
        if (k === 'draft:new') throw new DOMException('Full', 'QuotaExceededError')
        return set.call(this, k, v)
      }
    })
    const before = await p.run(() => drafts())
    const query = 'zxqfreshpalette7341'
    await p.key('k', { ctrl: true })
    await until(p, () => document.activeElement?.matches('.find-h input'), 'search')
    await p.type(query)
    await until(p, () => document.querySelector('.find-n') && document.querySelector('.hit.two'), 'unmatched search')
    await p.key('Enter')
    if (mode === 'empty' || mode === 'blank') {
      await until(p, () => !document.querySelector('.find-h') && document.querySelector('.start textarea')?.value === 'zxqfreshpalette7341', 'query appears once')
      assert.equal(await p.run(() => JSON.parse(localStorage['draft:new'])), query)
    } else {
      await until(p, () => document.querySelector('.find [role=alert]') || !document.querySelector('.find-h'), 'draft conflict or search dismissed')
      assert.deepEqual(await p.run(() => drafts()), before, 'preserve the complete original record')
      assert.equal(await p.run(() => document.querySelector('.find-h input')?.value), query, 'leave the query available to copy')
      assert(await p.run(() => !!document.querySelector('.find [role=alert]')?.innerText))
      await p.key('Escape')
      await until(p, () => !document.querySelector('.find-h'), 'search closed')
      if (mode === 'active') assert.equal(await p.run(() => document.querySelector('.start textarea')?.value), 'Preserve this private draft')
    }
    assert.deepEqual(await p.run(() => sent), [])
    assert.deepEqual(p.errors, [])
    console.log('ok  search draft', mode)
  }
})
