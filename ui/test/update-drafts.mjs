// An update can arrive while a paste is being saved, including in a detached chat.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  await p.size(1160, 810)
  const open = async (q, keep = false) => {
    await p.open(q + (keep ? '&keep' : ''), keep)
    await until(p, () => document.querySelector('.box textarea') && typeof window.askTyped === 'function', 'the composer and updates')
    // The updates listener loads after the composer, especially in a detached window.
    await until(p, () => {
      window.askTyped(0)
      return window.updatesAsked.some((w) => w.probe === 0)
    }, 'the update listener')
  }
  let next = 0
  const probe = async () => {
    const n = ++next
    await p.run((id) => window.askTyped(id), n)
    await until(p, 'updatesAsked.some(w => w.probe === ' + n + ')', 'a reply to the restart check')
    return p.run((id) => window.updatesAsked.find((w) => w.probe === id), n)
  }
  // Pause only the synthetic paste. No clipboard access, timeouts or real files.
  const paste = async (file) => {
    await p.run((file) => {
      const read = FileReader.prototype.readAsDataURL
      FileReader.prototype.readAsDataURL = function (blob) {
        FileReader.prototype.readAsDataURL = read
        window.complete = () => read.call(this, blob)
      }
      const data = new DataTransfer(), sample = 'pending draft '.repeat(5000)
      if (file) data.items.add(new File([sample], 'sample-attachment.txt', { type: 'text/plain' }))
      else data.setData('text/plain', sample)
      document.querySelector('.box textarea').dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
    }, file)
    await until(p, () => window.complete && document.querySelector('.box')?.innerText.includes('Adding a file'), 'the pending paste')
  }
  const main = '?empty&fake&newversion', chats = '?full&still&newversion'
  await open(chats)
  const detached = chats + '&chat=' + await p.run(() => document.querySelector('.nav.task').dataset.key)
  for (const q of [main, detached]) {
    await open(q)
    assert.equal(!!(await probe()).saving, false)
    await paste(q === main)
    const busy = await probe()
    assert.equal(busy.now, false, 'a paste handled as a file does not type into the box')
    assert.equal(busy.saving, true, 'wait for the paste even if there is no draft in storage')
    await p.run(() => window.complete())
    await until(p, () => document.querySelector('.box .chip') && !document.querySelector('.box').innerText.includes('Adding a file'), 'the file in the composer')
    const done = await probe()
    assert.equal(!!done.saving, false)
    assert.equal(done.any, true, 'the draft was saved before the restart check passed')
    await open(q, true)
    await until(p, () => document.querySelector('.box .chip'), 'the attachment after a restart')
  }
  // The paste keeps running even when its composer is gone.
  await open(chats)
  await p.run(() => [...document.querySelectorAll('.side .nav')].find((b) => b.innerText.startsWith('New task')).click())
  await until(p, () => document.querySelector('.start .box textarea'), 'a fresh task in a populated window')
  await paste(false)
  await p.run(() => [...document.querySelectorAll('.side .nav')].find((b) => b.innerText.startsWith('Overview')).click())
  await until(p, () => document.querySelector('.ov') && !document.querySelector('.box textarea'), 'the composer to unmount')
  assert.equal((await probe()).saving, true)
  await p.run(() => window.complete())
  await until(p, () => localStorage.getItem('draft:new:files')?.includes('pasted-text.txt'), 'the paste saved in the background')
  assert.equal(!!(await probe()).saving, false)
  // A file path that didn't fit must still block restart. Retry on the next probe.
  await open(main)
  await paste(false)
  await p.run(() => {
    const set = Storage.prototype.setItem
    Storage.prototype.setItem = function (k, v) {
      if (k.endsWith(':files')) throw new DOMException('Full', 'QuotaExceededError')
      set.call(this, k, v)
    }
    window.restoreSpace = () => { Storage.prototype.setItem = set }
    window.complete()
  })
  await until(p, () => document.querySelector('.box .chip')?.innerText.includes('Pasted text'), 'the paste before storage fills up')
  assert.equal((await probe()).saving, true)
  await p.run(() => window.restoreSpace())
  const recovered = await probe()
  assert.equal(!!recovered.saving, false)
  assert.equal(recovered.any, true)
  assert.deepEqual(p.errors, [])
})
console.log('Update checks wait for pasted files and long text')
