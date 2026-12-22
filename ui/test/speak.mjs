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
  // The card and the bar are read when they are first needed, so a button can come a moment later.
  const named = async (within, t) => { await until(p, `[...document.querySelectorAll('${within}:not(.leaving) .b')].some((b) => b.innerText.startsWith(${JSON.stringify(t)}))`, `the button ${t}`); await p.run((w, t) => { for (const b of document.querySelectorAll('[data-hit]')) delete b.dataset.hit; [...document.querySelectorAll(`${w}:not(.leaving) .b`)].find((b) => b.innerText.startsWith(t)).dataset.hit = '' }, within, t); await press('[data-hit]') }
  // As a person does: the key is up again before the page has done anything with it. p.key waits for that first.
  const tap = () => { const k = { key: 'S', windowsVirtualKeyCode: 83, modifiers: 10 }; return Promise.all([p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', ...k }), p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', ...k })]) }
  // How much sound the page's listener was given, by its own clock, next to how much of it went to the program.
  const ears = () => p.run(() => {
    const Node = AudioWorkletNode; window.AudioWorkletNode = class extends Node { constructor(c, ...o) { super(c, ...o); const from = c.currentTime; window.heardFor = () => c.currentTime - from } }
  })
  const all = async (what) => { const [had, went] = await p.run(() => [window.spoken, window.heardBytes / 32_000]); console.log(`     ${what}: heard ${had.toFixed(2)} s, ${went.toFixed(2)} s went to the program`); assert.ok(had > 0.2 && went > had - 0.12, `${what}: ${(had - went).toFixed(2)} s of the sound is lost`) }
  const box = () => p.run(() => document.querySelector('.box textarea').value)
  const open = async (q) => {
    await p.open(q); await p.run(() => { localStorage.clear(); Storage.prototype.setItem = () => {} }); await p.open(q)
    // In a narrow window the sidebar is closed.
    await until(p, `document.querySelector('.nav.task, .show-side')`, 'the window'); await wait(300); await p.run(() => { if (!document.querySelector('.nav.task')) document.querySelector('.show-side').click() })
    await until(p, `document.querySelector('.nav.task')`, 'the tasks'); await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Upgrade to Vite 8')).click())
    await until(p, `document.querySelector('.dock .box textarea')`, 'the chat'); await p.run(() => document.querySelector('.box textarea').focus())
  }
  const ready = () => until(p, `document.querySelector('${mic}')`, 'the microphone')
  const shot = async (n) => { if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/speak-${n}.png`, await p.shot()) }
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1440, 900); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message}`) } }
  // Choosing is over once: the card starts it the first time.
  const speaking = async (q = '') => { await open(`?full&still&speech${q}`); await ready(); await ears(); await press(mic); await until(p, `document.querySelector('.dct-c')`, 'the card'); await named('.dct-c', 'Start speaking') }

  await test('the first time: a download with its size, and only after the click', async () => {
    await open('?full&still'); await ready(); await press(mic); await until(p, has('Download, 486 MB'), 'the size'); await shot('first')
    await wait(400); assert.ok(await p.run(`!document.querySelector('.dct-g')`), 'nothing comes by itself')
    await named('.dct-c', 'Smaller'); await until(p, has('Download, 194 MB'), 'the smaller one'); await named('.dct-c', 'Better'); await named('.dct-c', 'Download'); await until(p, `document.querySelector('.dct-g')`, 'the progress')
    await until(p, has('Start speaking'), 'the end')
    // The button that was pressed is gone twice by now. The focus is still in the card, on what comes next.
    assert.match(await p.run(() => document.activeElement.closest('.dct-c') ? document.activeElement.innerText : 'outside the card'), /^Start speaking/)
    // What closes fades for a moment as a copy that nobody can press (.leaving, motion.ts).
    await p.key('Escape'); const left = await p.run(() => [...document.querySelectorAll('.dct-c')].map((e) => [e.className, e.inert])); console.log('     right after Esc: ' + JSON.stringify(left))
    assert.ok(left.every(([c, inert]) => c.includes('leaving') && inert), 'Esc closes it at once'); await until(p, `!document.querySelector('.dct-c')`, 'the card gone', 1000)
    // The language is chosen and the model is there: from now on the button starts at once.
    await press(mic); await until(p, `document.querySelector('.dct-w')`, 'the bars'); assert.ok(await p.run(() => !document.querySelector('.dct-c')), 'no card anymore'); await p.key('Escape'); await ready()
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
    await p.run(() => { addEventListener('keydown', () => { window.spoken = window.heardFor() }, { once: true, capture: true }) }); await p.key('Enter'); await until(p, `!document.querySelector('.dct')`, 'the words')
    assert.equal(await box(), 'First this. Make the buttons on the start page larger. Then that.'); await all('until Enter')
    await p.run(() => document.execCommand('undo')); assert.equal(await box(), 'First this.  Then that.', 'Ctrl Z takes the words back')
  })
  await test('the first word is heard: what takes the sound is ready when the microphone opens', async () => {
    await open('?full&still&speech'); await ready()
    // A slow computer: both take a while.
    await p.run(() => {
      const media = navigator.mediaDevices, get = media.getUserMedia, add = AudioWorklet.prototype.addModule, slow = () => new Promise((r) => setTimeout(r, 700)), Node = AudioWorkletNode
      media.getUserMedia = async (o) => { await slow(); const s = await get.call(media, o); window.micAt = performance.now(); return s }
      AudioWorklet.prototype.addModule = async function (u) { await slow(); return add.call(this, u) }
      window.AudioWorkletNode = class extends Node { constructor(...o) { super(...o); window.hearsAt = performance.now() } }
    })
    await press(mic); await until(p, `document.querySelector('.dct-c')`, 'the card'); await named('.dct-c', 'Start speaking'); await until(p, `document.querySelector('.dct-w')`, 'the bars')
    const gap = await p.run(() => window.hearsAt - window.micAt); console.log(`     nobody listens for ${Math.round(gap)} ms after the microphone opened`); assert.ok(gap < 400, `${Math.round(gap)} ms is lost`)
  })
  await test('the last word arrives, also when the page is busy when you stop', async () => {
    await speaking(); await until(p, `document.querySelector('.dct-w')`, 'the bars'); await until(p, 'window.heardFor() > 0.5', 'some sound')
    // Everything of this second is still on its way to the page when Stop is pressed.
    await p.run(() => { const t = performance.now(); while (performance.now() - t < 1000); window.spoken = window.heardFor(); [...document.querySelectorAll('.dct .b')].find((b) => b.innerText.startsWith('Stop')).click() })
    await until(p, `!document.querySelector('.dct')`, 'the words'); await all('a busy page')
  })
  await test('words that arrive leave the cursor where you type by now', async () => {
    await speaking(); await until(p, `document.querySelector('.dct-w')`, 'the bars'); await p.run(() => { const b = document.querySelector('.box textarea'); b.focus() }); await p.type('First this.  Then that.'); await p.run(() => document.querySelector('.box textarea').setSelectionRange(12, 12))
    await p.key('Enter'); await p.run(() => { const i = document.createElement('input'); i.id = 'other'; i.style.cssText = 'position:fixed;top:0;left:0;z-index:99'; i.onblur = () => { window.left = true }; document.body.append(i); i.focus() }); await p.type('ab')
    await until(p, `document.querySelector('.box textarea').value.includes('Make the buttons')`, 'the words'); await until(p, `!document.querySelector('.dct')`, 'the bar gone'); await wait(100); await p.type('cd')
    assert.deepEqual(await p.run(() => [document.activeElement.id, document.querySelector('#other').value, !!window.left]), ['other', 'abcd', false]); assert.equal(await box(), 'First this. Make the buttons on the start page larger. Then that.')
    // The next words go behind them, and Ctrl Z still takes them back.
    assert.equal(await p.run(() => document.querySelector('.box textarea').selectionEnd), 54); await p.run(() => document.querySelector('.box textarea').focus()); await p.key('z', { ctrl: true }); await wait(100); assert.equal(await box(), 'First this.  Then that.')
  })
  await test('Esc is Cancel, and the key starts and stops', async () => {
    await speaking(); await until(p, `document.querySelector('.dct-w')`, 'the bars'); await p.key('Escape'); await ready(); await wait(600); assert.equal(await box(), '')
    
    // The page is busy for a second right then. It's still a short press, so it goes on listening.
    await p.run(() => addEventListener('keydown', () => { const t = performance.now(); while (performance.now() - t < 1000); }, { once: true, capture: true }))
    await tap(); await until(p, `document.querySelector('.dct-w')`, 'the bars again'); await wait(300); assert.ok(await p.run(() => !!document.querySelector('.dct-w')), 'still listening'); await tap(); await until(p, `document.querySelector('.box textarea').value.startsWith('Make the buttons')`, 'the words')
  })
  for (const [state, text] of [['denied', 'may not use the microphone'], ['none', 'No microphone found'], ['busy', 'Another program may be using it']]) await test(`a microphone that stays closed says why: ${state}`, async () => {
    // The words for a screen reader come first, and Escape is for the bar.
    await speaking(`&dct=${state}`); await until(p, `document.querySelector('.dct-bad')?.innerText.includes(${JSON.stringify(text)})`, text); await shot(state)
    if (state === 'denied') { await named('.dct', 'Open settings'); assert.deepEqual(await p.run(() => window.opened), ['microphone']) }
    await p.key('Escape'); await ready()
  })
  for (const [state, text] of [['silent', 'No words heard'], ['memory', 'Too little memory']]) await test(`nothing in the box says why: ${state}`, async () => {
    await speaking(`&dct=${state}`); await until(p, `document.querySelector('.dct-w')`, 'the bars'); if (state === 'silent') await until(p, has('I don’t hear you yet'), 'a hint', 8000)
    await named('.dct', 'Stop'); await until(p, has(text), text); assert.equal(await box(), '')
  })
  await test('no microphone, no button', async () => { await open('?full&still&nomic'); await wait(3500); assert.ok(await p.run((m) => !document.querySelector(m), mic)) })
  for (const [w, h, large] of [[1440, 900], [480, 400], [1440, 900, true], [480, 800, true], [480, 400, true]]) await test(`the ring, the microphone and Send stand together, ${w}×${h}${large ? ', text 200%' : ''}`, async () => {
    await p.size(w, h); await open('?full&still&speech'); await ready()
    if (large) await p.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 12.5% !important }'; document.head.append(s); dispatchEvent(new Event('resize')) })
    await wait(300); await shot(`row-${w}x${h}${large ? '-large' : ''}`)
    const r = await p.run((mic) => {
      const at = (s) => { const e = document.querySelector(s); if (!e) return null; const r = e.getBoundingClientRect(); return { l: r.left, r: r.right, w: r.width, h: r.height, y: r.top + r.height / 2, cut: e.scrollWidth > e.clientWidth + 1 } }
      return { plus: at('.box-r [data-plus]'), model: at('.box-r [data-shot=pick]'), ring: at('.box-r .mem'), mic: at(mic), send: at('.box-r .send'), row: at('.box-r') }
    }, mic)
    // The line under the box: an icon keeps its place, also when its name has no room.
    const under = await p.run(() => [...document.querySelectorAll('.box-u > span')].filter((x) => x.offsetParent).map((x) => { const a = x.getBoundingClientRect(), b = x.querySelector('svg').getBoundingClientRect(); return [a.left, a.right, b.right].map(Math.round) }))
    under.forEach(([, right, icon], i) => { assert.ok(icon <= right + 1, `icon ${i} under the box sticks out`); assert.ok(!i || under[i][0] >= under[i - 1][1], `${i} under the box lies over the one before it`) })
    console.log('     ' + JSON.stringify(Object.fromEntries(Object.entries(r).map(([k, v]) => [k, v && [v.l, v.r, v.h].map(Math.round).join(' ')]))))
    const row = [r.plus, r.model, r.ring, r.mic, r.send]
    assert.ok(row.every(Boolean), 'all of them are there')
    for (let i = 1; i < row.length; i++) { assert.ok(row[i].l >= row[i - 1].r - 0.5, `${i} lies over the one before it`); assert.ok(Math.abs(row[i].y - row[0].y) < 2, `${i} is on the same line`) }
    assert.ok(r.send.r <= r.row.r + 0.5 && !r.row.cut, 'the row fits'); assert.ok(r.mic.w >= r.mic.h - 1, 'the microphone keeps its width')
  })
  // Settings, General: one line with one button. The other model and who made them are a click away.
  const settings = async (q, w = 1366, h = 820) => {
    await p.size(w, h); await open(q); await p.key(',', { ctrl: true })
    const general = `[...document.querySelectorAll('button')].find((b) => b.innerText.trim() === 'General')`
    // In a small window the list of pages is folded away.
    await until(p, `document.querySelector('.set-page')`, 'the settings'); await wait(200); if (!await p.run(`!!${general}`)) await p.run(() => document.querySelector('.show-side')?.click())
    await until(p, general, 'General'); await p.run(`${general}.click()`)
    await until(p, block, 'speaking'); await p.run(`${block}.scrollIntoView({ block: 'center' })`); await wait(200)
  }
  const block = `document.querySelector('.block[aria-label="Speaking a message"]')`, says = () => p.run(`${block}.innerText.replace(/\\s+/g, ' ')`), names = () => p.run(`[...${block}.querySelectorAll('.b')].filter((b) => b.checkVisibility()).map((b) => b.innerText.trim())`)
  const act = async (t) => { await p.run(`[...${block}.querySelectorAll('.b, summary')].find((b) => b.checkVisibility() && b.innerText.trim().startsWith(${JSON.stringify(t)})).scrollIntoView({ block: 'center' })`); await p.run(`for (const b of document.querySelectorAll('[data-hit]')) delete b.dataset.hit; [...${block}.querySelectorAll('.b, summary')].find((b) => b.checkVisibility() && b.innerText.trim().startsWith(${JSON.stringify(t)})).dataset.hit = ''`); await press('[data-hit]') }
  await test('settings: one button with the size, the rest one click away', async () => {
    await settings('?full&still')
    assert.deepEqual(await names(), ['English', 'Download, 486 MB'], 'one download'); assert.ok(!/Parakeet|Whisper|NVIDIA/.test(await p.run(`[...${block}.querySelectorAll('b, .ln-t > span')].filter((e) => e.checkVisibility()).map((e) => e.innerText).join()`)), 'no technical names'); await shot('settings')
    await act('Smaller model, and who made them'); await wait(200); assert.deepEqual(await names(), ['English', 'Download, 486 MB', 'Download, 194 MB']); assert.match(await says(), /Parakeet Ultra, by Moondream and NVIDIA \(CC BY 4\.0\)\. 486 MB/); assert.match(await says(), /Whisper small, by OpenAI \(Apache 2\.0\)\. 194 MB/); await shot('settings-open')
    assert.equal(await p.run(`${block}.innerText.includes('Downloading')`), false, 'nothing comes before the click')
    // The smaller one moves up while it comes in, and the focus goes along.
    await act('Download, 194 MB'); assert.equal(await p.run(() => document.activeElement?.closest('[data-model]')?.dataset.model), 'whisper', 'the focus stays with it')
    await until(p, `${block}.innerText.includes('194 MB on this computer')`, 'the smaller one'); assert.match(await says(), /Smaller speech model/); assert.ok((await names()).includes('Remove'))
    await act('Download, 486 MB'); await until(p, `${block}.innerText.includes('486 MB on this computer')`, 'the better one too'); assert.equal((await says()).split('In use').length, 2, 'one is in use'); await shot('settings-both')
    await act('Use this one'); await wait(100); assert.ok(await p.run(`${block}.querySelector('[data-model=whisper]').innerText.includes('In use')`))
    await act('Remove'); await wait(200); await act('Remove'); await wait(200); assert.ok((await names()).some((x) => x.startsWith('Download, '))); assert.notEqual(await p.run(() => document.activeElement?.tagName), 'BODY', 'the focus is not lost')
  })
  await test('settings: a download can be cancelled, and one that fails says why', async () => {
    await settings('?full&still&dct=slow'); await act('Download, 486 MB'); await until(p, `/Downloading, \\d+% of 486 MB/.test(${block}.innerText)`, 'how far it is'); await act('Cancel'); assert.deepEqual(await names(), ['English', 'Download, 486 MB'])
    await settings('?full&still&dct=away'); await act('Download, 486 MB'); await until(p, `${block}.innerText.includes('No internet right now')`, 'why'); assert.deepEqual(await names(), ['English', 'Download, 486 MB'])
  })
  for (const [w, h, scheme, large] of [[1366, 820, 'dark'], [1366, 820, 'light'], [480, 800, 'dark'], [480, 800, 'light', true]]) await test(`settings fit, ${w} wide, ${scheme}${large ? ', text 200%' : ''}`, async () => {
    await p.media({ 'prefers-color-scheme': scheme }); await settings('?full&still', w, h)
    if (large) await p.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 12.5% !important }'; document.head.append(s); dispatchEvent(new Event('resize')) })
    await wait(200); await p.run(`${block}.scrollIntoView({ block: 'center' })`); await wait(200); await shot(`settings-${w}-${scheme}${large ? '-large' : ''}`)
    await act('Smaller model'); await wait(200); await p.run(`${block}.scrollIntoView({ block: 'center' })`); await wait(200); await shot(`settings-${w}-${scheme}${large ? '-large' : ''}-open`)
    assert.deepEqual(await p.run(`[...${block}.querySelectorAll('*')].filter((e) => { const r = e.getBoundingClientRect(); return e.checkVisibility() && r.width && (r.left < -1 || r.right > innerWidth + 1) }).map((e) => e.outerHTML.slice(0, 80))`), [], 'inside the window')
  })
  for (const [w, h, scheme] of [[480, 400, 'dark'], [800, 600, 'dark'], [480, 400, 'light'], [1440, 900, 'light']]) await test(`everything fits, ${w} wide, ${scheme}`, async () => {
    await p.media({ 'prefers-color-scheme': scheme }); await p.size(w, h); await open('?full&still'); await ready(); await press(mic); await until(p, `document.querySelector('.dct-c')`, 'the card'); await wait(250)
    const inside = (s) => p.run((s) => { const r = document.querySelector(s).getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight }, s)
    assert.ok(await inside('.dct-c')); await shot(`card-${w}-${scheme}`)
    await speaking(); await until(p, `document.querySelector('.dct-w')`, 'the bars'); assert.ok(await inside('.dct')); assert.ok(await p.run(() => { const r = document.querySelector('.dct'); return r.scrollWidth <= r.clientWidth })); await wait(700); await shot(`bar-${w}-${scheme}`)
  })
})
if (failed.length) { console.error(`Failed: ${failed.join(', ')}`); process.exitCode = 1 }
