import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

// Without internet every screen says so in one line, with the same words, and the line goes away by itself. A server that
// doesn't answer is something else. node test/offline.mjs, after npm run demo.
const str = JSON.stringify
await withEdge(async (p) => {
  await p.size(1280, 800)
  const box = async (q) => { await p.open(`?${q}&still`); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen read', 15000) }
  const by = async (s, t) => { const b = `[...document.querySelectorAll(${str(s)})].find((x) => x.innerText.trim().startsWith(${str(t)}))`; await until(p, b, `${s} "${t}"`); await p.run(`${b}.click()`) }
  const view = async (t) => { await by('.side > .nav', 'Overview'); if (t) await by('.views button', t) }
  const line = '.off-l, .off-r', says = () => p.run((s) => [...document.querySelectorAll(s)].map((x) => x.innerText.replace(/\s+/g, ' ').trim()), line)
  const net = (on) => p.run((on) => { Object.defineProperty(navigator, 'onLine', { configurable: true, get: () => on }); dispatchEvent(new Event(on ? 'online' : 'offline')) }, on)
  const comes = async (what) => { await until(p, `document.querySelectorAll(${str(line)}).length === 1`, `one line: ${what}`); return (await says())[0] }, goes = (what) => until(p, `!document.querySelector(${str(line)})`, `no line: ${what}`)

  // The words of the first start, from the first start itself.
  await box('empty&offline'); await until(p, `document.querySelector('.fr-off')`, 'the first start'); const first = await p.run(() => document.querySelector('.fr-off').innerText.replace(/\s+/g, ' ').trim())

  await box('full'); await by('.nav.task', 'Upgrade'); await until(p, `document.querySelector('.chat .box textarea')`, 'a chat'); await wait(300); await goes('online')
  await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.type('half a sent')
  await net(false); assert.equal(await comes('a chat'), first); await p.type('ence')
  assert.equal(await p.run(() => document.activeElement.value), 'half a sentence', 'typing goes on'); await net(true); await goes('back online'); console.log('ok  a chat')

  // The internet goes just before a chat that opens starts to listen: it still says so.
  await box('full'); await p.run(() => {
    const real = window.addEventListener; window.addEventListener = function (k, ...a) {
      if (k === 'online' || k === 'offline') { window.addEventListener = real; Object.defineProperty(navigator, 'onLine', { configurable: true, get: () => false }); dispatchEvent(new Event('offline')); window.gone = true }
      return real.call(this, k, ...a)
    }
  })
  await by('.nav.task', 'Upgrade'); await until(p, 'window.gone', 'something that listens'); await comes('gone while the chat opened'); console.log('ok  gone while a chat opens')

  for (const [t, rest] of [[null, /Agents need the internet to answer/], ['Pull requests', /This is how it was at/], ['Issues', /This is how it was at/]]) {
    await box('full'); await view(t); await wait(400); await goes(t); await net(false); const s = await comes(t ?? 'Overview'); assert.match(s, /^You’re offline /); assert.match(s, rest); await net(true); await goes(t); console.log('ok ', t ?? 'Overview')
  }
  // GitHub doesn't answer, but the internet is there: that isn't "offline".
  await box('full&ghoffline'); await view('Pull requests'); await until(p, `/GitHub can’t be reached/.test(document.querySelector('.gh-strip')?.innerText)`, 'the name of who doesn’t answer'); assert.deepEqual(await says(), []); assert.doesNotMatch(await p.run(() => document.querySelector('main').innerText), /offline|No internet/i)
  await net(false); await comes('and now without internet'); assert.ok(!(await p.run(() => [...document.querySelectorAll('.gh-strip:not(.leaving)')].some((x) => x.innerText.includes('GitHub can’t be reached')))), 'not said twice'); console.log('ok  only GitHub')
  // Never read before.
  await box('full&ghnever'); await view('Issues'); await until(p, `/GitHub can’t be reached/.test(document.querySelector('.gh-none')?.innerText)`, 'never read'); await net(false); await until(p, `/You’re offline/.test(document.querySelector('.gh-none')?.innerText)`, 'never read, offline'); console.log('ok  never read before')
  assert.deepEqual(p.errors, [])
})
