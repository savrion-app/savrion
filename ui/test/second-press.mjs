// What comes where you just pressed isn't meant for the second press: nothing goes to GitHub before its page was seen, Undo doesn't
// merge again, and a restart isn't taken back. A press after a moment works at once. With the real mouse and keys of Edge.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, only = process.argv[2], failed = []
await withEdge(async (p) => {
  const one = (sel, t) => `[...document.querySelectorAll(${str(sel)})].filter((b) => b.checkVisibility() && !b.closest('.leaving')).find((b) => (b.innerText.trim() || b.ariaLabel || '').startsWith(${str(t)}))`
  const there = (sel, t = '') => until(p, `!!(${one(sel, t)})`, `${sel} ${t}`), sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t)
  const spot = async (sel, t) => { await there(sel, t); return p.run(`(() => { const r = ${one(sel, t)}.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2] })()`) }
  const press = async ([x, y], n = 1) => { for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : n }) }
  /// Two presses of one hand: the second as soon as `then`, the new button in the same place, is there.
  const twice = async (at, then) => { await press(at); await until(p, `!!(${then})`, 'what comes after the first press'); await press(at, 2) }
  const focus = async (sel, t) => { await there(sel, t); await p.run(`${one(sel, t)}.focus()`) }
  const key = (type, o = {}) => p.cdp('Input.dispatchKeyEvent', { type, key: 'Enter', windowsVirtualKeyCode: 13, ...(type === 'keyDown' && { text: '\r' }), ...o })
  /// Enter held down for a second, as Windows repeats it.
  const holdEnter = async (o) => { await key('keyDown', o); for (const end = Date.now() + 1000; Date.now() < end; await wait(35)) await key('keyDown', { ...o, autoRepeat: true }); await key('keyUp', { ...o }) }
  const said = (cmd) => p.run((cmd) => window.said.filter((r) => r.cmd === cmd).length, cmd), updates = () => p.run(`updatesAsked.map((w) => w.do + (w.anyway ? ' anyway' : '')).filter((x) => x !== 'state')`)
  const open = async (q) => { await p.open(q); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen'); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }) }
  const task = async (t) => { await there('.nav.task', t); await press(await spot('.nav.task', t)) }
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1100, 760); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 500)}`) } }

  const send = one('.gh-send > .bar .b', 'Push and open'), ready = `${send}?.getAttribute('aria-disabled') !== 'true' && ${send}`
  await test('Pull request, a double click: its page, and nothing on GitHub', async () => {
    await open('?full'); await task('Fix double'); await twice(await spot('.review .bar .b', 'Pull request'), ready)
    await wait(700); assert.equal(await said('task.pull'), 0, 'nothing went out'); assert.ok(await p.run(`!!(${ready})`), 'the page is there')
    await press(await spot('.gh-send > .bar .b', 'Push and open')); await wait(200); assert.equal(await said('task.pull'), 1, 'one press later sends at once')
  })
  await test('Pull request in a folder, a double click', async () => {
    await open('?full&folder'); await task('Charge an order'); await twice(await spot('.b', 'Pull request'), ready); await wait(700); assert.equal(await said('task.pull'), 0)
  })
  await test('Pull request, with keys: Enter twice, and Ctrl Enter at once or held down', async () => {
    const begin = async () => { await open('?full'); await task('Fix double'); await focus('.review .bar .b', 'Pull request') }
    await begin(); await p.key('Enter'); await until(p, ready, 'the page'); await p.key('Enter'); await p.key('Enter', { ctrl: true }); await wait(700); assert.equal(await said('task.pull'), 0, 'pressed twice')
    await begin(); await holdEnter(); await until(p, ready, 'the page'); assert.equal(await said('task.pull'), 0, 'held down'); await wait(400)
    // Also on the button itself, and also after the moment is over.
    await focus('.gh-send > .bar .b', 'Push and open'); await key('keyDown', { autoRepeat: true }); await key('keyDown', { autoRepeat: true, modifiers: 2 }); await key('keyUp'); await wait(100); assert.equal(await said('task.pull'), 0, 'still held')
    await p.key('Enter', { ctrl: true }); await wait(200); assert.equal(await said('task.pull'), 1, 'a press of its own sends at once')
  })

  const merge = one('.review .bar .b', 'Merge into')
  await test('Undo of a merge in the changes, a double click: it stays undone', async () => {
    await open('?full'); await task('Fix double'); await press(await spot('.review .bar .b', 'Merge into')); await sees('Nothing is merged yet'); await wait(700)
    await twice(await spot('.macts .b', 'Undo'), merge); await wait(700)
    assert.equal(await said('task.merge.undo'), 1); assert.equal(await said('task.merge'), 1, 'it doesn’t merge again'); assert.ok(await p.run(`!!(${merge})`))
    await press(await spot('.review .bar .b', 'Merge into')); await sees('Nothing is merged yet'); assert.equal(await said('task.merge'), 2, 'one press later merges at once')
  })

  const line = async (q) => { await open(q); await there('.nav.upd'); await press(await spot('.nav.upd', 'Restart to update')); await there('.upd-d .b', 'Restart'); await wait(700) }
  const fine = one('.upd-d .b', 'Fine')
  await test('Restart when agents finish, a double click: it still waits', async () => {
    await line('?full&newversion&busywork'); await twice(await spot('.upd-d .b', 'Restart when'), fine); await wait(700); assert.deepEqual(await updates(), ['install']); assert.ok(await p.run(`!!(${fine})`), 'it says that it waits')
    await press(await spot('.upd-d .b', 'Don’t restart')); await wait(100); assert.deepEqual(await updates(), ['install', 'cancel'], 'one press later takes it back at once')
  })
  await test('Restart with keys: Enter twice or held down leaves the window that says it waits', async () => {
    await line('?full&newversion&busywork'); await focus('.upd-d .b', 'Restart when'); await p.key('Enter'); await until(p, fine, 'it waits'); await p.key('Enter'); await wait(200); assert.ok(await p.run(`!!(${fine})`), 'twice')
    await line('?full&newversion&busywork'); await focus('.upd-d .b', 'Restart when'); await holdEnter(); await wait(200); assert.ok(await p.run(`!!(${fine})`), 'held down'); assert.deepEqual(await updates(), ['install'])
    await focus('.upd-d .b', 'Fine'); await p.key('Enter'); await until(p, `!document.querySelector('.upd-d')`, 'Enter closes it')
  })
  await test('Restart anyway comes in the same place, and Enter on the line doesn’t restart unseen', async () => {
    await line('?full&newversion&serves'); await twice(await spot('.upd-d .b', 'Restart'), one('.upd-d .b', 'Restart anyway')); await wait(700); assert.deepEqual(await updates(), ['install'], 'the programs still run')
    await press(await spot('.upd-d .b', 'Restart anyway')); await wait(100); assert.deepEqual(await updates(), ['install', 'install anyway'])
    await open('?full&newversion'); await focus('.nav.upd', 'Restart to update'); await p.key('Enter'); await there('.upd-d .b', 'Restart'); await p.key('Enter'); await wait(200); assert.deepEqual(await updates(), [], 'the window was not seen yet')
  })
})
if (failed.length) { console.log(`${failed.length} failed`); process.exit(1) }
