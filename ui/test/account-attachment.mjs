// A sign-out or a removed account can leave every selected ID unchanged while Enter waits.
// On the first start (firstrun) a signed-out agent is the line above the box (.fr-a) instead of the warning line.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  const focus = () => p.run(() => document.querySelector('.start textarea').focus())
  const refresh = action => p.run(action => {
    const copy = window.structuredClone
    window.structuredClone = (value, options) => {
      const result = copy(value, options)
      if (result.t !== 'snapshot') return result
      window.structuredClone = copy
      const { agents } = result.snapshot, claude = agents.find(a => a.kind === 'claude')
      if (action === 'remove work') claude.accounts = []
      else if (action === 'sign out work') claude.accounts.find(a => a.id === 'acc-work').signed_in = false
      else if (action === 'sign out usual') claude.signed_in = false
      else if (action !== 'restore') throw Error('unrecognized scenario')
      return { t: 'changes', changes: [{ is: 'agents', agents }] }
    }
    window.restart()
  }, action)
  const stale = []
  for (const action of ['send after folder', 'send after personal', 'return elsewhere', 'return personal', 'return here', 'change folder', 'sign out work', 'remove work', 'sign out usual']) {
    const remount = action.startsWith('return'), delayed = action.startsWith('send after'), moving = action === 'change folder' || remount || delayed
    if (process.env.LATE) console.log(action)
    await p.open(moving ? '?full&still&accounts&copies' : '?empty&still&accounts')
    await until(p, () => document.querySelector('.start .box [aria-label^="Model:"]')?.innerText.includes('Opus 5.5'), 'default Claude')
    if (moving) await until(p, () => document.querySelector('[aria-label="Folder: tidepool"]'), 'original project')
    const account = action === 'sign out usual' ? '' : 'acc-work'
    await p.run(() => document.querySelector('.box [aria-label^="Model:"]').click())
    await until(p, () => document.querySelector('[data-account=acc-work]'), 'Work account')
    await p.run(id => document.querySelector('[data-account="' + id + '"]').click(), account || 'usual')
    await until(p, account ? () => document.querySelector('[data-account=acc-work][aria-checked=true]') : () => document.querySelector('[data-account=usual][aria-checked=true]'), 'chosen account')
    await p.key('Escape')
    await until(p, () => !document.querySelector('.models'), 'menu closed')
    await focus()
    await p.type('Review the attached note')
    await p.run(() => {
      window.starts = []
      window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.starts.push(r.args) }
      const read = FileReader.prototype.readAsDataURL
      FileReader.prototype.readAsDataURL = function(file) {
        if (file.name !== 'pending.txt') return read.call(this, file)
        FileReader.prototype.readAsDataURL = read
        window.finishPaste = () => read.call(this, file)
      }
      const data = new DataTransfer()
      data.items.add(new File(['sample'], 'pending.txt', { type: 'text/plain' }))
      document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
    })
    await until(p, () => window.finishPaste && document.querySelector('.box').innerText.includes('Adding a file'), 'attachment in progress')
    if (!delayed) await p.key('Enter')
    if (remount) {
      await p.run(() => document.querySelector('.nav.task[title^="Where do we"]').click())
      await until(p, () => document.querySelector('.title-l h1')?.innerText.startsWith('Where do we'), 'different chat')
      await p.run(() => document.querySelector('.side > .nav').click())
      await until(p, () => document.querySelector('.start textarea')?.value === 'Review the attached note', `same draft after returning (${action})`)
      if (action === 'return here') {
        await focus()
        await p.key('Enter')
        assert.equal(await p.run(() => window.starts.length), 0, 'remounted task must wait for the pending file')
        await p.run(() => window.finishPaste())
        await until(p, () => window.starts.length, 'return to same folder and send once')
        const starts = await p.run(() => window.starts)
        assert.equal(starts.length, 1)
        assert.equal(starts[0].account, account)
        assert.match(starts[0].files[0], /pending\.txt$/)
        continue
      }
    }
    let destination
    if (moving) {
      const before = await p.run(() => JSON.parse(localStorage['draft:new:destination']))
      assert.equal(before.account, 'acc-work')
      if (action.endsWith('personal')) {
        await p.run(() => document.querySelector('.box [aria-label^="Model:"]').click())
        await until(p, () => document.querySelector('[data-account=usual]'), 'usual account')
        await p.run(() => document.querySelector('[data-account=usual]').click())
        await until(p, () => document.querySelector('[data-account=usual][aria-checked=true]'), 'account changed')
        await p.key('Escape')
        await until(p, () => !document.querySelector('.models'), 'menu closed')
      } else {
        await p.run(() => document.querySelector('[aria-label="Folder: tidepool"]').click())
        await until(p, () => [...document.querySelectorAll('.menu .mi')].some(b => b.innerText.startsWith('docs-site')), 'second folder')
        await p.run(() => [...document.querySelectorAll('.menu .mi')].find(b => b.innerText.startsWith('docs-site')).click())
        await until(p, () => document.querySelector('[aria-label="Folder: docs-site"]'), 'new project before paste finishes')
      }
      destination = await p.run(() => JSON.parse(localStorage['draft:new:destination']))
      assert.ok(destination.project)
      assert.equal(destination.project === before.project, action.endsWith('personal'))
      assert.equal(destination.account, '', 'the destination uses the usual account')
      if (remount) {
        await focus()
        await p.key('a', { ctrl: true })
        await p.type('Unrelated docs task')
      }
      if (remount || delayed) {
        await focus()
        await p.key('Enter')
      }
    } else {
      await refresh(action)
      await until(p, () => /account is unavailable|isn’t signed in/i.test(document.querySelector('.start :is(.first-r.warn, .fr-a[data-agent=claude]:not([data-stand=ready]))')?.innerText), 'account unavailable before paste finishes')
    }
    assert.equal(await p.run(() => window.starts.length), 0)
    await p.run(() => window.finishPaste())
    if (moving) {
      const expected = remount ? 'Unrelated docs task' : 'Review the attached note'
      await until(p, () => window.starts.length || document.querySelector('[data-recovered-start]'), 'recovery or wrong send')
      assert.equal(await p.run(() => window.starts.length), 0, 'pending file must not be sent to a different account or project')
      await until(p, () => document.querySelector('[data-recovered-start]')?.textContent.includes('pending.txt'), 'separate file from first project')
      assert.match(await p.run(() => document.querySelector('[data-recovered-start] .rc-to').innerText), /tidepool.*Claude.*Work/)
      assert.equal(await p.run(() => window.starts.length), 0)
      assert.equal(await p.run(() => document.querySelector('.start textarea').value), expected)
      // "Adding a file" goes a moment after the file itself. A file that stayed in the box would never go.
      await until(p, () => !document.querySelector('.start .box .chip'), `no file left in the box (${action})`)
      assert.equal(await p.run(() => JSON.parse(localStorage['draft:starting']).some(d => d.files.some(f => f.endsWith('pending.txt')))), true)
      await focus()
      await p.key('Enter')
      await until(p, () => window.starts.length, 'explicit send after recovery')
      const starts = await p.run(() => window.starts)
      assert.equal(starts.length, 1)
      assert.equal(starts[0].project, destination.project)
      assert.equal(starts[0].account, '')
      assert.equal(starts[0].text, expected)
      assert.deepEqual(starts[0].files, [])
      continue
    }
    await until(p, () => window.starts.length || document.body.innerText.includes('Check the destination'), 'send outcome')
    const sent = await p.run(() => window.starts.map(r => [r.agent, r.account]))
    if (sent.length) {
      stale.push({ action, sent })
      continue
    }
    await until(p, () => document.querySelector('.start .box')?.innerText.includes('pending.txt'), 'attachment retained')
    assert.equal(await p.run(() => document.querySelector('.start textarea').value), 'Review the attached note')
    await refresh('restore')
    await until(p, () => !document.querySelector('.start :is(.first-r.warn, .fr-a[data-agent=claude]:not([data-stand=ready]))'), 'same account back')
    await focus()
    await p.key('Enter')
    await until(p, () => window.starts.length, 'retry after checking account')
    const starts = await p.run(() => window.starts)
    assert.equal(starts.length, 1)
    assert.equal(starts[0].agent, 'claude')
    assert.equal(starts[0].account, account)
    assert.equal(starts[0].text, 'Review the attached note')
    assert.equal(starts[0].files.length, 1)
    assert.match(starts[0].files[0], /pending\.txt$/)
  }
  // A file that finished saving before the folder change belongs to its chosen account.
  for (const removed of [false, true]) {
    await p.open('?full&still&accounts&copies')
    await until(p, () => document.querySelector('[aria-label="Folder: tidepool"]'), 'original folder')
    await p.run(() => document.querySelector('.box [aria-label^="Model:"]').click())
    await until(p, () => document.querySelector('[data-account=acc-work]'), 'Work account')
    await p.run(() => document.querySelector('[data-account=acc-work]').click())
    await until(p, () => document.querySelector('[data-account=acc-work][aria-checked=true]'), 'Work selected')
    await p.key('Escape')
    await until(p, () => !document.querySelector('.models'), 'menu closed')
    await focus()
    await p.type('Review the saved note')
    await p.run(() => window.dropFiles(['C:\\example\\work-note.txt']))
    await until(p, () => localStorage['draft:new:files']?.includes('work-note.txt') &&
      JSON.parse(localStorage['draft:new:destination'] || '{}').account === 'acc-work', 'Work attachment saved')
    await p.open('?full&still&accounts&copies&keep', true)
    await until(p, () => document.querySelector('.start .box')?.innerText.includes('work-note.txt') &&
      document.querySelector('[aria-label="Folder: tidepool"]'), 'saved attachment restored')
    await p.run(() => {
      window.starts = []
      window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.starts.push(r.args) }
    })
    const before = await p.run(() => JSON.parse(localStorage['draft:new:destination']))
    assert.equal(before.account, 'acc-work')
    await p.run(() => document.querySelector('[aria-label="Folder: tidepool"]').click())
    await until(p, () => [...document.querySelectorAll('.menu .mi')].some(b => b.innerText.startsWith('docs-site')), 'second folder')
    await p.run(() => [...document.querySelectorAll('.menu .mi')].find(b => b.innerText.startsWith('docs-site')).click())
    await until(p, () => document.querySelector('[aria-label="Folder: docs-site"]'), 'folder changed')
    const after = await p.run(() => JSON.parse(localStorage['draft:new:destination']))
    assert.ok(after.project && after.project !== before.project)
    assert.equal(after.account, 'acc-work', 'a folder switch must not silently reroute a saved file')
    if (removed) {
      await refresh('remove work')
      await until(p, () => /account is unavailable/i.test(document.querySelector('.start :is(.first-r.warn, .fr-a[data-agent=claude]:not([data-stand=ready]))')?.innerText), 'missing Work account')
    }
    assert.deepEqual(await p.run(() => window.starts), [])
    await focus()
    await p.key('Enter')
    if (removed) await until(p, () => document.querySelector('.start textarea')?.value === 'Review the saved note', 'draft stays')
    else await until(p, () => window.starts.length, 'explicit send')
    assert.deepEqual(await p.run(() => window.starts.map(a => [a.project, a.agent, a.account, a.files])), removed ? [] : [[after.project, 'claude', 'acc-work', ['C:\\example\\work-note.txt']]])
  }
  assert.deepEqual(p.errors, [])
  assert.deepEqual(stale, [], 'an unavailable account must stop a send waiting for an attachment')
})
