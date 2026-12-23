// What you change in an earlier message ("Edit and send again") is never lost: not by the window with the files, a second pencil,
// a restart or a window of its own. It never comes in another chat or over the draft in the box, and it's gone once you sent or cancelled it.
// One part: node test/edit-kept.mjs files. Every part runs on its own; the test fails at the end if one of them did.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify, failed = []
await withEdge(async (p) => {
  await p.size(1440, 900)
  const there = (s) => until(p, `document.querySelector(${str(s)})`, s), gone = (s) => until(p, `!document.querySelector(${str(s)})`, 'gone: ' + s), sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t)
  const open = async (q = '', keep = false) => {
    await p.open('?full&still' + q, keep); await there(q.includes('&chat=') ? '.chat .box textarea' : '.nav.task'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'the screens')
    await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) })
  }
  const chat = async (t) => {
    await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t); await until(p, `document.querySelector('.title h1')?.innerText.startsWith(${str(t)})`, t)
    if (!(await p.run(`!!document.querySelector('.chat .box')`))) await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => /^Chat/.test(b.innerText.trim() || b.getAttribute('aria-label'))).click())
    await there('.chat .box textarea'); await wait(250)
  }
  /// The pencil on one of your messages, counted from the top.
  const pencil = async (n = 0) => { await p.run((n) => { const m = [...document.querySelectorAll('[data-chat] .r-me, [data-chat] .row')].filter((r) => r.querySelector('[aria-label^="Edit and send again"]'))[n]; m.scrollIntoView({ block: 'center' }); m.querySelector('[aria-label^="Edit and send again"]').click() }, n); await there('.me-ed textarea') }
  const ready = () => there('.me-ed .pri:not([aria-disabled=true]):not([disabled])')
  const field = () => p.run(() => document.querySelector('.me-ed textarea')?.value ?? null), box = () => p.run(() => document.querySelector('.chat .box:not(.waits) textarea').value)
  const add = async (words) => { await p.run(() => { const e = document.querySelector('.me-ed textarea'); e.focus(); e.setSelectionRange(e.value.length, e.value.length) }); await p.type(words) }
  const press = async (t, s) => { const q = `[...document.querySelectorAll(${str(s + ' button')})].find((b) => b.offsetParent && (b.innerText.trim() || b.getAttribute('aria-label') || '').startsWith(${str(t)}))`; await until(p, q, `the button ${t}`); await p.run(`${q}.click()`) }
  const sent = () => p.run(() => window.said.filter((r) => r.cmd === 'task.send').map((r) => r.args)), stored = () => p.run(() => Object.entries(localStorage).filter(([k]) => k.startsWith('draft:') && k.endsWith(':edit')))
  const part = async (name, f) => {
    if (only && only !== name) return
    try { await f(); assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) } catch (e) { failed.push(name); p.errors.splice(0); console.log(`NOT ${name}\n    ${String(e.message).split('\n').slice(0, 8).join('\n    ')}`) }
  }
  const T = 'Fix double'

  await part('files', async () => {
    // "Which files" and then Esc: the field with your words stands there again, and nothing was sent or put in the box.
    for (const out of ['Escape', 'Cancel']) {
      await open(); await chat(T); await pencil(); await ready(); await add(' MY NEW WORDS'); await press('Which files', '.me-ed'); await there('.goback .go-c')
      if (out === 'Escape') await p.key('Escape'); else await press(out, '.goback')
      await gone('.goback'); await wait(200); assert.match(await field() ?? 'no field', / MY NEW WORDS$/, out); assert.equal(await box(), ''); assert.deepEqual(await sent(), [])
    }
    // Going back from that window puts them in the box once, behind what stood there, and the field is done.
    await open(); await chat(T); await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.type('A draft of my own'); await pencil(); await ready(); await add(' MY NEW WORDS'); await press('Which files', '.me-ed'); await there('.goback .go-c'); await press('Go back', '.goback .acts')
    await gone('.goback'); await until(p, `document.querySelector('.chat .box textarea').value.includes('MY NEW WORDS')`, 'the words in the box'); assert.match(await box(), /^A draft of my own\n/); assert.equal((await box()).split('MY NEW WORDS').length, 2)
    await sees('Bring the newer part back'); await press('Bring the newer part back', '[data-chat]'); await until(p, `document.querySelectorAll('[data-chat] [aria-label^="Edit and send again"]').length > 1`, 'the newer part'); assert.equal(await field(), null, 'it stays done')
  })

  await part('pencil', async () => {
    // A second pencil: the first message stands as it was, says so with Undo, and its own pencil still has what you typed.
    await open(); await chat(T); await pencil(0); await ready(); await add(' FIRST'); await pencil(0); await until(p, `document.querySelector('.me-ed textarea') && !document.querySelector('.me-ed textarea').value.endsWith('FIRST')`, 'the second message')
    assert.equal(await p.run(() => document.querySelectorAll('.me-ed').length), 1); await sees('Your message stays as it was'); await press('Undo', '.toast-a'); await until(p, `document.querySelector('.me-ed textarea')?.value.endsWith(' FIRST')`, 'the first one is back')
    await pencil(0); await until(p, `!document.querySelector('.me-ed textarea')?.value.endsWith('FIRST')`, 'the second message'); await ready(); await add(' SECOND'); await pencil(0); await until(p, `document.querySelector('.me-ed textarea')?.value.endsWith(' FIRST')`, 'its pencil has the words')
    await p.key('Escape'); await gone('.me-ed'); await pencil(1); await until(p, `document.querySelector('.me-ed textarea')?.value.endsWith(' SECOND')`, 'the second one too'); assert.equal(await box(), '')
    // One that you cancelled begins with its own words again. Nothing is said when nothing was changed.
    await pencil(0); await until(p, `document.querySelector('.me-ed textarea') && !document.querySelector('.me-ed textarea').value.includes('SECOND')`, 'the first message'); assert.doesNotMatch(await field(), /FIRST/)
    await open(); await chat(T); await pencil(0); await ready(); await pencil(0); await wait(300); assert.equal(await p.run(() => document.body.innerText.includes('Your message stays as it was')), false)
  })

  await part('kept', async () => {
    // After a restart it stands there again, beside the draft in the box, and in no other chat.
    await open(); await chat(T); await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.type('A draft of my own'); await pencil(1); await ready(); assert.deepEqual(await stored(), [], 'nothing is kept before you change something'); await add(' KEPT'); await wait(400)
    await open('&keep', true); await chat('Where do we'); assert.equal(await field(), null); assert.equal((await box()).includes('KEPT'), false)
    await chat(T); await until(p, `document.querySelector('.me-ed textarea')?.value.endsWith(' KEPT')`, 'the changed message'); assert.equal(await box(), 'A draft of my own'); await sees('You can bring that back with one click')
    // Sent: it goes once, the draft stays, and nothing is left for the next start.
    await ready(); await press('Send', '.me-ed'); await gone('.me-ed'); await until(p, `window.said.some((r) => r.cmd === 'task.send')`, 'sent'); assert.match((await sent())[0].text, / KEPT$/); assert.equal((await sent()).length, 1); await wait(300); assert.deepEqual(await stored(), []); assert.equal(await box(), 'A draft of my own')
    for (const [how, end] of [['Cancel', () => press('Cancel', '.me-ed')], ['Esc', () => p.key('Escape')], ['a new message', () => press('Send as a new message', '.me-ed')]]) {
      await open(); await chat(T); await pencil(1); await ready(); await add(' GONE'); await until(p, `Object.keys(localStorage).some((k) => k.startsWith('draft:') && k.endsWith(':edit'))`, 'kept'); await end(); await gone('.me-ed'); await wait(300); assert.deepEqual(await stored(), [], how)
      await open('&keep', true); await chat(T); await wait(300); assert.equal(await field(), null, how); assert.equal((await box()).includes('GONE'), false, how)
    }
    // Two that you changed, over a restart.
    await open(); await chat(T); await pencil(0); await ready(); await add(' FIRST'); await pencil(0); await until(p, `!document.querySelector('.me-ed textarea')?.value.endsWith('FIRST')`, 'the second message'); await ready(); await add(' SECOND'); await open('&keep', true); await chat(T); await until(p, `document.querySelector('.me-ed textarea')?.value.endsWith(' SECOND')`, 'the open one'); await pencil(0); await until(p, `document.querySelector('.me-ed textarea')?.value.endsWith(' FIRST')`, 'the other one')
    // What isn't readable is left out, and the chat still opens.
    const [[key]] = await stored(); for (const bad of ['{', '{"on":"x","all":{"x":{"text":5}}}', '[]', '{"on":1}']) { await p.run((k, v) => localStorage.setItem(k, v), key, bad); await open('&keep', true); await chat(T); assert.equal(await field(), null, bad) }
  })

  await part('crash', async () => {
    await open(); await chat(T); await pencil(1); await ready(); await add(' CRASHED'); await p.crashRenderer(); await open('&keep', true); await chat(T); await until(p, `document.querySelector('.me-ed textarea')?.value.endsWith(' CRASHED')`, 'the changed message')
  })

  await part('attachments', async () => {
    // A picture you took off the message counts as a change too: Undo, a restart and sending all go by it.
    const G = 'Rewrite the hosting', chips = () => p.run(() => document.querySelectorAll('.me-ed .chip').length)
    await open(); await chat(G); await pencil(); await ready(); await there('.me-ed .chip'); assert.equal(await chips(), 1); await p.run(() => document.querySelector('.me-ed .chip button:last-of-type').click()); await until(p, `!document.querySelector('.me-ed .chip')`, 'taken off'); await p.run(() => document.querySelector('.me-ed textarea').focus()); await p.key('Escape'); await gone('.me-ed')
    await sees('Your message stays as it was'); await press('Undo', '.toast-a'); await there('.me-ed'); await wait(200); assert.equal(await chips(), 0)
    await open('&keep', true); await chat(G); await there('.me-ed'); await wait(200); assert.equal(await chips(), 0); await ready(); await press('Send as a new message', '.me-ed'); await until(p, `window.said.some((r) => r.cmd === 'task.send')`, 'sent'); assert.deepEqual((await sent())[0].files, [])
    // With other words, the picture stays with it.
    await open(); await chat(G); await pencil(); await ready(); await add(' Please.'); await open('&keep', true); await chat(G); await there('.me-ed .chip'); assert.match(await field(), / Please\.$/); await ready(); await press('Send as a new message', '.me-ed'); await until(p, `window.said.some((r) => r.cmd === 'task.send')`, 'sent'); assert.match((await sent())[0].files[0], /old-guide\.png$/)
  })

  const full = () => p.run(() => { const set = Storage.prototype.setItem; Storage.prototype.setItem = function (k, v) { if (k.startsWith('draft:')) throw new DOMException('Full', 'QuotaExceededError'); return set.call(this, k, v) }; window.freeSpace = () => { Storage.prototype.setItem = set } })
  await part('update', async () => {
    // A quiet restart for an update waits for it, and says that it isn't saved when the disk is full.
    let n = 0; const probe = async () => { n++; await p.run((n) => window.askTyped(n), n); await until(p, `window.updatesAsked.some((w) => w.probe === ${n})`, 'an answer'); return p.run((n) => window.updatesAsked.find((w) => w.probe === n), n) }
    const start = async () => { await open('&newversion'); await chat(T); await until(p, () => { if (typeof window.askTyped !== 'function') return false; window.askTyped(0); return window.updatesAsked.some((w) => w.probe === 0) }, 'the update check') }
    await start()
    assert.equal((await probe()).any, false); await pencil(1); await ready(); assert.equal((await probe()).any, false, 'an open field without a change'); await add(' UNSENT'); assert.equal((await probe()).any, true); assert.equal(!!(await probe()).saving, false)
    await full(); await add(' MORE'); assert.equal((await probe()).saving, true); assert.match(await field(), / UNSENT MORE$/); await p.run(() => window.freeSpace()); assert.equal(!!(await probe()).saving, false); assert.match((await stored())[0][1], /UNSENT MORE/)
    await p.run(() => document.querySelector('.me-ed textarea').focus()); await p.key('Escape'); await gone('.me-ed'); assert.equal((await probe()).any, false)
    // What nobody can see doesn't hold it up, and is still there: behind the pencil of another message, and in a part you went back from.
    await pencil(0); await ready(); await add(' FIRST'); await pencil(0); await until(p, `!document.querySelector('.me-ed textarea')?.value.endsWith('FIRST')`, 'the second message'); assert.equal((await probe()).any, false); await p.run(() => document.querySelector('.me-ed textarea').focus()); await p.key('Escape'); await gone('.me-ed'); assert.match((await stored())[0][1], / FIRST/)
    await start(); await pencil(1); await ready(); await add(' LATER'); await until(p, `localStorage.length && Object.values(localStorage).some((v) => v.includes(' LATER'))`, 'kept'); assert.equal((await probe()).any, true)
    await p.run(() => document.querySelector('[data-chat] [aria-label^="Go back to this message"]').click()); await there('.goback .go-c'); await press('Go back', '.goback .acts'); await gone('.goback'); await sees('Bring the newer part back'); await until(p, `document.querySelector('.chat .box textarea').value`, 'its words in the box'); assert.doesNotMatch(await box(), /LATER/)
    await p.run(() => { const e = document.querySelector('.chat .box textarea'); e.focus(); e.select() }); await p.key('Backspace'); await until(p, `!document.querySelector('.chat .box textarea').value`, 'an empty box'); await wait(400); assert.equal((await probe()).any, false, 'it left the chat'); assert.match((await stored())[0][1], / LATER/)
    await press('Bring the newer part back', '[data-chat]'); await until(p, `document.querySelector('.me-ed textarea')?.value.endsWith(' LATER')`, 'the field is back'); await wait(200); assert.equal((await probe()).any, true)
  })

  await part('window', async () => {
    // Into a window of its own and back into the main one, with the draft beside it.
    await open(); await chat(T); const id = await p.run(() => document.querySelector('.nav.task.on').dataset.key), k = `draft:${id}:edit`
    await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.type('A draft of my own'); await pencil(1); await ready(); await add(' MOVED'); await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.key('n', { ctrl: true, shift: true }); await there('.nav.task [aria-label="In its own window"]')
    await open('&keep&chat=' + encodeURIComponent(id), true); await until(p, `document.querySelector('.me-ed textarea')?.value.endsWith(' MOVED')`, 'in its own window'); assert.equal(await box(), 'A draft of my own'); await add(' AGAIN')
    await p.run(() => window.fromWindow({ is: 'close', attempt: 3 })); await until(p, `window.asked.some((w) => w.attempt === 3)`, 'the window hands over'); const reply = await p.run(() => window.asked.find((w) => w.attempt === 3)); assert.equal(reply.do, 'done'); assert.match(reply.draft[k], /MOVED AGAIN/)
    // The main window still has what it knew before. What comes back counts, also when it can't be written there.
    for (const disk of ['free', 'full']) {
      await open(); await chat(T); await pencil(1); await ready(); await add(' OLD'); await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.key('n', { ctrl: true, shift: true }); await there('.nav.task [aria-label="In its own window"]')
      if (disk === 'full') await full()
      await p.run((task, draft) => { window.fromWindow({ is: 'list', all: [] }); window.fromWindow({ is: 'left', task, draft, then: 'open' }) }, id, reply.draft); await until(p, `document.querySelector('.me-ed textarea')?.value.endsWith(' MOVED AGAIN')`, 'back in the main window: ' + disk); await until(p, `document.querySelector('.chat .box textarea').value === 'A draft of my own'`, 'with its draft')
    }
    // Sent in its own window: it doesn't come back.
    await open(); await chat(T); await pencil(1); await ready(); await add(' OLD'); await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.key('n', { ctrl: true, shift: true }); await there('.nav.task [aria-label="In its own window"]')
    await p.run((task) => { window.fromWindow({ is: 'list', all: [] }); window.fromWindow({ is: 'left', task, draft: {}, then: 'open' }) }, id); await until(p, `document.querySelector('.title h1')?.innerText.startsWith('Fix double') && document.querySelector('.chat .box textarea')`, 'the chat'); await wait(400); assert.equal(await field(), null)
    // It doesn't leave its window while it can't be written down.
    await open('&chat=' + encodeURIComponent(id)); await pencil(1); await ready(); await full(); await add(' STAYS'); await p.run(() => window.fromWindow({ is: 'close', attempt: 4 })); await until(p, `window.asked.some((w) => w.attempt === 4)`, 'an answer'); assert.equal(await p.run(() => window.asked.find((w) => w.attempt === 4).do), 'blocked'); assert.match(await field(), / STAYS$/)
  })
  if (failed.length) process.exitCode = 1
})
assert.deepEqual(failed, []); console.log('A changed message is never lost')
