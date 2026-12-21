// Reload or run out of storage before the engine confirms a message.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  await p.size(1440, 900)
  const box = () => document.querySelector('.box textarea')?.value
  const faults = []
  // A reply from the previous page must not be mistaken for a new request.
  const request = async () => {
    await p.open('?empty&still')
    await until(p, () => document.activeElement?.matches('.box textarea'), 'new chat')
    await p.run(() => { window.heard = (r) => { if (r.cmd === 'task.start') window.request = r.id } })
    await p.type('first request')
    await p.key('Enter')
    await until(p, () => window.request, 'sent request')
    await until(p, () => document.querySelector('.chat > .dock .box:not(.waits) textarea') && !localStorage.getItem('draft:new'), 'confirmed first message clears its draft')
    return p.run(() => window.request)
  }
  const one = await request(), two = await request()
  if (Math.abs(one - two) < 1000) faults.push('overlapping request numbers after restart')
  await p.open('?empty&refuse')
  await until(p, () => document.activeElement?.matches('.box textarea'), 'new chat')
  await p.run(() => {
    window.dropFiles(['C:\\sample\\note.txt'])
    // Keep the delayed refusal pending across navigation, even on a busy machine.
    const later = window.setTimeout
    window.heard = (r) => {
      if (r.cmd === 'task.start') {
        window.started = r.args
        window.setTimeout = (f, ms, ...args) => later(f, ms === 600 ? 60000 : ms, ...args)
      }
    }
  })
  await until(p, () => document.querySelector('.box .chip'), 'attachment')
  await p.type('keep this message')
  await p.key('Enter')
  await until(p, () => window.started?.files.length && document.activeElement?.matches('.box.waits textarea'), 'sending')
  await p.type('keep this follow-up')
  await p.open('?empty&still&keep', true)
  await until(p, () => document.querySelector('.box textarea'), 'new chat after restart')
  // The first message may have started the task, so it is kept aside in a card with its file, never put back to go twice
  // (first-crash.mjs). The box keeps the follow-up.
  if (await p.run(box) !== 'keep this follow-up') faults.push('lost the follow-up during send')
  await until(p, () => document.querySelector('[data-recovered-start]'), 'recovery card').catch(() => faults.push('lost the message during send'))
  if (!await p.run(() => [...document.querySelectorAll('[data-recovered-start] textarea')].some((e) => e.value === 'keep this message'))) faults.push('lost the message during send')
  if (!await p.run(() => [...document.querySelectorAll('[data-recovered-start] .chip-m')].some((e) => e.textContent.includes('note.txt')))) faults.push('lost the attachment')

  await p.open('?full&still')
  await until(p, () => document.documentElement.dataset.parts !== undefined, 'the screens')
  await p.run(() => {
    const set = Storage.prototype.setItem
    window.restore = () => { Storage.prototype.setItem = set }
    Storage.prototype.setItem = function (key, value) {
      if (key.startsWith('draft:')) throw new DOMException('Full', 'QuotaExceededError')
      return set.call(this, key, value)
    }
    window.unsent('Where do we', 'preserve this return')
  })
  if (await p.run(() => Object.keys(localStorage).some((k) => k.startsWith('unsent:')))) faults.push('marked an unsaved return as saved')
  await p.run(() => { window.restore(); window.unsent('Where do we', 'next return') })
  if (!await p.run(() => Object.values(localStorage).includes(JSON.stringify('preserve this return\nnext return')))) faults.push('skipped an earlier failed return')

  await p.open('?full&still&refuse')
  await until(p, () => document.documentElement.dataset.parts !== undefined, 'the screens')
  await p.run(() => {
    document.querySelector('.nav.task[title^="Where do we"]').click()
    window.heard = ({ cmd }) => {
      if (cmd !== 'task.send') return
      const later = window.setTimeout
      window.setTimeout = (f, ms, ...args) => {
        if (ms !== 600) return later(f, ms, ...args)
        window.setTimeout = later
        window.refuse = f
      }
    }
  })
  await until(p, () => document.activeElement?.matches('.chat .box textarea'), 'chat ready')
  await p.type('pending')
  await p.key('Enter')
  await until(p, () => window.refuse && !document.querySelector('.box textarea').value, 'unacknowledged message')
  await p.type('later draft')
  await until(p, () => Object.values(localStorage).includes(JSON.stringify('pending\nlater draft')), 'both drafts recoverable')
  await p.run(() => window.refuse())
  // A refused message stays in the chat with Retry (chat-states.mjs); the box keeps only what came after it. Nothing is lost or doubled.
  await until(p, () => document.querySelectorAll('.me.unsent').length === 1 && document.querySelector('.me.unsent').innerText.startsWith('pending') && document.querySelector('.box textarea').value === 'later draft', 'the refused message in the chat, the later draft in the box')
  assert.ok(await p.run(() => Object.keys(localStorage).some((k) => k.startsWith('notsent:') && JSON.parse(localStorage.getItem(k)).some((m) => m.text === 'pending'))), 'the refused message is kept for a restart')
  assert.ok(await p.run(() => Object.values(localStorage).includes(JSON.stringify('later draft'))), 'the later draft is kept')

  // The main page is still waiting for a reply when the same chat returns from its own window.
  await p.run(() => { delete window.refuse; document.querySelector('.box textarea').focus() })
  await p.key('Enter')
  await until(p, () => window.refuse && !document.querySelector('.box textarea').value, 'second send pending')
  await p.key('n', { ctrl: true, shift: true })
  await until(p, () => window.asked.some((r) => r.do === 'open') && !document.querySelector('.title h1')?.innerText.startsWith('Where do'), 'chat moved out')
  const expected = 'later draft\nadded in the other window'
  const draftKey = await p.run(() => 'draft:' + window.asked.find((r) => r.do === 'open').task)
  assert.equal(await p.run((k) => JSON.parse(localStorage.getItem(k)), draftKey), 'later draft')
  await p.run((key, text) => {
    window.fromWindow({ is: 'list', all: [] })
    window.fromWindow({ is: 'left', task: key.slice(6), then: 'open', draft: {
      [key]: JSON.stringify(text), [key + ':files']: JSON.stringify(['C:\\sample\\roundtrip.txt']),
    } })
  }, draftKey, expected)
  await until(p, () => document.querySelector('.title h1')?.innerText.startsWith('Where do') && document.querySelector('.chat .box textarea'), 'same chat back')
  if (await p.run(box) !== expected) faults.push('ignored the draft returned by the other window')
  await p.run(() => { window.refuse(); return new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(true)))) })
  if (await p.run(box) !== expected || !await p.run((k) => JSON.parse(localStorage.getItem(k)) === document.querySelector('.box textarea').value && localStorage.getItem(k + ':files')?.includes('roundtrip.txt'), draftKey)) faults.push('late reply replaced the latest draft or its file')

  // The attachment itself is already saved. A second copy of its text may not fit.
  await p.open('?empty&still')
  await until(p, () => document.activeElement?.matches('.box textarea'), 'new chat')
  await p.run(() => {
    const set = Storage.prototype.setItem
    Storage.prototype.setItem = function (key, value) {
      if (key.endsWith(':texts')) throw new DOMException('Full', 'QuotaExceededError')
      return set.call(this, key, value)
    }
    window.heard = ({ cmd, args }) => { if (cmd === 'task.start') window.filesSent = args.files }
    const d = new DataTransfer()
    d.setData('text/plain', 'x'.repeat(25000))
    document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }))
  })
  await until(p, () => document.querySelector('.box .chip'), 'pasted text file')
  await p.key('Enter')
  await until(p, () => window.filesSent || document.body.innerText.includes('couldn’t save this draft'), 'send outcome')
  if (!await p.run(() => window.filesSent?.length === 1)) faults.push('blocked a saved paste because a second copy would not fit')

  // The file reply can settle before React repaints the "Adding a file" chip.
  await p.open('?empty&still')
  await until(p, () => document.activeElement?.matches('.start .box textarea') && document.documentElement.dataset.parts !== undefined, 'ready to paste')
  await p.run(() => {
    window.sentPastes = []
    window.heard = ({ cmd, args }) => {
      if (cmd === 'task.start') window.sentPastes.push(args.files)
      if (cmd === 'file.keep') {
        const press = n => n ? queueMicrotask(() => press(n - 1)) :
          document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
        press(20)
      }
    }
    const data = new DataTransfer()
    data.setData('text/plain', 'paste'.repeat(5000))
    document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
  })
  // The first send of a new task can wait for its editor script, on a busy computer for a while. Then a second send would show.
  await until(p, () => window.sentPastes.length, 'sent')
  await wait(500)
  assert.deepEqual(await p.run(() => window.sentPastes.map(files => files.length)), [1], 'Enter while the file chip updates sends the attachment once')

  // Finishing a paste after switching away and back must use the live draft.
  await p.open('?full&still')
  await until(p, () => document.documentElement.dataset.parts !== undefined, 'the screens')
  const task = async (name) => {
    await p.run((name) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(name)).click(), name)
    await until(p, `document.querySelector('.title h1')?.innerText.startsWith('${name}') && document.activeElement?.matches('.chat .box textarea')`, name)
  }
  await task('Where do')
  await p.type('before')
  await p.run(() => {
    const read = FileReader.prototype.readAsDataURL
    FileReader.prototype.readAsDataURL = function (file) {
      FileReader.prototype.readAsDataURL = read
      window.finishPaste = () => read.call(this, file)
    }
    const d = new DataTransfer()
    d.setData('text/plain', 'later'.repeat(5000))
    document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }))
  })
  await task('Upgrade')
  await task('Where do')
  await p.run(() => document.activeElement.select())
  await p.type('newer draft')
  await p.run(() => window.finishPaste())
  await until(p, () => Object.values(localStorage).some((v) => v.includes('pasted-text.txt')), 'late attachment saved')
  if (!await p.run(() => document.querySelector('.box .chip') && Object.values(localStorage).includes(JSON.stringify('newer draft')))) faults.push('late paste overwrote the new draft or missed its box')
  assert.deepEqual(p.errors, [])
  assert.deepEqual(faults, [])
})
