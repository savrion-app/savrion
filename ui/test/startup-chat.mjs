import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

// Simulate idle time before the engine answers and none once the user begins typing.
function earlyIdle() {
  window.sends = 0
  window.heard = r => { if (r.cmd === 'task.start') window.sends++ }
  const pending = new Map()
  let id = 0
  window.requestIdleCallback = f => {
    const key = ++id
    pending.set(key, f)
    if (!document.querySelector('.start textarea') && !location.search.includes('keep')) {
      queueMicrotask(() => {
        if (pending.delete(key)) f({ didTimeout: false, timeRemaining: () => 10 })
      })
    }
    return key
  }
  window.cancelIdleCallback = key => pending.delete(key)
  new MutationObserver(() => {
    if (!window.readyAt && document.querySelector('.start .box textarea')) window.readyAt = performance.now()
  }).observe(document, { childList: true, subtree: true })
}

await withEdge(async p => {
  await p.size(1440, 900)
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: '(' + earlyIdle.toString() + ')()' })
  await p.open('?empty&still')
  await until(p, 'window.readyAt', 'first composer')
  await p.run(() => document.querySelector('.start textarea').focus())
  await p.type('Check this example')
  await until(p, "document.querySelector('.start textarea')?.value === 'Check this example'", 'first input')
  await p.key('Enter')
  const chat = 'document.querySelector(".title-l h1") && document.querySelector(".chat .box textarea")'
  await until(p, chat, 'first send without idle time')
  assert.equal(await p.run(() => window.sends), 1)
  // Whatever asks for it: a menu that is always drawn once pulled the whole chat in before the first message box.
  const early = await p.run(() => performance.getEntriesByType('resource').filter(r => /\/(chat|chat-history|chat-more|rowview|panelview|task-title)-[\w-]+\.js$/.test(r.name) && r.startTime < window.readyAt).map(r => r.name.split('/').at(-1)))
  assert.deepEqual(early, [], 'no code of a chat is asked for before the first message box')
  const title = await p.run(() => performance.getEntriesByType('resource').find(r => /\/task-title-.*\.js$/.test(r.name))?.startTime - window.readyAt)
  assert.ok(title >= 0, 'chat title should load on demand after the first composer appears, got ' + title + ' ms')
  // The message box can now be ready before history finishes loading.
  await until(p, () => document.querySelector('.chat [data-chat]'), 'first history without idle time')
  const chatLoad = await p.run(() => performance.getEntriesByType('resource').find(r => /\/chat-[\w-]+\.js$/.test(r.name))?.startTime - window.readyAt)
  assert.ok(chatLoad >= 0, 'chat history should load on demand after the first composer appears, got ' + chatLoad + ' ms')
  await p.open('?full&still')
  await until(p, 'document.querySelector(".nav.task[title^=Upgrade]")', 'existing task')
  await p.run(() => document.querySelector('.nav.task[title^=Upgrade]').click())
  await until(p, chat, 'existing chat')
  // The world snapshot is debounced. Reopen only after this task is saved, as in follow.mjs.
  await until(p, `localStorage.view?.includes('"chat"') && localStorage.world?.includes(JSON.parse(localStorage.view).task)`, 'chat saved for reload')
  const name = await p.run(() => document.querySelector('.title-l h1').innerText)
  await p.open('?full&still&keep', true)
  await until(p, chat, 'restored chat without idle callbacks')
  assert.equal(await p.run(() => document.querySelector('.title-l h1').innerText), name)
  assert.deepEqual(p.errors, [])
  console.log('ok  Typing, first send and restored chat work without a background preload.')
})
