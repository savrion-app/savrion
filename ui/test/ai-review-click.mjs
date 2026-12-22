// A second opinion by an agent: choose who looks, the list, a line in the code, Fix this, Ignore with Undo, Fix all, Stop, and an answer without a list.
// Run it with a demo build: SAVRION_DEMO=<folder> node test/ai-review-click.mjs
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify
await withEdge(async (p) => {
  const there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms), text = (s) => p.run(`document.querySelector(${str(s)})?.innerText ?? ''`)
  const spot = (s, t = null) => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].find((x) => x.checkVisibility() && (${str(t)} === null || (x.ariaLabel || x.innerText || '').trim().startsWith(${str(t)}))); if (!e) throw new Error('Not there: ' + ${str(s + ' ' + t)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
  const mouse = (type, x, y, more = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1, ...more })
  const click = async (s, t = null) => { const [x, y] = await spot(s, t); await mouse('mouseMoved', x, y, { button: 'none' }); await mouse('mousePressed', x, y); await mouse('mouseReleased', x, y); await wait(120) }
  const asked = () => p.run(`(window.said ??= []).splice(0)`)
  const open = async (q, w = 1440, h = 900) => { await p.size(w, h); await p.open(q); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts', 20000); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }); await there('.nav.task'); await click('.nav.task', 'Fix double charge'); await there('.review .sect'); await there('.ai-r .b') }

  // Every agent can be chosen, also when few files changed: then the button stands high in a list that scrolls.
  await open('?full&still'); await p.run(() => { for (let e = document.querySelector('.ai-r'); !e.matches('.scroll'); e = e.parentElement) for (let up = e.previousElementSibling; up; up = up.previousElementSibling) up.style.display = 'none' }); await wait(100)
  await click('.ai-r .b', 'Get a second opinion'); await there('.ai-who'); await wait(300)
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('.ai-who .mi')].filter((e) => { const r = e.getBoundingClientRect(); return !e.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)) }).map((e) => e.innerText)), [], 'an agent is out of sight')
  await p.key('Escape'); await until(p, `!document.querySelector('.ai-who')`, 'the menu is gone')

  await open('?full&still')
  await click('.ai-r .b', 'Get a second opinion'); await there('.ai-who')
  assert.match(await text('.ai-who'), /Codex[\s\S]*Claude\s*It made these changes[\s\S]*uses that agent’s plan/)
  assert.equal((await asked()).filter((r) => r.cmd === 'task.review').length, 0, 'opening the menu spends nothing')
  await click('.ai-who .mi', 'Codex'); await there('.ai-now'); await there('.ai-f')
  assert.deepEqual((await asked()).find((r) => r.cmd === 'task.review').args.agent, 'codex')
  const n = await p.run(() => document.querySelectorAll('.ai-f').length); assert.ok(n > 1)
  assert.match(await text('.ai-f'), /Serious/); assert.match(await text('.ai-r'), /sends a message to Claude, which uses its plan/)
  assert.equal((await asked()).filter((r) => r.cmd === 'task.send').length, 0, 'nothing is sent before a click')
  await click('.ai-f .more'); await wait(300); assert.ok(await p.run(() => !!document.querySelector('.review .dl.on, .review .dl.cur, .review [data-cur]')), 'the line shows in the code')
  await click('.ai-f .b', 'Ignore'); assert.match(await text('.ai-f'), /Ignored/); await click('.ai-f .more', 'Undo'); assert.doesNotMatch(await text('.ai-f'), /Ignored/)
  await click('.ai-f .b', 'Fix this'); await until(p, `document.querySelector('.ai-f').innerText.includes('Sent to Claude')`, 'sent')
  const sent = (await asked()).filter((r) => r.cmd === 'task.send'); assert.equal(sent.length, 1); assert.match(sent[0].args.text, /^Codex looked at your changes[\s\S]*\n\n> /)

  await open('?full&still&nolist'); await click('.ai-r .b', 'Get a second opinion'); await there('.ai-who'); await click('.ai-who .mi', 'Codex'); await there('.ai-text')
  assert.match(await text('.ai-text'), /The total can still be wrong/); assert.equal(await p.run(() => document.querySelector('.ai-f')), null)

  await open('?full&still&slowlook', 860, 820); await click('.ai-r .b', 'Get a second opinion'); await there('.ai-who'); await click('.ai-who .mi', 'Codex'); await there('.ai-now'); await click('.ai-r .b', 'Stop')
  await until(p, `document.querySelector('.ai-r').innerText.includes('Stopped.')`, 'why it stopped')
  assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth), 'nothing scrolls sideways')

  // Who searches for "review" finds both: reading them yourself, and another agent that looks. That one asks at once who looks.
  await open('?full&still'); await p.key('k', { ctrl: true }); await there('[role=dialog] input'); await p.type('review'); await wait(300)
  const found = await text('[role=dialog]'); assert.match(found, /Read the changes/); assert.match(found, /Get a second opinion/)
  const [x, y] = await p.run(`(() => { const r = [...document.querySelectorAll('[role=dialog] [role=option], [role=dialog] button')].find((e) => e.innerText.trim().startsWith('Get a second opinion')).getBoundingClientRect(); return [r.x + 60, r.y + r.height / 2] })()`)
  await mouse('mouseMoved', x, y, { button: 'none' }); await mouse('mousePressed', x, y); await mouse('mouseReleased', x, y); await there('.ai-who'); assert.ok(await p.run(() => { const m = document.querySelector('.ai-who').getBoundingClientRect(), b = document.querySelector('.review .ai-r .b').getBoundingClientRect(); return m.width > 0 && Math.abs(m.left - b.left) < 40 && m.top >= b.top }), 'the menu stands at its button')
  assert.equal((await asked()).filter((r) => r.cmd === 'task.review').length, 0, 'it only asks'); await p.key('Escape'); await until(p, `!document.querySelector('.ai-who')`, 'Esc closes'); await wait(200); assert.equal(await p.run(() => document.querySelector('.ai-who')), null, 'and it stays closed')
  assert.deepEqual(p.errors, [])
})
console.log('ai-review-click: good')
