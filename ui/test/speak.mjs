// Speaking a message, in the real page: the button, the card for the first time, the bar that follows the voice, and every state.
// The recording makes its own sound (src/demo-dictation.ts). The real microphone is never opened.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], failed = []
await withEdge(async (p) => {
  const mic = '.box-r .b[aria-label^="Speak your message"]', has = (t) => `document.body.innerText.includes(${JSON.stringify(t)})`
  const press = async (s) => {
    const [x, y] = await p.run((s) => { const r = document.querySelector(s).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] }, s)
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
    await wait(80)
  }
  const named = async (within, t) => { await p.run((w, t) => { for (const b of document.querySelectorAll('[data-hit]')) delete b.dataset.hit; [...document.querySelectorAll(`${w} .b`)].find((b) => b.innerText.startsWith(t)).dataset.hit = '' }, within, t); await press('[data-hit]') }
  const box = () => p.run(() => document.querySelector('.box textarea').value)
  const open = async (q) => {
    await p.open(q); await p.run(() => { localStorage.clear(); Storage.prototype.setItem = () => {} }); await p.open(q)
    await until(p, `document.querySelector('.nav.task')`, 'the tasks'); await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Upgrade to Vite 8')).click())
    await until(p, `document.querySelector('.dock .box textarea')`, 'the chat'); await p.run(() => document.querySelector('.box textarea').focus())
  }
  const ready = () => until(p, `document.querySelector('${mic}')`, 'the microphone')
  const shot = async (n) => { if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/speak-${n}.png`, await p.shot()) }
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1440, 900); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message}`) } }
  // Choosing is over once: the card starts it the first time.
  const speaking = async (q = '') => { await open(`?full&still&speech${q}`); await ready(); await press(mic); await until(p, `document.querySelector('.dct-c')`, 'the card'); await named('.dct-c', 'Start speaking') }

  await test('the first time: a download with its size, and only after the click', async () => {
    await open('?full&still'); await ready(); await press(mic); await until(p, has('Download, 486 MB'), 'the size'); await shot('first')
    await wait(400); assert.ok(await p.run(`!document.querySelector('.dct-g')`), 'nothing comes by itself')
    await named('.dct-c', 'Smaller'); await until(p, has('Download, 194 MB'), 'the smaller one'); await named('.dct-c', 'Better'); await named('.dct-c', 'Download'); await until(p, `document.querySelector('.dct-g')`, 'the progress')
    await until(p, has('Start speaking'), 'the end'); await p.key('Escape'); assert.ok(await p.run(`!document.querySelector('.dct-c')`))
  })
  await test('a download can be cancelled', async () => {
    await open('?full&still&dct=slow'); await ready(); await press(mic); await named('.dct-c', 'Download'); await until(p, `document.querySelector('.dct-g')`, 'the progress'); await shot('download')
    await named('.dct-c', 'Cancel'); await until(p, has('Download, 486 MB'), 'the button again')
  })
  for (const [state, text] of [['away', 'No internet right now'], ['broken', 'The download broke off'], ['wrong', 'wasn’t the right file'], ['room', 'The disk is too full']]) await test(`a download that fails says why: ${state}`, async () => {
    await open(`?full&still&dct=${state}`); await ready(); await press(mic); await named('.dct-c', 'Download'); await until(p, has(text), text); assert.ok(await p.run(has('Download, 486 MB')), 'and can start again')
  })
  await test('the words come where the cursor is, and nothing is sent', async () => {
    await speaking(); await until(p, `document.querySelector('.dct-w')`, 'the bars')
    await p.run(() => document.querySelector('.box textarea').focus()); await p.type('First this.  Then that.'); await p.run(() => document.querySelector('.box textarea').setSelectionRange(12, 12))
    await until(p, `[...document.querySelectorAll('.dct-w > i')].some((i) => parseFloat(i.style.scale.split(' ')[1]) > 0.3)`, 'bars that follow the voice'); await until(p, `document.querySelector('.dct-t').textContent === '0:01'`, 'the time'); await shot('listening')
    await p.key('Enter'); await until(p, `!document.querySelector('.dct')`, 'the words')
    assert.equal(await box(), 'First this. Make the buttons on the start page larger. Then that.'); assert.ok(await p.run(() => window.heardBytes > 16_000), 'the sound went to the program')
    await p.run(() => document.execCommand('undo')); assert.equal(await box(), 'First this.  Then that.', 'Ctrl Z takes the words back')
  })
  await test('Esc is Cancel, and the key starts and stops', async () => {
    await speaking(); await until(p, `document.querySelector('.dct-w')`, 'the bars'); await p.key('Escape'); await ready(); await wait(600); assert.equal(await box(), '')
    await p.key('S', { ctrl: true, shift: true }); await until(p, `document.querySelector('.dct-w')`, 'the bars again'); await p.key('S', { ctrl: true, shift: true }); await until(p, `document.querySelector('.box textarea').value.startsWith('Make the buttons')`, 'the words')
  })
  for (const [state, text] of [['denied', 'may not use the microphone'], ['none', 'No microphone found'], ['busy', 'Another program may be using it']]) await test(`a microphone that stays closed says why: ${state}`, async () => {
    await speaking(`&dct=${state}`); await until(p, has(text), text); await shot(state)
    if (state === 'denied') { await named('.dct', 'Open settings'); assert.deepEqual(await p.run(() => window.opened), ['microphone']) }
    await p.key('Escape'); await ready()
  })
  for (const [state, text] of [['silent', 'No words heard'], ['memory', 'Too little memory']]) await test(`nothing in the box says why: ${state}`, async () => {
    await speaking(`&dct=${state}`); await until(p, `document.querySelector('.dct-w')`, 'the bars'); if (state === 'silent') await until(p, has('I don’t hear you yet'), 'a hint', 8000)
    await named('.dct', 'Stop'); await until(p, has(text), text); assert.equal(await box(), '')
  })
  await test('no microphone, no button', async () => { await open('?full&still&nomic'); await wait(3500); assert.ok(await p.run((m) => !document.querySelector(m), mic)) })
  for (const [w, h] of [[480, 400], [800, 600]]) await test(`everything fits, ${w} wide`, async () => {
    await p.size(w, h); await open('?full&still'); await ready(); await press(mic); await until(p, `document.querySelector('.dct-c')`, 'the card'); await wait(250)
    const inside = (s) => p.run((s) => { const r = document.querySelector(s).getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight }, s)
    assert.ok(await inside('.dct-c')); await shot(`card-${w}`)
    await speaking(); await until(p, `document.querySelector('.dct-w')`, 'the bars'); assert.ok(await inside('.dct')); assert.ok(await p.run(() => { const r = document.querySelector('.dct'); return r.scrollWidth <= r.clientWidth })); await shot(`bar-${w}`)
  })
})
if (failed.length) { console.error(`Failed: ${failed.join(', ')}`); process.exitCode = 1 }
