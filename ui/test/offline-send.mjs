// A message without internet waits in the chat, can be cancelled or sent anyway, and goes by itself when the internet is back.
// node test/offline-send.mjs, after npm run demo. SHOTS=<folder> keeps pictures.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, T = 'Fix the failing', WORDS = 'Also check the totals of last month', LATE = 'Goes when you’re online'
await withEdge(async (p) => {
  const shot = async (n) => { if (process.env.SHOTS) writeFileSync(join(process.env.SHOTS, n + '.png'), await p.shot()) }
  const net = (on) => p.run((on) => { Object.defineProperty(navigator, 'onLine', { configurable: true, get: () => on }); dispatchEvent(new Event(on ? 'online' : 'offline')) }, on)
  const names = () => p.run(() => [...document.querySelectorAll('.nav.task')].map((b) => b.title))
  const open = async (q, t, w = 1280) => {
    await p.size(w, 800); await p.open(`?${q}&still`); await until(p, `document.querySelector('.side') && document.documentElement.dataset.parts !== undefined`, 'the page', 15000)
    if (t) { assert.ok((await names()).some((n) => n.startsWith(t)), `no ${t} in ${str(await names())}`); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t); await until(p, `document.querySelector('.chat .box textarea')`, 'the chat'); await wait(400) }
  }
  const send = async (t) => { await p.run(() => document.querySelector('.box textarea').focus()); await p.type(t); await wait(40); await p.key('Enter') }
  const waits = () => p.run(() => [...document.querySelectorAll('.waits')].map((q) => [q.querySelector('.bubble').innerText.trim(), q.querySelector('.q-when').innerText.trim()]))
  /// How often the chat shows these words, sent or not.
  const shows = (t) => p.run((t) => [...document.querySelectorAll('.me .bubble')].filter((b) => b.innerText.trim() === t).length, t)
  /// Its agent has nothing to do, and nothing waits.
  const calm = async () => { await p.run((t) => { savrionDemo.put(t, 'answered'); savrionDemo.wait(t) }, idle); await until(p, `!document.querySelector('.waits')`, 'an empty queue') }
  /// These wait for the internet, in this order.
  const late = (...t) => until(p, `JSON.stringify([...document.querySelectorAll('.waits')].map((q) => [q.querySelector('.bubble').innerText.trim(), q.querySelector('.q-when').innerText.trim()])) === ${str(str(t.map((x) => [x, LATE])))}`, t.join(', ') + ' waits')
  const press = (t) => p.run((t) => { const b = [...document.querySelectorAll('.waits .b')].find((b) => b.innerText.trim() === t || b.ariaLabel === t); if (!b) throw new Error('no ' + t); b.click() }, t)
  const sent = (t) => until(p, `[...document.querySelectorAll('.me:not(.waits) .bubble')].filter((b) => b.innerText.trim() === ${str(t)}).length === 1`, 'it is sent, once')
  const test = async (name, f) => { p.errors.length = 0; await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) }
  const DONE = process.env.TASK ?? 'Upgrade to Vite 8'

  await open('full'); const idle = (await p.run(() => ['Rewrite the hosting guide', 'Fix the double booking', 'Translate'].find((t) => savrionDemo.state(t)))) ?? DONE
  await test('it waits, with the way out in sight, and goes by itself', async () => {
    await open('full', idle); await calm(); await net(false); await send(WORDS)
    await late(WORDS)
    assert.match(await p.run(() => document.querySelector('.off-l').innerText), /What you send now waits, and goes by itself/)
    // Without pointing at it.
    assert.equal(await p.run(() => { const b = [...document.querySelectorAll('.waits .b')].find((b) => b.innerText.trim() === 'Send anyway'), s = getComputedStyle(b.closest('.q-acts')); return s.opacity }), '1')
    await send('And the tests'); await late(WORDS, 'And the tests'); assert.deepEqual([await shows(WORDS), await shows('And the tests')], [1, 1], 'each stands there once')
    for (const c of ['dark', 'light']) { await p.media({ 'prefers-color-scheme': c }); await wait(300); await shot(`offline-chat-${c}`) }
    await p.size(620, 800); await wait(400); await shot('offline-chat-narrow'); assert.equal(await p.run(() => document.documentElement.scrollWidth <= innerWidth), true); await p.size(1280, 800)
    await net(true); await sent(WORDS); assert.equal(await p.run(() => document.querySelectorAll('.off-l').length), 0)
    // The second one waits for the first now, and no longer for the internet.
    await until(p, `!document.querySelector('.chat').innerText.includes(${str(LATE)})`, 'only one reason to wait')
  })
  await test('Cancel puts the words back, and Undo lets it wait again', async () => {
    await open('full', idle); await calm(); await net(false); await send(WORDS); await late(WORDS)
    await wait(500); await p.type('Something else'); await press('Cancel'); await until(p, `!document.querySelector('.waits')`, 'gone')
    await p.run(() => [...document.querySelectorAll('.toast .b')].find((x) => x.innerText.startsWith('Undo')).click()); await late(WORDS)
  })
  await test('Send anyway sends it now', async () => {
    await open('full', idle); await calm(); await net(false); await send(WORDS); await late(WORDS); await wait(500); await press('Send anyway'); await sent(WORDS); assert.deepEqual(await waits(), [])
  })
  await test('when the engine finds internet that Windows doesn’t see, it goes at once', async () => {
    await open('full&engineonline', idle); await calm(); await net(false); await send(WORDS); await sent(WORDS); assert.deepEqual(await waits(), [])
  })
  await test('a new task waits as well, and Overview has it', async () => {
    await open('full'); await net(false); await p.run(() => [...document.querySelectorAll('.nav')].find((b) => /^New task/.test(b.innerText.trim())).click()); await until(p, `document.querySelector('.box textarea')`, 'a new task'); await wait(300); await send('Count the open orders')
    await late('Count the open orders'); assert.equal(await shows('Count the open orders'), 1); await p.media({ 'prefers-color-scheme': 'dark' }); await wait(400); await shot('offline-new')
    await p.run(() => [...document.querySelectorAll('.nav')].find((b) => b.innerText.trim().startsWith('Overview')).click()); await until(p, `[...document.querySelectorAll('main [data-row]')].find((r) => r.innerText.includes('Count the open orders') && r.innerText.includes(${str(LATE)}))`, 'in Overview, with when it goes'); await shot('offline-overview')
    await p.run((q) => { const r = [...document.querySelectorAll('main [data-row]')].find((r) => r.innerText.includes(q)); (r.querySelector('button') ?? r).click() }, 'Count the open orders'); await until(p, `document.querySelector('.waits')`, 'the chat'); await net(true); await sent('Count the open orders')
  })
})
