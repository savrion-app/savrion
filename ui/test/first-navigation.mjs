import assert from 'node:assert/strict'
import { withEdge, until, wait } from './edge.mjs'

// A task can be acknowledged before the chat controls finish loading.
await withEdge(async p => {
  await p.size(1440, 900)
  await p.cdp('Network.enable')
  await p.cdp('Network.setCacheDisabled', { cacheDisabled: true })
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `
    window.requestIdleCallback = () => 1
    window.sends = []
    window.heard = r => { if (r.cmd === 'task.start' || r.cmd === 'task.send') sends.push(r.args.text) }
  ` })
  p.slow(/[\\/]task-title-[\w-]+\.js$/)
  await p.open('?empty&still')
  await until(p, () => document.activeElement?.matches('.start textarea'), 'new task')
  await p.type('Open a chat')
  await p.key('Enter')
  await until(p, () => document.querySelector('.nav.task') && document.activeElement?.matches('.box.waits textarea'), 'chat acknowledged while the follow-up editor is open')
  const deadline = Date.now() + 10000
  while (!p.held() && Date.now() < deadline) await wait(25)
  assert.ok(p.held(), 'the chat controls request must actually be stalled')
  assert.ok(await p.run(() => document.activeElement?.matches('.box.waits textarea')))
  await p.type('Keep this follow-up')
  assert.equal(await p.run(() => document.querySelector('.box.waits textarea').value), 'Keep this follow-up')
  p.slow()
  await until(p, () => document.querySelector('.chat [data-chat]') && document.querySelector('.chat .box:not(.waits) textarea'), 'chat ready')
  assert.equal(await p.run(() => document.querySelector('.chat textarea').value), 'Keep this follow-up')
  assert.deepEqual(await p.run(() => sends), ['Open a chat'])
  assert.deepEqual(p.errors, [])
})
