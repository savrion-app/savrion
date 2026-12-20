// A failed paste must cancel the Enter waiting on it, including after a task switch.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

const modes = process.argv[2] ? [process.argv[2]] : ['offline', 'read', 'overlap', 'abort']
await withEdge(async p => {
  await p.size(1440, 900)
  const task = async name => {
    await p.run(name => [...document.querySelectorAll('.nav.task')].find(b => b.title.startsWith(name)).click(), name)
    await until(p, () => document.activeElement?.matches('.chat .box textarea'), 'ready editor')
    await until(p, 'document.querySelector(".title h1")?.innerText.startsWith(' + JSON.stringify(name) + ')', name)
  }
  for (const mode of modes) {
    await p.open('?full&still')
    await until(p, () => document.documentElement.dataset.parts !== undefined, 'loaded')
    await task('Where do')
    await p.type('Review both files')
    if (mode !== 'overlap') {
      await p.run(() => window.dropFiles(['C:\\sample\\first.txt']))
      await until(p, () => document.querySelector('.chat .box')?.innerText.includes('first.txt'), 'existing file')
    }
    await p.run(mode => {
      window.sent = []
      window.heard = r => {
        if (r.cmd === 'task.send') sent.push(r.args)
        if (r.cmd === 'file.keep' && (mode === 'offline' || (mode === 'overlap' && r.args.name === 'second.txt'))) {
          const clone = window.structuredClone
          window.structuredClone = (data, options) => {
            const reply = clone(data, options)
            if (reply.t === 'reply' && reply.id === r.id) {
              window.structuredClone = clone
              reply.result = { err: { kind: 'offline', text: 'Lost connection while saving a file', detail: null } }
              mode = 'done'
              window.failedSecond = true
            }
            return reply
          }
        }
      }
      const read = FileReader.prototype.readAsDataURL
      FileReader.prototype.readAsDataURL = function(file) {
        FileReader.prototype.readAsDataURL = read
        window.complete = () => mode === 'read' || mode === 'abort' ? this.dispatchEvent(new Event(mode === 'read' ? 'error' : 'abort')) : read.call(this, file)
      }
      window.paste = (name = 'second.txt') => {
        const input = document.querySelector('.chat .box textarea')
        input.focus()
        const data = new DataTransfer()
        data.items.add(new File(['sample'], name, { type: 'text/plain' }))
        input.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
      }
      paste(mode === 'overlap' ? 'first.txt' : 'second.txt')
    }, mode)
    await until(p, () => window.complete && document.querySelector('.chat .box').innerText.includes('Adding a file'), 'waiting for paste')
    await task('Upgrade')
    await task('Where do')
    await until(p, () => document.querySelector('.chat .box').innerText.includes('Adding a file'), 'pending file restored')
    await p.key('Enter')
    assert.equal(await p.run(() => sent.length), 0)
    if (mode === 'overlap') {
      // File A still blocks the original Enter. File B comes and goes entirely inside that wait.
      await p.run(() => paste())
      await until(p, () => window.failedSecond, 'second save failed before first finished')
      assert.equal(await p.run(() => document.querySelector('.chat .box').innerText.includes('Adding a file')), true)
      assert.equal(await p.run(() => sent.length), 0)
    }
    await p.run(() => { complete() })
    await until(p, () => !document.querySelector('.chat .box')?.innerText.includes('Adding a file'), 'failed save settled')
    await until(p, () => document.body.innerText.includes('Check your message before sending again'), 'send stopped at the failed attachment')
    assert.equal(await p.run(() => sent.length), 0, 'must not send a partial request')
    assert.equal(await p.run(() => document.querySelector('.chat .box textarea').value), 'Review both files')
    assert.equal(await p.run(() => document.querySelector('.chat .box').innerText.includes('first.txt')), true)
    await p.run(() => window.restart())
    await until(p, () => document.querySelector('.chat .box textarea')?.value === 'Review both files', 'draft after reconnect')
    await p.run(() => paste())
    await until(p, () => document.querySelector('.chat .box').innerText.includes('second.txt'), 'retry pasted')
    assert.equal(await p.run(() => sent.length), 0, 'retrying the paste does not send the message')
    await p.key('Enter')
    await until(p, () => sent.length, 'explicit send after retry')
    assert.deepEqual(await p.run(() => sent.map(a => [a.text, a.files.map(f => f.split('\\').pop())])), [['Review both files', ['first.txt', 'second.txt']]])
    assert.deepEqual(p.errors, [])
    console.log('ok  attachment failure after task switch', mode)
  }
})
