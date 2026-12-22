// An API key that costs money, and an agent that is too old: said before the first message, and never in the way. npm run demo first.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const text = (s) => p.run((s) => document.querySelector(s)?.innerText ?? '', s), line = () => text('.mode-l')
  const press = (t) => p.run((t) => [...document.querySelectorAll('.mode-l .b')].find((b) => b.innerText === t).click(), t)
  const start = async (q) => { await p.open('?full', true); await p.run(() => localStorage.clear()); await p.open(`?full&${q}`, true); await until(p, `document.querySelector('.box textarea')`, 'the box'); await until(p, `document.querySelector('.mode-l code, .mode-l')?.innerText.match(/API key|older/)`, 'the line') }
  // Settings come in a file of their own: each step waits for what it presses.
  const agents = async () => {
    await until(p, `document.querySelector('.side-b .nav')`, 'Settings in the sidebar'); await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
    await until(p, `[...document.querySelectorAll('.side-l .nav')].find((b) => b.innerText.startsWith('Agents'))`, 'Agents in Settings'); await p.run(() => [...document.querySelectorAll('.side-l .nav')].find((b) => b.innerText.startsWith('Agents')).click()); await wait(500)
  }
  await p.size(1440, 900)

  await start('key'); assert.match(await line(), /paid per use, so Savrion uses your plan/)
  await p.run(() => document.querySelector('.box textarea').focus()); await p.type('Fix it'); assert.equal(await p.run(() => document.querySelector('.box textarea').value), 'Fix it')
  await press('Use my plan'); await until(p, `!document.querySelector('.mode-l')?.innerText.includes('API key')`, 'it goes after the choice')
  await agents(); await until(p, `document.querySelector('.agent-more')`, 'the row'); assert.match(await text('.agent-more'), /Off: Claude uses your plan/)
  await p.run(() => document.querySelector('.agent-more [role=switch]').click()); await until(p, `document.querySelector('.agent-more').innerText.includes('Every message is paid per use')`, 'the key pays')
  console.log('ok a key beside a plan: the plan goes first, and you can change it')

  await start('keyonly'); assert.match(await line(), /what you do here is paid per use/); await press('OK'); await until(p, `!document.querySelector('.mode-l')?.innerText.includes('API key')`, 'it goes')
  console.log('ok only a key: it says that it costs money')

  await start('oldagent'); assert.match(await line(), /older than what Savrion was tried with[\s\S]*Update/); await press('OK'); assert.doesNotMatch(await line(), /older/)
  await agents(); await until(p, `document.querySelector('.agent-more')`, 'the row'); assert.match(await text('.agent-more'), /claude update/)
  console.log('ok an old version: how to update it, and it stays in Settings')

  const inIt = () => text('.up-a'), go = async (t) => { await until(p, `[...document.querySelectorAll('.up-a .b')].some((b) => !b.closest('.leaving') && b.innerText === '${t}')`, t); await p.run((t) => [...document.querySelectorAll('.up-a .b')].find((b) => !b.closest('.leaving') && b.innerText === t).click(), t) }, row = () => p.run(() => [...document.querySelectorAll('.agent-more .b')].find((b) => /^Updat/.test(b.innerText)).click())
  const asks = async () => { await row(); await until(p, `document.querySelector('.up-a')`, 'the question') }, calls = () => p.run(() => (window.said ?? []).filter((r) => r.cmd === 'agent.update'))
  const hears = () => p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) })
  await hears(); await asks(); assert.match(await inIt(), /runs this command[\s\S]*claude update[\s\S]*doesn’t use your plan/); assert.deepEqual(await calls(), [], 'nothing runs before the click')
  await go('Update Claude Code'); await until(p, `document.querySelector('.up-a').innerText.includes('still works on')`, 'not while it works'); assert.deepEqual((await calls()).map((r) => r.args), [{ agent: 'claude', command: 'claude update' }]); await go('Close')
  await start('oldagent&updates'); await agents(); await asks(); await go('Update Claude Code'); await until(p, `document.querySelector('.up-a h2').innerText.includes('Updating')`, 'it runs'); await go('Close')
  await until(p, `document.body.innerText.includes('Claude Code is 2.1.355 now')`, 'how it went'); await until(p, `!document.querySelector('.agent-more code')`, 'the row is gone')
  await start('oldagent&badupdate'); await agents(); await asks(); await go('Update Claude Code'); await until(p, `document.querySelector('.up-s')`, 'what it said'); assert.match(await inIt(), /wasn’t updated[\s\S]*ended with code 1[\s\S]*still 2\.1\.100[\s\S]*EACCES/); await go('Close')
  console.log('ok update from here: the command first, not while it works, and how it went')
  assert.deepEqual(p.errors, [])
})
