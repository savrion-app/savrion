// Keep words typed before the fake agent confirms a task.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  const saving = async probe => {
    await until(p, () => window.updatesAsked?.some(w => w.do === 'state'), 'restart listener')
    return p.run(n => {
      window.askTyped(n)
      const answer = window.updatesAsked.find(w => w.probe === n)
      return answer && !!answer.saving
    }, probe)
  }
  let pendingDrafts
  for (const outcome of ['external', 'external-created', 'detached', 'blocked', 'compose', 'different', 'created', 'refused', 'switched', 'returned', 'hurried', 'again', 'quota']) {
    await p.open('?full&still&accounts' + (['external', 'refused', 'different', 'blocked'].includes(outcome) ? '&refuse' : ''))
    await until(p, () => document.activeElement?.matches('.start:not(.leaving) textarea'), 'new message')
    await p.run(() => {
      const enqueue = window.queueMicrotask.bind(window)
      window.buffered = []
      window.commands = []
      window.heard = r => {
        if (['task.start', 'task.send', 'task.schedule'].includes(r.cmd)) window.commands.push(r.cmd)
        if (r.cmd !== 'task.start') return
        // Hold only the demo link's structured-clone callbacks. React and input events keep running.
        window.queueMicrotask = fn => {
          if (String(fn).includes('structuredClone')) window.buffered.push(fn)
          else enqueue(fn)
        }
      }
      window.release = () => {
        window.queueMicrotask = enqueue
        for (const fn of window.buffered.splice(0)) enqueue(fn)
      }
    })
    await p.type('Open a synthetic task')
    await p.key('Enter')
    await until(p, () => window.buffered.length && !document.querySelector('.start.leaving'), 'delayed demo transport')
    assert.deepEqual(await p.run(() => window.commands), ['task.start'])
    assert.equal(await p.run(() => document.activeElement.matches('.box.waits textarea')), true)
    if (outcome === 'quota') await p.run(() => {
      const set = Storage.prototype.setItem
      Storage.prototype.setItem = function(key, value) {
        if (key.startsWith('draft:') && value.includes('Keep this follow-up')) throw new DOMException('Full', 'QuotaExceededError')
        return set.call(this, key, value)
      }
    })
    if (outcome === 'external') await p.run(() => {
      localStorage['draft:new'] = JSON.stringify('Other window')
      localStorage['draft:new:files'] = JSON.stringify(['other.txt'])
    })
    await p.type('Keep this follow-up')
    await p.key('Enter')
    assert.equal(await p.run(() => document.querySelector('.box.waits textarea').value), 'Keep this follow-up')
    if (outcome === 'external-created') {
      // Snapshot before flushing or releasing the reply. A killed renderer
      // cannot use the normal save-on-close path.
      pendingDrafts = await p.run(() => Object.entries(localStorage).filter(([k]) => k.startsWith('draft:')))
      assert.equal(await saving(40), false, 'saved follow-up already on disk')
      await p.run(() => {
        localStorage['draft:new'] = JSON.stringify('Other window')
        localStorage['draft:new:files'] = JSON.stringify(['other.txt'])
      })
    }
    if (outcome.startsWith('external')) assert.equal(await saving(41), true, 'wait for the only copy of the follow-up')
    if (outcome === 'detached') {
      // Registration is broadcast before task.start returns. A window for that
      // new chat can already have an independent draft when the reply arrives.
      await p.run(() => window.buffered.shift()())
      await until(p, () => document.querySelector('.nav.task[title^="Open a synthetic task"]'), 'new task before reply')
      const id = await p.run(() => document.querySelector('.nav.task[title^="Open a synthetic task"]').dataset.key)
      await p.run(task => window.fromWindow({ is: 'list', all: [{ task, top: false, narrow: false }] }), id)
      await until(p, () => document.querySelector('.nav.task[title^="Open a synthetic task"] [aria-label="In its own window"]'), 'detached before reply')
      await p.run(() => window.release())
      await until(p, () => !document.querySelector('.box.waits') && !localStorage['draft:new']?.includes('Keep this follow-up'), 'first send completed')
      await p.run(task => {
        window.fromWindow({ is: 'list', all: [] })
        window.fromWindow({ is: 'left', task, draft: { ['draft:' + task]: JSON.stringify('Other window') }, then: 'open' })
      }, id)
      await until(p, () => document.querySelector('.chat > .dock .box textarea')?.value === 'Other window', 'returned draft')
      await p.run(() => document.querySelector('.side > .nav').click())
      await until(p, () => document.querySelector('.start:not(.leaving) textarea'), 'back to new task')
      await until(p, () => document.querySelector('[data-recovered-start]'), 'recovery card')
      assert.equal(await p.run(() => document.querySelector('[data-recovered-start] textarea')?.value), 'Keep this follow-up')
      assert.deepEqual(await p.run(() => window.commands), ['task.start'])
      await p.run(() => [...document.querySelectorAll('[data-recovered-start] button')].find(b => b.innerText === 'Discard').click())
      await until(p, () => !document.querySelector('[data-recovered-start]'), 'copy discarded')
      console.log('ok   first send', outcome)
      continue
    }
    if (outcome === 'quota') assert.match(await p.run(() => document.body.innerText), /couldn.t save/i)
    if (['switched', 'returned', 'different', 'blocked'].includes(outcome)) {
      await p.run(() => document.querySelector('.nav.task[title^="Where do we"]').click())
      await until(p, () => document.querySelector('.title-l h1')?.innerText.startsWith('Where do we'), 'different chat')
    }
    // New task while the first message is still being sent gives an empty box, also when a chat was pressed that didn't open yet.
    if (outcome === 'hurried' || outcome === 'again') {
      await p.run(hurried => { if (hurried) document.querySelector('.nav.task[title^="Where do we"]').click(); document.querySelector('.side > .nav').click() }, outcome === 'hurried')
      await until(p, () => document.activeElement.matches('.start:not(.leaving) .box:not(.waits) textarea') && document.activeElement.value === '', 'empty box for another task')
      await p.type('Different task')
    }
    if (['returned', 'different', 'blocked'].includes(outcome)) {
      await p.run(() => document.querySelector('.side > .nav').click())
      await until(p, () => document.activeElement.matches('.start:not(.leaving) textarea'), 'new independent draft')
      if (outcome === 'different') {
        await p.run(() => document.querySelector('[aria-label^=Model]').click())
        await until(p, () => document.querySelector('[data-account=acc-work]'), 'Work account')
        await p.run(() => document.querySelector('[data-account=acc-work]').click())
        await p.key('Escape')
        await p.run(() => document.querySelector('.start textarea').focus())
      }
      if (outcome === 'blocked') await p.run(() => {
        const set = Storage.prototype.setItem
        Storage.prototype.setItem = function(key, value) {
          if (key === 'draft:starting') throw new DOMException('Full', 'QuotaExceededError')
          return set.call(this, key, value)
        }
      })
      await p.type('Different task')
      if (outcome === 'blocked') {
        await until(p, () => /couldn.t save/i.test(document.body.innerText), 'blocked recovery warning')
        assert.equal(await p.run(() => JSON.parse(localStorage['draft:new'])), 'Open a synthetic task\nKeep this follow-up')
      }
      if (outcome === 'different') {
        await until(p, () => localStorage['draft:new']?.includes('Different task'), 'new words')
        assert.equal(JSON.parse(await p.run(() => localStorage['draft:new'])), 'Different task')
        assert.equal(await p.run(() => JSON.parse(localStorage['draft:new:destination']).account), 'acc-work')
      }
    }
    if (outcome === 'compose') await p.run(() => document.activeElement.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true })))
    await p.run(() => window.release())
    if (outcome.startsWith('external')) {
      assert.equal(await p.run(() => JSON.parse(localStorage['draft:new'])), 'Other window')
      assert.deepEqual(await p.run(() => JSON.parse(localStorage['draft:new:files'])), ['other.txt'])
      if (outcome === 'external') {
        await until(p, () => document.querySelector('[data-recovered-start]'), 'recovery while other draft stays intact')
        assert.equal(await p.run(() => document.querySelector('[data-recovered-start] textarea').value), 'Open a synthetic task\nKeep this follow-up')
        assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), 'Other window')
      } else {
        await until(p, () => document.querySelector('.chat > .dock .box:not(.waits) textarea')?.value === 'Keep this follow-up', 'follow-up in the right chat')
      }
      assert.equal(await saving(42), false, 'safe to restart once both drafts are stored')
      assert.deepEqual(await p.run(() => window.commands), ['task.start'])
      console.log('ok   first send', outcome)
      continue
    }
    if (outcome === 'compose') {
      await p.run(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))))
      assert.equal(await p.run(() => document.activeElement.matches('.box.waits textarea')), true)
      await p.type(' done')
      await p.run(() => document.activeElement.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true })))
      await until(p, () => document.querySelector('.chat > .dock .box:not(.waits) textarea')?.value === 'Keep this follow-up done', 'finished composition')
      assert.deepEqual(await p.run(() => window.commands), ['task.start'])
      console.log('ok   first send', outcome)
      continue
    }
    if (outcome === 'different' || outcome === 'blocked') {
      await until(p, () => document.querySelector('[data-recovered-start]'), 'earlier words kept separately')
      assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), 'Different task')
      assert.equal(await p.run(() => document.querySelector('[data-recovered-start] textarea').value), 'Open a synthetic task\nKeep this follow-up')
      assert.deepEqual(await p.run(() => window.commands), ['task.start'])
      console.log('ok   first send', outcome)
      continue
    }
    if (['returned', 'hurried', 'again'].includes(outcome)) {
      await until(p, () => localStorage['draft:new'] === JSON.stringify('Different task'), 'new draft kept')
      assert.equal(await p.run(() => document.querySelector('.start textarea').value), 'Different task')
      assert.equal(await p.run(() => Object.keys(localStorage).some(k => k.startsWith('draft:') && localStorage[k] === JSON.stringify('Keep this follow-up'))), true)
      assert.deepEqual(await p.run(() => window.commands), ['task.start'])
      console.log('ok   first send', outcome)
      continue
    }
    if (outcome === 'refused') await until(p, () => document.querySelector('.start:not(.leaving) textarea')?.value.includes('Open a synthetic task'), 'first words restored')
    else await until(p, () => document.querySelector('.chat > .dock .box:not(.waits) textarea') && !localStorage['draft:new'], 'new task accepted')
    const after = await p.run(() => ({
      active: document.querySelector('.nav.task.on')?.title,
      visible: [...document.querySelectorAll('.box textarea')].find(e => !e.closest('.leaving'))?.value,
      stored: Object.keys(localStorage).some(k => k.startsWith('draft:') && localStorage[k].includes('Keep this follow-up')),
      commands: window.commands,
    }))
    assert.deepEqual(after.commands, ['task.start'])
    if (outcome === 'switched') assert.match(after.active, /^Where do we/)
    if (outcome === 'switched') {
      assert.equal(after.visible, '')
      assert.equal(after.stored, true)
      await until(p, () => document.querySelector('.nav.task[title^="Open a synthetic task"]'), 'new task in sidebar after switching')
      await p.run(() => document.querySelector('.nav.task[title^="Open a synthetic task"]').click())
      await until(p, () => document.querySelector('.chat > .dock .box textarea')?.value === 'Keep this follow-up', 'saved in correct task')
    } else assert.equal(after.visible, outcome === 'refused' ? 'Open a synthetic task\nKeep this follow-up' : 'Keep this follow-up')
    console.log('ok   first send', outcome)
  }
  // Restore exactly the pending drafts before the new renderer can read them.
  assert.ok(pendingDrafts.some(([k]) => k === 'draft:interrupted'))
  const restore = async entries => {
    const { identifier } = await p.cdp('Page.addScriptToEvaluateOnNewDocument', {
      source: 'if (location.protocol === "http:" && window === top) { localStorage.clear(); for (const [k,v] of ' +
        JSON.stringify(entries) + ') localStorage.setItem(k,v) }',
    })
    try {
      await p.open('?full&still&accounts&keep', true)
      await until(p, () => document.querySelector('.start .box textarea'), 'editor after interrupted send')
    } finally { await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier }) }
  }
  for (const key of ['draft:new', 'draft:new:destination']) {
    const entries = new Map(pendingDrafts)
    entries.set(key, JSON.stringify(key === 'draft:new' ? 'Other task' : { ...JSON.parse(entries.get(key)), account: 'acc-work' }))
    await restore([...entries])
    assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), JSON.parse(entries.get('draft:new')))
    assert.equal(await p.run(() => document.querySelectorAll('[data-recovered-start]').length), 0)
    assert.equal(await p.run(() => localStorage.getItem('draft:interrupted')), null)
  }
  // The marker's time, moved back: by now the task would surely be there.
  const marked = (at) => pendingDrafts.map(([k, v]) => {
    if (k !== 'draft:interrupted') return [k, v]
    const { at: _, ...mark } = JSON.parse(v)
    return [k, JSON.stringify(at === undefined ? mark : { ...mark, at })]
  })
  await restore(marked(new Date(Date.now() - 180_000).toISOString()))
  assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), 'Keep this follow-up')
  await until(p, () => document.querySelector('[data-recovered-start]'), 'recovery card')
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('[data-recovered-start] textarea')].map(e => e.value)),
    ['Open a synthetic task'])
  // The fixture has no task from that moment: the answer is exactly "wasn't sent", as in first-crash.mjs.
  // Before the world loads it can't tell yet; once it can, the answer must be exactly this one.
  await until(p, () => document.querySelector('[data-recovered-start] h3')?.textContent === 'Your message wasn’t sent', 'classified as not sent')
  assert.match(await p.run(() => document.querySelector('[data-recovered-start] .rc-go').textContent), /Put back in the box/)
  console.log('ok   first send interrupted before reply')
  assert.equal(await p.run(() => localStorage.getItem('draft:interrupted')), null)
  // A marker from an older version has no time. Then Savrion can't tell whether it went, and says so.
  await restore(marked(undefined))
  await until(p, () => document.querySelector('[data-recovered-start] h3'), 'recovery card without a time')
  // Only once the tasks are there does the card know what it can tell.
  await until(p, () => document.querySelector('.nav.task'), 'tasks loaded')
  await new Promise(r => setTimeout(r, 500))
  assert.equal(await p.run(() => document.querySelector('[data-recovered-start] h3').textContent), 'Not confirmed as sent')
  assert.doesNotMatch(await p.run(() => document.querySelector('[data-recovered-start]').innerText), /nothing reached/i)
  console.log('ok   first send interrupted, marker without a time')
  assert.deepEqual(p.errors, [])
})

