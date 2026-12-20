// A request waiting for an attachment cannot keep a stale helper choice.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  const click = selector => p.run(s => document.querySelector(s).click(), selector)
  const menu = async () => {
    await click('.box [aria-label^="Model:"]')
    await until(p, () => document.querySelector('.menu.models'), 'model menu')
  }
  const close = async () => {
    await p.key('Escape')
    await until(p, () => !document.querySelector('.menu.models'), 'closed')
  }
  const stale = []
  for (const reason of ['removed', 'changed', 'main']) {
    await p.open('?empty&still&fake')
    await until(p, () => document.querySelector('.start textarea'), 'new task')
    await p.run(() => {
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const result = copy(value, options)
        if (result.t === 'snapshot') {
          const fake = result.snapshot.agents.find(a => a.kind === 'fake')
          fake.models = [{ id: 'fake', name: 'Recording', default: true, efforts: [] }]
          if (!window.removed) fake.models.push({ id: 'fake-effort', name: 'Other recording', default: false, efforts: [] })
          fake.subagent_models = fake.models.map(m => m.id)
        }
        return result
      }
      window.calls = []
      window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.calls.push(r) }
      window.restart()
    })
    await until(p, () => document.querySelector('[aria-label^="Model:"]')?.innerText.includes('Recording'), 'recording selected')
    await menu()
    await click('[data-subagent-model="fake-effort"]')
    await until(p, () => document.querySelector('[data-subagent-model="fake-effort"][aria-checked=true]'), 'helper chosen')
    await close()
    await p.run(() => document.querySelector('.start textarea').focus())
    await p.type('Review the attached note')
    await p.run(() => {
      const read = FileReader.prototype.readAsDataURL
      FileReader.prototype.readAsDataURL = function (file) {
        if (file.name !== 'pending.txt') return read.call(this, file)
        FileReader.prototype.readAsDataURL = read
        window.finishPaste = () => read.call(this, file)
      }
      const data = new DataTransfer()
      data.items.add(new File(['sample'], 'pending.txt', { type: 'text/plain' }))
      document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
    })
    await until(p, () => window.finishPaste && document.querySelector('.box').innerText.includes('Adding a file'), 'pending attachment')
    await p.key('Enter')
    await menu()
    if (reason === 'removed') {
      await p.run(() => { window.removed = true; window.restart() })
      await until(p, () => document.querySelector('[data-subagent-model=""][aria-checked=true]') && !document.querySelector('[data-subagent-model="fake-effort"]'), 'revoked choice')
    } else if (reason === 'main') {
      await p.run(() => [...document.querySelectorAll('.menu.models [role=option]')].find(x => x.innerText.includes('Other recording')).click())
      await until(p, () => document.querySelector('.box [aria-label^="Model:"]')?.innerText.includes('Other recording'), 'new main model')
    } else {
      await click('[data-subagent-model="fake"]')
      await until(p, () => document.querySelector('[data-subagent-model="fake"][aria-checked=true]'), 'different choice')
    }
    await close()
    assert.equal(await p.run(() => window.calls.length), 0)
    await p.run(() => window.finishPaste())
    await until(p, () => window.calls.length || document.body.innerText.includes('Check the subagent model') || document.body.innerText.includes('Check the destination'), 'send outcome')
    const sent = await p.run(() => window.calls.map(r => r.args.subagent_model ?? null))
    if (sent.length) {
      stale.push({ reason, sent })
      continue
    }
    await until(p, () => document.querySelector('.start .box')?.innerText.includes('pending.txt'), 'attachment retained')
    assert.equal(await p.run(() => document.querySelector('.start textarea').value), 'Review the attached note')
    await p.run(() => document.querySelector('.start textarea').focus())
    await p.key('Enter')
    await until(p, () => window.calls.length, 'retry after checking the model')
    const calls = await p.run(() => window.calls.map(r => r.args))
    assert.equal(calls.length, 1)
    assert.equal(calls[0].subagent_model ?? null, reason === 'removed' ? null : reason === 'main' ? 'fake-effort' : 'fake')
    if (reason === 'main') assert.equal(calls[0].model, 'fake-effort')
    assert.equal(calls[0].text, 'Review the attached note')
    assert.equal(calls[0].files.length, 1)
    assert.match(calls[0].files[0], /pending\.txt$/)
  }
  assert.deepEqual(p.errors, [])
  assert.deepEqual(stale, [], 'changing a helper choice during a paste must leave the message unsent')
})
