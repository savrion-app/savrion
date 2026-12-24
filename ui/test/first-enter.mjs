// The first Enter of a new task empties the box at the press. What you type right after it is the next message, whole, also on a slow computer.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  // Real keys, one after the other, as fast as somebody types.
  const letters = async (t) => { for (const c of t) { await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: c, text: c }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: c }); await wait(30) } }
  for (const [where, rate] of [['New task', 1], ['New task on a slow computer', 8]]) {
    await p.size(1200, 800); await p.open('?full&still')
    await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen')
    await until(p, () => document.activeElement?.matches('.start:not(.leaving) textarea'), 'the box')
    // The file that takes the first message is there before anybody presses Enter. If it never comes, the words below say what went wrong.
    await until(p, () => performance.getEntriesByType('resource').some((e) => /follow-start/.test(e.name) && e.responseEnd), 'the file of the first message', 60_000).catch(() => {})
    await p.run(() => {
      const enqueue = window.queueMicrotask.bind(window), held = []; let hold = true; window.sentNow = []
      window.queueMicrotask = (fn) => { if (hold && window.sentNow.length && String(fn).includes('structuredClone')) held.push(fn); else enqueue(fn) }
      window.heard = (r) => { if (r.cmd === 'task.start' || r.cmd === 'task.send') window.sentNow.push(r.args.text) }
      window.answer = () => { hold = false; for (const f of held.splice(0)) enqueue(f) }
    })
    await p.type('First words'); p.slow(/follow-start/); await p.cdp('Emulation.setCPUThrottlingRate', { rate })
    await p.key('Enter'); await letters('Second words')
    p.slow(); await until(p, () => window.sentNow.length, `${where}: the first message goes`, 60_000)
    assert.deepEqual(await p.run(() => window.sentNow), ['First words'], `${where}: the first message has only its own words`)
    // The engine answers only now, and the chat opens with your words in its own box. Lost words never come, so this waits long.
    await p.run(() => window.answer()); await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 })
    await until(p, () => !document.querySelector('.box.waits') && document.activeElement?.matches('.dock .box textarea') && document.activeElement.value === 'Second words', `${where}: the next words whole in the box of the chat`, 60_000)
    await p.key('Enter'); await until(p, () => window.sentNow.length > 1, `${where}: the second message goes`, 60_000)
    assert.deepEqual(await p.run(() => window.sentNow), ['First words', 'Second words'], where)
    console.log(`${where}: both messages whole`)
  }
})
