// Set SAVRION_DEMO to an absolute check52 demo folder. No agent or network account is involved.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

// 90783, second viewport, step 40. Original hit Agents. Replay hit Support.
for (const [label, ready] of [['Agents', 'Check again'], ['Support', 'Savrion is free and open source']]) await withEdge(async p => {
  await p.size(900, 640)
  await p.cdp('Network.enable')
  await p.cdp('Network.setCacheDisabled', { cacheDisabled: true })
  p.slow(label === 'Agents' ? /[\\/]set-agents-[\w-]+\.js$/ : /[\\/]set-support-[\w-]+\.js$/)
  await p.open('?full&still')
  await until(p, () => document.querySelector('.side-b .nav') && document.querySelector('.box textarea'), 'task screen')
  await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
  await until(p, () => document.querySelector('aside[aria-label="Settings"] .side-l .nav'), 'settings')
  await p.run(name => [...document.querySelectorAll('.side-l .nav')].find(x => x.innerText.trim() === name).click(), label)
  const end = Date.now() + 25000
  while (!p.held() && Date.now() < end) await wait(25)
  assert.ok(p.held(), label + ' must actually be stalled')
  await until(p, `document.querySelector('.set-t h1')?.innerText === ${JSON.stringify(label)}`, label + ' heading')
  await p.key('b', { ctrl: true })
  await until(p, () => !document.querySelector('.side') && document.querySelector('.show-side'), 'sidebar hidden')
  const during = await p.run(() => ({ page: document.querySelector('.set-page').innerText.trim(), screen: document.body.innerText }))
  p.slow()
  await until(p, `document.querySelector('.set-page')?.innerText.includes(${JSON.stringify(ready)})`, label + ' usable after the file arrives')
  assert.deepEqual(p.errors, [])
  assert.ok(during.page.length && during.screen.length > 20, 'empty ' + label + ' while loading ' + JSON.stringify(during))
})
