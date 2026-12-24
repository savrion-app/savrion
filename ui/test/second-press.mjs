// What comes where you just pressed isn't meant for the second press: nothing goes to GitHub before its page was seen, Undo doesn't
// merge again, a restart isn't taken back, and Send doesn't stop the agent. A press after a moment works at once. With the real mouse and keys of Edge.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, only = process.argv[2], failed = []
await withEdge(async (p) => {
  const one = (sel, t) => `[...document.querySelectorAll(${str(sel)})].filter((b) => b.checkVisibility() && !b.closest('.leaving')).find((b) => (b.innerText.trim() || b.ariaLabel || '').startsWith(${str(t)}))`
  const there = (sel, t = '') => until(p, `!!(${one(sel, t)})`, `${sel} ${t}`), sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t)
  /// Where a button stands, once it stands still: a bar that still fills moves what is in it.
  const spot = async (sel, t) => {
    await there(sel, t); const at = () => p.run(`(() => { const r = ${one(sel, t)}?.getBoundingClientRect(); return r ? [r.left + r.width / 2, r.top + r.height / 2] : null })()`)
    for (let was = null, n = 0; n < 60; n++) { const now = await at(); if (now && str(now) === str(was)) return now; was = now; await wait(120) }
    throw new Error(`${sel} ${t} doesn't stand still`)
  }
  const press = async ([x, y], n = 1, at) => { for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : n, ...(at && { timestamp: at }) }) }
  /// Two presses of one hand: the second as soon as `then`, the new button in the same place, is there. A press carries the time of the hand, also
  /// when a full computer comes to it much later, so the second is never more than 400 ms after the first.
  const twice = async (at, then) => { const t = Date.now() / 1000; await press(at, 1, t); await until(p, `!!(${then})`, 'what comes after the first press'); await press(at, 2, Math.min(Date.now() / 1000, t + 0.4)) }
  /// Presses what comes the moment it is there, in the page itself: a busy computer can't make that a press of its own.
  const atOnce = async (find, first, act = 'b.click()') => {
    await p.run(`(() => { window.pressed = new Promise((ok) => { const look = () => { const b = ${find}; if (!b) return requestAnimationFrame(look); ${act}; ok(true) }; requestAnimationFrame(look) }) })()`)
    await first(); assert.equal(await p.run('window.pressed'), true); await wait(100)
  }
  const focus = async (sel, t) => { await there(sel, t); await p.run(`${one(sel, t)}.focus()`) }
  const key = (type, o = {}) => p.cdp('Input.dispatchKeyEvent', { type, key: 'Enter', windowsVirtualKeyCode: 13, ...(type === 'keyDown' && { text: '\r' }), ...o })
  /// Enter held down for a second, as Windows repeats it.
  const holdEnter = async (o) => { await key('keyDown', o); for (const end = Date.now() + 1000; Date.now() < end; await wait(35)) await key('keyDown', { ...o, autoRepeat: true }); await key('keyUp', { ...o }) }
  const said = (cmd) => p.run((cmd) => window.said.filter((r) => r.cmd === cmd).length, cmd), updates = () => p.run(`updatesAsked.map((w) => w.do + (w.anyway ? ' anyway' : '')).filter((x) => x !== 'state')`)
  /// Waits until this has gone out as often as meant: on a full computer that takes longer than any fixed wait. The checks after it see one too many.
  const goes = async (cmd, n = 1) => { await until(p, `window.said.filter((r) => r.cmd === ${str(cmd)}).length >= ${n}`, `${cmd} to go out`); await wait(100) }
  const updated = async (n) => { await until(p, `updatesAsked.filter((w) => w.do !== 'state').length >= ${n}`, 'the update to hear it'); await wait(100) }
  const open = async (q) => { await p.open(q); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen'); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }) }
  const task = async (t) => { await there('.nav.task', t); await press(await spot('.nav.task', t)) }
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1100, 760); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 500)}`) } }

  const send = one('.gh-send > .bar .b', 'Push and open'), ready = `${send}?.getAttribute('aria-disabled') !== 'true' && ${send}`
  await test('Pull request, a double click: its page, and nothing on GitHub', async () => {
    await open('?full'); await task('Fix double'); await twice(await spot('.review .bar .b', 'Pull request'), ready)
    await wait(700); assert.equal(await said('task.pull'), 0, 'nothing went out'); assert.ok(await p.run(`!!(${ready})`), 'the page is there')
    await press(await spot('.gh-send > .bar .b', 'Push and open')); await goes('task.pull'); assert.equal(await said('task.pull'), 1, 'one press later sends at once')
  })
  await test('Pull request in a folder, a double click', async () => {
    await open('?full&folder'); await task('Charge an order'); await twice(await spot('.b', 'Pull request'), ready); await wait(700); assert.equal(await said('task.pull'), 0)
  })
  await test('Pull request, with keys: Enter twice, and Ctrl Enter at once or held down', async () => {
    const begin = async () => { await open('?full'); await task('Fix double'); await focus('.review .bar .b', 'Pull request') }
    await begin(); await atOnce(ready, () => p.key('Enter'), `b.click(); dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, cancelable: true }))`); await wait(700); assert.equal(await said('task.pull'), 0, 'pressed twice')
    await begin(); await holdEnter(); await until(p, ready, 'the page'); assert.equal(await said('task.pull'), 0, 'held down'); await wait(400)
    // Also on the button itself, and also after the moment is over.
    await focus('.gh-send > .bar .b', 'Push and open'); await key('keyDown', { autoRepeat: true }); await key('keyDown', { autoRepeat: true, modifiers: 2 }); await key('keyUp'); await wait(100); assert.equal(await said('task.pull'), 0, 'still held')
    await p.key('Enter', { ctrl: true }); await goes('task.pull'); assert.equal(await said('task.pull'), 1, 'a press of its own sends at once')
  })

  const merge = one('.review .bar .b', 'Merge into')
  await test('Undo of a merge in the changes, a double click: it stays undone', async () => {
    await open('?full'); await task('Fix double'); await press(await spot('.review .bar .b', 'Merge into')); await sees('Nothing is merged yet'); await wait(700)
    await twice(await spot('.macts .b', 'Undo'), merge); await wait(700)
    assert.equal(await said('task.merge.undo'), 1); assert.equal(await said('task.merge'), 1, 'it doesn’t merge again'); assert.ok(await p.run(`!!(${merge})`))
    await press(await spot('.review .bar .b', 'Merge into')); await sees('Nothing is merged yet'); assert.equal(await said('task.merge'), 2, 'one press later merges at once')
  })

  for (const w of [1100, 560]) await test(`Undo of a merge in the chat, a double click, ${w} wide: it stays undone, and so does the screen`, async () => {
    await open('?full'); await task('Fix double'); await press(await spot('.review .bar .b', 'Chat')); await there('.b.to-main'); await p.size(w, 760); await wait(400)
    const go = async () => { await press(await spot('.b.to-main', 'Merge')); await there('.macts .b', 'Undo'); await wait(700) }, back = one('.b.to-main', 'Merge')
    await go(); await twice(await spot('.macts .b', 'Undo'), back); await wait(700)
    assert.equal(await said('task.merge'), 1, 'it doesn’t merge again'); assert.equal(await said('task.merge.undo'), 1); assert.equal(await p.run(`!!document.querySelector('.review:not(.leaving)')`), false, 'the chat stays')
    // Also right on the button that comes back.
    await go(); const undo = await spot('.macts .b', 'Undo'); await atOnce(back, () => press(undo)); await wait(300); assert.equal(await said('task.merge'), 2, 'only the two that were meant')
    await wait(400); await press(await spot('.b.to-main', 'Merge')); await there('.macts .b', 'Undo'); await goes('task.merge', 3); assert.equal(await said('task.merge'), 3, 'one press later merges at once')
  })

  const line = async (q) => { await open(q); await there('.nav.upd'); await press(await spot('.nav.upd', 'Restart to update')); await there('.upd-d .b', 'Restart'); await wait(700) }
  const fine = one('.upd-d .b', 'Fine')
  await test('Restart when agents finish, a double click: it still waits', async () => {
    await line('?full&newversion&busywork'); await twice(await spot('.upd-d .b', 'Restart when'), fine); await wait(700); assert.deepEqual(await updates(), ['install']); assert.ok(await p.run(`!!(${fine})`), 'it says that it waits')
    await press(await spot('.upd-d .b', 'Don’t restart')); await updated(2); assert.deepEqual(await updates(), ['install', 'cancel'], 'one press later takes it back at once')
  })
  await test('Restart with keys: Enter twice or held down leaves the window that says it waits', async () => {
    await line('?full&newversion&busywork'); await focus('.upd-d .b', 'Restart when'); await atOnce(fine, () => p.key('Enter')); await wait(200); assert.ok(await p.run(`!!(${fine})`), 'twice')
    await line('?full&newversion&busywork'); await focus('.upd-d .b', 'Restart when'); await holdEnter(); await wait(200); assert.ok(await p.run(`!!(${fine})`), 'held down'); assert.deepEqual(await updates(), ['install'])
    await focus('.upd-d .b', 'Fine'); await p.key('Enter'); await until(p, `!document.querySelector('.upd-d')`, 'Enter closes it')
  })
  await test('Restart anyway comes in the same place, and Enter on the line doesn’t restart unseen', async () => {
    await line('?full&newversion&serves'); await twice(await spot('.upd-d .b', 'Restart'), one('.upd-d .b', 'Restart anyway')); await wait(700); assert.deepEqual(await updates(), ['install'], 'the programs still run')
    await press(await spot('.upd-d .b', 'Restart anyway')); await updated(2); assert.deepEqual(await updates(), ['install', 'install anyway'])
    await open('?full&newversion'); await focus('.nav.upd', 'Restart to update'); await atOnce(one('.upd-d .b', 'Restart'), () => p.key('Enter')); await wait(200); assert.deepEqual(await updates(), [], 'the window was not seen yet')
  })

  const stop = `document.querySelector('.chat .box .send[aria-label=Stop]')`, sent = async (stops, why) => { assert.equal(await said('task.send'), 1, 'sent once'); assert.equal(await said('task.stop'), stops, why) }
  /// The other press of one hand on Send, made in the page as soon as Stop is there. It has the time of that moment, so when Stop comes too late for
  /// one hand it would be a press of its own, which may stop. It isn't made then: the real pair above shows what happens.
  const other = (ms, detail) => `if (performance.now() - sentAt < ${ms}) b.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: ${detail} }))`, watch = `addEventListener('click', (e) => { window.sentAt ??= e.timeStamp }, true)`
  /// A task that is done, with a message of yours in its box.
  const words = async (w) => { await p.size(1100, 760); await open('?full'); await task('Fix double'); await press(await spot('.review .bar .b', 'Chat')); await there('.chat .box textarea'); await p.size(w, 760); await wait(400); await p.run(`document.querySelector('.chat .box textarea').focus()`); await p.type('Also log the order'); await there('.chat .box .send', 'Send') }
  for (const w of [1100, 560]) await test(`Send, a double click, ${w} wide: the agent works on, and Stop stops at once`, async () => {
    await words(w); const at = await spot('.chat .box .send', 'Send'); await twice(at, stop); await wait(150); await sent(0, 'the second press doesn’t stop it')
    await wait(500); await press(at); await goes('task.stop'); await sent(1, 'one press later stops at once')
    // Right on the button that comes, whatever the computer makes of the pair.
    await words(w); await p.run(watch); await atOnce(stop, async () => press(await spot('.chat .box .send', 'Send')), other(900, 2)); await sent(0, 'pressed at once')
    await p.key('Escape'); await goes('task.stop'); await sent(1, 'Escape stops at once')
    // Three quick clicks: the third comes after the half second. On a computer too slow for that it proves nothing, so it isn't pressed then.
    await words(w); await p.run(watch)
    await atOnce(stop, async () => press(await spot('.chat .box .send', 'Send')), `setTimeout(() => { if (performance.now() - sentAt < 900) b.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 3 })) }, Math.max(0, sentAt + 600 - performance.now()))`); await wait(700); await sent(0, 'three clicks')
  })
  await test('Send with keys: Enter twice or held down sends once and stops nothing', async () => {
    const button = `document.querySelector('.chat .box .send').focus()`
    await words(1100); await p.key('Enter'); await p.key('Enter'); await until(p, `!!${stop}`, 'Stop'); await p.key('Enter'); await wait(100); await sent(0, 'in the box, twice')
    /* Stop takes a press by hand once it could be seen. */ await p.run(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(ok, 200))))); await press(await spot('.chat .box .send', 'Stop')); await goes('task.stop'); await sent(1, 'Stop after Enter')
    await words(1100); await holdEnter(); await wait(100); await sent(0, 'in the box, held down')
    await words(1100); await p.run(button); await p.run(watch); await atOnce(stop, () => p.key('Enter'), other(450, 0)); await sent(0, 'on the button, twice')
    await wait(500); await p.run(button); await p.key('Enter'); await goes('task.stop'); await sent(1, 'Enter on Stop, later')
    await words(1100); await p.run(button); await holdEnter(); await wait(100); await sent(0, 'on the button, held down')
  })
  await test('Stop right after Enter stops at once', async () => { await words(1100); await atOnce(stop, () => p.key('Enter')); await goes('task.stop'); await sent(1) })
})
if (failed.length) { console.log(`${failed.length} failed`); process.exit(1) }
