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
  if (failed.length) process.exitCode = 1
})
assert.deepEqual(failed, []); console.log('A changed message is never lost')
