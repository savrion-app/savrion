// Going on after a merge, with the real keys of Edge: merge from the chat, from Review, Undo, and the next round in the same chat.
// Pictures too: SHOTS=<folder> node test/merge.mjs
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, shots = process.env.SHOTS
await withEdge(async (p) => {
  const has = (t) => `document.body.innerText.includes(${str(t)})`, sees = (t, ms) => until(p, has(t), t, ms), there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms)
  const shot = async (name) => { if (shots) { await wait(450); writeFileSync(join(shots, name + '.png'), Buffer.from((await p.cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64')) } }
  const press = (sel, t) => p.run(`(() => { const b = [...document.querySelectorAll(${str(sel)})].find((b) => b.innerText.trim().startsWith(${str(t)})); if (!b) throw new Error(${str('No button ' + t)}); b.click() })()`)
  const chat = () => p.run(`!!document.querySelector('.chat') && !document.querySelector('.review')`), box = () => p.run(`document.activeElement?.tagName`), hint = () => p.run(`document.querySelector('.box textarea')?.placeholder`)
  // The names in the sidebar, with what is folded under Merged after the line of it.
  const side = () => p.run(`[...document.querySelectorAll('.side-l [data-line]')].filter((x) => x.dataset.line !== 'none').map((x) => x.dataset.line === 'fold' ? '--' : x.querySelector('[title],span')?.title || x.innerText.trim())`)
  // Not the copy that fades out: nobody can click that either.
  const open = async (t) => { await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith(${str(t)}) && !b.closest('.leaving'))`, t); await p.run(`(() => { const b = [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(${str(t)}) && !b.closest('.leaving')); if (!b) throw new Error('No task'); b.click() })()`) }
  // The page itself writes down what happened.
  const note = () => p.run(() => {
    window.old = null; window.notes?.disconnect(); let merged = document.body.innerText.includes('Go on here whenever')
    window.notes = new MutationObserver(() => {
      const now = document.body.innerText.includes('Go on here whenever'); if (!now || merged) { merged = now; return }
      // Old news goes with the merge, within a few frames. What fades out has gone: a copy without buttons, only for the eye (motion.ts). It would also go by itself after 3 seconds, so waiting for it proves nothing.
      merged = true; let n = 5; const look = () => { if (n--) return requestAnimationFrame(look); window.old = [...document.querySelectorAll('.toast-a .toast:not(.leaving)')].some((x) => x.innerText.includes('Nothing was merged')) }; look()
    })
    window.notes.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['class'] })
  })
  const focus = () => until(p, `document.activeElement?.matches('.box textarea')`, 'the message box is ready')
  const say = async (t) => { await p.run(`document.querySelector('.box textarea').focus()`); await p.type(t); await p.key('Enter') }
  const toChat = async (t) => { await open(t); await wait(200); await until(p, `document.querySelector('.chat .box') || [...document.querySelectorAll('.review .bar .b')].some((b) => b.innerText.trim().startsWith('Chat'))`, 'the chat or the review'); if (!(await chat())) await press('.review .bar .b', 'Chat'); await there('.chat .box') }

  for (const [w, h] of [[1440, 900], [1000, 700], [480, 720]]) {
    const at = `${w}`, wide = w > 800
    await p.size(w, h); await p.open('?full&speed=6'); await there('.app > main'); await until(p, `innerWidth < 800 || document.querySelector('.nav.task')`, 'the tasks'); await wait(300)
    const menu = async () => { if (!wide) { await p.run(`document.querySelector('.show-side')?.click()`); await wait(250) } }
    // ---------- ready, in the chat
    await menu(); const before = await side(), i = before.findIndex((t) => t.startsWith('Fix double'))
    await toChat('Fix double'); await until(p, `[...document.querySelectorAll('.b.to-main')].some((b) => b.getAttribute('aria-disabled') !== 'true')`, 'Merge next to Read the changes')
    assert.ok(await p.run(`[...document.querySelectorAll('.b')].filter((b) => b.offsetParent && /^Merge/.test(b.innerText)).length === 1 && [...document.querySelectorAll('.b')].some((b) => b.innerText.trim() === 'Read the changes')`), 'one Merge, next to Read the changes')
    await shot(`ready-${at}`)
    await press('.b.to-main', 'Merge'); await sees('Nothing is merged yet'); assert.ok(await chat(), 'you stay in the chat'); await shot(`counting-${at}`)
    await p.key('z', { ctrl: true }); await until(p, `!${has('Nothing is merged yet')}`, 'Undo'); assert.ok(await p.run(has('You took back the merge before it began')))
    await until(p, `document.querySelector('.b.to-main')?.getAttribute('aria-disabled') !== 'true'`, 'Merge again'); /* After Undo the buttons rest at first, see second-press.mjs. */ await wait(700)
    await p.key('M', { ctrl: true, shift: true }); await sees('Merge now'); await note(); await press('.macts .b', 'Merge now')
    await sees('Go on here whenever you like'); assert.ok(await chat()); await until(p, `window.old !== null`, 'the frames after the merge'); assert.equal(await p.run(`window.old`), false, 'old news is gone'); assert.match(await hint(), /^What’s next\? Claude goes on from the newest main/)
    await focus(); await shot(`merged-${at}`)
    // ---------- its place in the sidebar
    await menu(); const now = await side(); assert.equal(now.findIndex((t) => t.startsWith('Fix double')), i, 'it keeps its place')
    assert.ok(await p.run(`!![...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Fix double')).querySelector('svg[aria-label=Merged]')`), 'with a merged mark')
    if (!wide) { await p.key('Escape'); await wait(250) }
    // ---------- the next round, in the same chat
    // What counts is the outcome of the round: it can be over before a busy computer drew it.
    await say('Also keep it in the log'); await sees('Only this file changed since the merge'); // Nothing but a new round takes this line away, so waiting a moment for the next drawing is as strict as looking once.
    await until(p, `!${has('Go on here whenever')}`, 'the line of the merge is gone', 2000)
    assert.equal(await p.run(`[...document.querySelectorAll('.bubble')].filter((b) => b.innerText.includes('Also keep it in the log')).length`), 1, 'the message is there once'); await until(p, `document.querySelector('.b.to-main')`, 'ready again'); await shot(`round-two-${at}`)
    await press('.b', 'Read the changes'); await there('.review .sect'); assert.equal(await p.run(`document.querySelectorAll('.review .sect').length`), 1, 'only the second round')
    assert.ok(!(await p.run(has('since you looked'))))
    // ---------- from Review you come back to the chat
    await press('.review .bar .b', 'Merge into'); await sees('Nothing is merged yet'); await press('.macts .b', 'Merge now'); await until(p, `document.querySelector('.chat') && !document.querySelector('.review')`, 'back in the chat')
    await sees('Go on here whenever you like'); await focus()
    // ---------- a merged task in Review: the way back is the main button
    await p.key('ArrowLeft', { alt: true }); await there('.review .bar .b.pri'); assert.ok(await p.run(`[...document.querySelectorAll('.review .bar .b')].some((b) => /New task/.test(b.innerText + (b.getAttribute('aria-label') ?? '')))`), 'a new task is near')
    assert.equal(await p.run(`document.querySelector('.review .bar .b.pri').innerText.trim()`), 'Go on in the chat'); await shot(`review-merged-${at}`)
    await press('.review .bar .b', 'Go on in the chat'); await there('.chat .box'); await focus()
    assert.deepEqual(p.errors, []); console.log(`${w} x ${h} works`)
  }

  // Somebody who reads on during the 10 seconds stays in Review.
  await p.size(1440, 900); await p.open('?full&speed=6'); await there('.app > main'); await until(p, `innerWidth < 800 || document.querySelector('.nav.task')`, 'the tasks'); await wait(300); await open('Fix double'); await there('.review .sect'); await wait(300)
  await press('.review .bar .b', 'Merge into'); await sees('Nothing is merged yet'); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 900, y: 400, deltaX: 0, deltaY: 200 }); await wait(100)
  await press('.macts .b', 'Merge now'); await sees('Go on in the chat'); await wait(400); assert.ok(!(await chat()), 'your place stays')

  // Two days later. What is open stays in its place, also while you look at it. Once you leave, it's under Merged, and going on brings it back.
  await p.open('?full&speed=6'); await there('.app > main'); await until(p, `innerWidth < 800 || document.querySelector('.nav.task')`, 'the tasks'); await wait(300); await open('Faster photo'); await wait(300)
  const among = () => p.run(`[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith('Faster photo'))`), fold = () => p.run(`!!document.querySelector('.side-l .nav.quiet')`)
  assert.ok(!(await fold()), 'today nothing is put away')
  await p.run(() => { const was = Date.now; Date.now = () => was() + 2 * 864e5 }); await p.key('b', { ctrl: true }); await wait(300); await p.key('b', { ctrl: true }); await wait(400); assert.ok(await among(), 'open: it stays')
  // One that still needs you, because what was answered goes to Earlier as well.
  // The one you leave stays open until the file of the next screen is there, and only then it goes.
  assert.ok(await fold(), 'Earlier holds the others already'); await open('Fix double'); await until(p, `![...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith('Faster photo') && !b.closest('.leaving'))`, 'gone to Earlier'); await p.settled()
  await p.run(`document.querySelector('.side-l .nav.quiet').click()`); await wait(300); await open('Faster photo'); await wait(300); if (!(await chat())) await press('.review .bar .b', 'Go on in the chat'); await there('.chat .box')
  await say('Why?'); await until(p, `(() => { const l = [...document.querySelectorAll('.side-l .nav')], i = l.findIndex((b) => b.title?.startsWith('Faster photo')), f = l.findIndex((b) => b.classList.contains('quiet')); return i >= 0 && (f < 0 || i < f) })()`, 'back among the others'); console.log('Merged, two days later, works')

  // A file that changed after the agent was done never slips in with a merge from the chat.
  await p.open('?full&speed=6'); await there('.app > main'); await until(p, `innerWidth < 800 || document.querySelector('.nav.task')`, 'the tasks'); await wait(300); await toChat('Fix double'); await until(p, `document.querySelector('.b.to-main')?.getAttribute('aria-disabled') !== 'true'`, 'Merge'); await p.run(() => window.savrionDemo.sneak('Fix double charge', 'payments/keys.ts'))
  await press('.b.to-main', 'Merge')
  await sees('Look at them before you merge'); assert.ok(!(await p.run(has('Nothing is merged yet')))); await shot('changed-later')
  assert.deepEqual(p.errors, [])
})
