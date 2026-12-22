// A chat you leave takes its page with it: what the browser holds doesn't grow with every chat you open or make.
// It counts elements and listeners after a collection, because megabytes go up and down with the graphics driver.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  await p.size(1440, 900); await p.open('?full&still'); await until(p, `document.querySelectorAll('.nav.task').length > 5`, 'the chats'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'the screens')
  const count = async () => {
    await wait(700)
    for (let i = 0; i < 3; i++) { await p.cdp('HeapProfiler.collectGarbage'); await wait(80) }
    const c = await p.cdp('Memory.getDOMCounters')
    return { nodes: c.nodes, listeners: c.jsEventListeners, live: await p.run(`(() => { let n = 0; for (const w = document.createTreeWalker(document); w.nextNode();) n++; return n })()`) }
  }
  const open = async (k, ms) => { await p.run(`document.querySelector('.nav.task[data-key="${k}"]').click()`); await until(p, `document.querySelector('.nav.task.on')?.dataset.key === '${k}' && !!document.querySelector('[data-chat] .row')`, 'the chat ' + k, ms); await wait(60) }
  const fresh = async () => { await p.key('n', { ctrl: true }); await until(p, `!!document.querySelector('.start textarea')`, 'New task'); await wait(60) }
  /// Every chat once, with New task in between, and back to the first one.
  const round = async () => { for (const k of keys) { await open(k); await fresh() } await open(keys[0]) }
  // The recording also has rows that open something else than a chat. Those don't count here.
  const keys = []
  for (const k of await p.run(`[...document.querySelectorAll('.nav.task')].map((e) => e.dataset.key)`)) { if (keys.length === 10) break; try { await open(k, 2500); keys.push(k) } catch { console.log('not a chat with messages:', k) } }
  assert.ok(keys.length > 8, 'more chats than the eight that stay at hand')
  // The first rounds read what is read once: files, menus, the eight chats that stay at hand.
  await round(); await round()
  const before = await count(); for (let i = 0; i < 3; i++) await round()
  const after = await count(), opened = keys.length * 3
  console.log(`${opened} chats opened and left:`, JSON.stringify(before), '->', JSON.stringify(after))
  const kept = (a, b) => (b.nodes - b.live) - (a.nodes - a.live)
  // One page of a chat is hundreds of elements. A few loose ones may come and go.
  assert.ok(kept(before, after) < opened * 5, `${kept(before, after)} elements of left chats stay in memory after ${opened} chats`)
  assert.ok(after.listeners - before.listeners < opened, `${after.listeners - before.listeners} listeners stay after ${opened} chats`)

  // The count must see a page that something holds on to, or the lines above would prove nothing.
  await p.run(`window.held = []; new MutationObserver((l) => { for (const m of l) for (const n of m.removedNodes) window.held.push(n) }).observe(document.getElementById('root'), { childList: true, subtree: true })`)
  await round(); const held = await count(); console.log('one round while the test itself holds on:', JSON.stringify(held))
  assert.ok(kept(after, held) > keys.length * 5 * 3, 'the count sees pages that are held')
  assert.deepEqual(p.errors, [])
  console.log('left chats leave nothing behind')
})
