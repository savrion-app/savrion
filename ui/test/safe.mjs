// What must go on working: shortcuts on every keyboard, the rest of the window when one part breaks, undo in the box.
// Run one part with: node test/safe.mjs keys
import assert from 'node:assert/strict'
import { till, until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], failed = [], str = JSON.stringify
/// Files that can't be read, as when a disk or a scanner refuses them for a moment.
let refused = null
let asked = 0
const more = (q, a, { pathname }) => { if (!refused?.test(pathname)) return false; asked++; q.socket.destroy(); return true }
await withEdge(async (p) => {
  const there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms), not = (s) => until(p, `!document.querySelector(${str(s)})`, `no ${s}`)
  const has = (t) => p.run((t) => document.body.innerText.includes(t), t), sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t)
  const open = async (q = '?full&still', t) => { await p.open(q); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts'); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }); if (t) await task(t) }
  const task = async (t) => { await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t); await wait(250) }
  const said = (cmd) => p.run((cmd) => window.said.splice(0).filter((r) => r.cmd === cmd).map((r) => r.args), cmd)
  const focus = (s) => p.run((s) => document.querySelector(s).focus(), s), text = () => p.run(() => document.querySelector('.box textarea').value)
  const mouse = async (x, y, button = 'left', times = 1) => { await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y }); for (let k = 1; k <= times; k++) for (const type of ['mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button, clickCount: k }); await wait(60) }
  const spot = (s, i = 0) => p.run((s, i) => { const r = [...document.querySelectorAll(s)].at(i).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] }, s, i)
  /// As the keyboard of Windows says it: the sign of the layout, the place of the key, and the number of the key.
  const key = async (sign, code, vk, { ctrl, alt, shift } = {}) => {
    const modifiers = (alt ? 1 : 0) + (ctrl ? 2 : 0) + (shift ? 8 : 0), text = !ctrl && !alt ? sign : undefined
    await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: sign, code, text, modifiers, windowsVirtualKeyCode: vk }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: sign, code, modifiers, windowsVirtualKeyCode: vk }); await wait(80)
  }
  const ctrl = (sign, letter, more = {}) => key(sign, 'Key' + letter, letter.charCodeAt(0), { ctrl: true, ...more })
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1440, 900); p.errors.length = 0; try { await f(); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 400)}\n     ${/safe.mjs:\d+/.exec(e.stack.split('\n').slice(1).filter((l) => l.includes('safe.mjs')).join())?.[0]}`) } }

  // N, B, K, P, A and F on each.
  const boards = { Russian: 'тилзфа', Ukrainian: 'тилзфа', Greek: 'νβκπαφ', Hebrew: 'מנלפשכ', Arabic: ['ى', 'لا', 'ن', 'ح', 'ش', 'ب'] }
  for (const [name, s] of Object.entries(boards)) await test(`keys: ${name}`, async () => {
    const [n, b, k, pp, a, f] = s
    await open('?full&still', 'Upgrade to Vite 8'); await focus('.box textarea')
    await ctrl(b, 'B'); await not('aside.side'); await ctrl(b, 'B'); await there('aside.side')
    await ctrl(k, 'K'); await there('.dialog input'); await p.key('Escape'); await not('.dialog')
    await ctrl(a, 'A'); await there('.scroll.whole'); await p.key('Escape')
    await focus('.box textarea'); await ctrl(f, 'F'); await there('[role=search] input'); await p.key('Escape')
    await key(name === 'Hebrew' ? 'ת' : name === 'Arabic' ? 'و' : 'б', 'Comma', 188, { ctrl: true }); await there('.set-find'); await p.key('Escape'); await not('.set-find')
    await ctrl(pp, 'P'); await there('.ft'); await ctrl(n, 'N'); await until(p, `!document.querySelector('[data-chat]')`, 'a new task')
    // Typing stays typing.
    await focus('.box textarea'); await p.run(() => document.querySelector('.box textarea').select()); await key(n[0], 'KeyN', 78); assert.equal(await text(), n[0])
  })
  await test('keys: letters in Review, and in the terminal', async () => {
    await open('?full&still', 'Fix double charge'); await there('.review .sect'); await key('у', 'KeyE', 69); await until(p, `document.querySelector('.review [aria-pressed=true], .review .sect.read, .review .read')`, 'a file that is read')
    // Enter can arrive as soon as the terminal button is drawn.
    await p.run(() => {
      const observer = new MutationObserver(() => {
        const button = document.querySelector('.sh-none .b')
        if (!button) return
        window.terminalFocused = button === document.activeElement
        observer.disconnect()
      })
      observer.observe(document.body, { childList: true, subtree: true })
    })
    await p.key('`', { ctrl: true }); await until(p, `document.querySelector('.sh-none .b, .sh-x')`, 'the terminal')
    assert.equal(await p.run(() => window.terminalFocused), true, 'the first terminal button has keyboard focus when mounted')
    await p.key('Enter'); await there('.sh-x'); await wait(500)
    await p.type('hello'); await p.key('Enter'); await wait(250); await said('')
    await ctrl('с', 'C'); assert.deepEqual((await said('term.input')).map((a) => a.data), ['\x03'], 'without a selection it stops the program')
    const [x, y] = await p.run(() => { const r = document.querySelector('.sh-x').getBoundingClientRect(); return [r.left + 40, r.top + 10] }); await mouse(x, y, 'left', 2); await there('.sh-add')
    await p.run(() => { navigator.clipboard.writeText = (t) => { window.clip = t; return Promise.resolve() } }); await ctrl('с', 'C'); await wait(100)
    assert.ok(await p.run(() => window.clip), 'it copies'); assert.deepEqual(await said('term.input'), [], 'and stops nothing')
    await ctrl('а', 'F'); await there('.finder input')
  })
  await test('keys: AltGr types, and is never a shortcut', async () => {
    await open('?full&still', 'Upgrade to Vite 8'); await focus('.box textarea')
    // Both ways a browser can say it. German @ { }, Polish ż ń, French # |, Dutch € ².
    const all = [['@', 'KeyQ'], ['€', 'KeyE'], ['ń', 'KeyN'], ['ż', 'KeyZ'], ['µ', 'KeyM'], ['#', 'Digit3'], ['|', 'Digit6'], ['²', 'Digit2'], ['`', 'Digit7'], ['{', 'KeyB'], ['b', 'KeyB'], ['…', 'KeyK']]
    const was = await p.run(() => JSON.stringify([...document.querySelectorAll('aside, .panel, [data-chat], .menu, .dialog')].map((e) => e.className)))
    const kept = await p.run((all) => all.flatMap(([key, code]) => [false, true].map((both) => [key, both, document.querySelector('.box textarea').dispatchEvent(new KeyboardEvent('keydown', { key, code, ctrlKey: both && key !== 'b', altKey: both && key !== 'b', modifierAltGraph: true, bubbles: true, cancelable: true }))])).filter(([, , ok]) => !ok), all)
    assert.deepEqual(kept, [], 'nothing takes the key away'); await wait(100)
    assert.equal(await p.run(() => JSON.stringify([...document.querySelectorAll('aside, .panel, [data-chat], .menu, .dialog')].map((e) => e.className))), was)
  })
  await test('keys: French and Czech digits', async () => {
    await open('?full&still', 'Upgrade to Vite 8'); await focus('.box textarea'); const zoom = () => p.run(() => JSON.parse(localStorage.getItem('zoom') ?? '1'))
    // Ctrl 1 to 9 open the chats in the sidebar by the place of the key, so the - on the French 6 and the + on the Czech 1 don't zoom.
    await key('-', 'Digit6', 54, { ctrl: true }); assert.equal(await zoom(), 1, 'French Ctrl 6 is a chat'); await key('+', 'Digit1', 49, { ctrl: true }); assert.equal(await zoom(), 1, 'Czech Ctrl 1 is a chat')
    await key('-', 'NumpadSubtract', 109, { ctrl: true }); assert.equal(await zoom(), 0.9, 'Ctrl - beside the numbers'); await key('à', 'Digit0', 48, { ctrl: true }); assert.equal(await zoom(), 1)
    await key('+', 'NumpadAdd', 107, { ctrl: true }); assert.equal(await zoom(), 1.1, 'Ctrl + beside the numbers'); await key('é', 'Digit0', 48, { ctrl: true }); assert.equal(await zoom(), 1)
    await task('Show canc'); await there('.card'); await wait(900); await said('')
    await key('&', 'Digit1', 49, { alt: true }); await until(p, `window.said.some((r) => r.cmd === 'task.answer')`, 'Alt & is Alt 1')
  })

  for (const [name, go, rest] of [
    ['settings', () => p.key(',', { ctrl: true }), null], ['side', null, '.box textarea'], ['bar', null, '.box textarea'], ['screen', null, 'aside.side .nav.task'], ['toast', null, '.box textarea'], ['autos', () => p.run(() => [...document.querySelectorAll('.nav')].find((b) => b.innerText.startsWith('Automations')).click()), 'aside.side .nav.task'],
  ]) await test(`broken: ${name}`, async () => {
    await open('?full&still', 'Upgrade to Vite 8'); await focus('.box textarea'); await p.run(() => document.querySelector('.box textarea').select()); await p.type('my words')
    await p.run((n) => { window.breaks = n }, name)
    if (go) await go(); else await ctrl('b', 'B').then(() => ctrl('b', 'B'))
    await wait(300); assert.notEqual(await p.run(() => document.querySelector('#root').innerText.trim()), '', 'the window is not empty')
    if (rest) await there(rest)
    assert.ok(await p.run(() => [...document.querySelectorAll('.win.close')].some((b) => b.offsetParent)), 'the window can be closed')
    if (name === 'toast') return
    await there(name === 'bar' ? '.title .b.gho' : '.empty .b'); if (process.env.SHOTS) (await import('node:fs')).writeFileSync(`${process.env.SHOTS}/broken-${name}.png`, await p.shot())
    await p.run(() => { window.breaks = '' }); await p.run((bar) => document.querySelector(bar ? '.title .b.gho' : '.empty .b').click(), name === 'bar'); await not('.empty[role=alert]')
    if (name === 'settings') { await there('.set-find'); await p.key('Escape'); await there('.box textarea') }
    if (name !== 'autos') assert.equal(await text(), 'my words')
  })
  await test('broken: everything, with a way back', async () => {
    const { identifier } = await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: 'if (!sessionStorage.tried) { sessionStorage.tried = 1; window.breaks = "whole" }' })
    await p.open('?full&still'); await sees('Load the window again'); assert.ok(await p.run(() => !!document.querySelector('.win.close')?.offsetParent)); if (process.env.SHOTS) (await import('node:fs')).writeFileSync(`${process.env.SHOTS}/broken-whole.png`, await p.shot())
    await p.run(() => { document.querySelector('.empty .b').click() }); await there('.box textarea'); await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier }); await p.run(() => sessionStorage.clear())
  })
  await test('broken: what was kept by another version', async () => {
    const { identifier } = await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: 'if (!sessionStorage.tried) { sessionStorage.tried = 1; Storage.prototype.clear = () => {}; localStorage.setItem("world", JSON.stringify({ projects: 3, tasks: [{}], agents: null })) }' })
    await p.open('?full&still', true); await there('.box textarea'); await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier }); await p.run(() => sessionStorage.clear())
  })

  // Before the engine tells its first list, the list of shortcuts and the small messages are already asked for. With `backup` the
  // demo holds that list back, so that what fails does so on these first screens, and not in the app after them.
  const early = async (file, backup) => {
    refused = file; await p.open('?full&still&backup'); await until(p, `window.fromBackup && document.querySelector('.first-app')`, 'the first screen')
    if (backup) { await p.run(() => window.fromBackup({ on: true, done: null })); await until(p, `document.querySelector('[data-backup]') || document.querySelector('[role=alert]')`, 'the backup') }
    await till(() => p.errors.some((e) => file.test(e)), 'the file was asked for, and refused'); await wait(500)
  }
  const broke = () => p.run(() => document.querySelector('[role=alert]')?.innerText ?? '')
  for (const [when, backup] of [['a first start', false], ['the backup of an upgrade', true]]) {
    await test(`broken: the list of shortcuts can’t be read at ${when}`, async () => {
      try {
        await early(/assets\/shortcuts-/, backup); assert.equal(await broke(), '', 'nothing says that the window broke'); if (backup) await there('[data-backup]')
        await p.run(() => window.fromBackup({ on: false, done: null })); await there('.nav.task'); await there('.box textarea'); await wait(500); assert.equal(await broke(), '', 'also not after it')
        await focus('.box textarea'); await p.type('still here'); assert.equal(await text(), 'still here')
      } finally { refused = null }
    })
    // Without these there is no Undo and no question before deleting. So the window says that it broke, with a button that repairs it.
    await test(`broken: the small messages can’t be read at ${when}`, async () => {
      try { await early(/assets\/toasts-/, backup); assert.match(await broke(), /The window can’t be shown[\s\S]*Load the window again/) } finally { refused = null }
      await p.run(() => document.querySelector('.empty .b').click()); await until(p, `window.fromBackup && document.querySelector('.first-app') && !document.querySelector('[role=alert]')`, 'the window again')
      await p.run(() => window.fromBackup({ on: false, done: null })); await there('.nav.task'); await there('.box textarea'); await wait(500); assert.equal(await broke(), '')
    })
  }
  const photo = async (name) => { if (process.env.SHOTS) (await import('node:fs')).writeFileSync(`${process.env.SHOTS}/${name}.png`, await p.shot()) }
  // A part that couldn't be read is read again when you ask for it again, without loading the window again.
  // `keep`: the demo throws away what was saved at every start, and the real app doesn't.
  const lost = async (file, use, more = '') => {
    await open(); await until(p, 'localStorage.world', 'the list is kept'); await wait(500); try { refused = file; asked = 0; await p.open('?full&still&keep' + more, true); await there('.nav.task'); await till(() => asked > 0, 'refused'); await wait(2500); await use(() => { refused = null }) } finally { refused = null }
  }
  // Delete in the menu of a row, with the real mouse.
  const remove = async (row) => { const [x, y] = await p.run((row) => { const e = row.startsWith('[') ? document.querySelector(row) : [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(row)); e.scrollIntoView({ block: 'center' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] }, row); await mouse(x, y, 'right'); await there('[role=menu]'); await p.run(() => [...document.querySelectorAll('[role=menu] button, [role=menu] [role=menuitem]')].find((b) => /^(Stop and delete|Delete)/.test(b.innerText)).click()) }
  const keyList = async () => { await p.run(() => document.activeElement?.blur()); await p.key('/', { ctrl: true }) }
  await test('again: the list of shortcuts opens once its file can be read', () => lost(/assets\/shortcuts-/, async (free) => {
    await keyList(); await sees('The list of shortcuts didn’t open'); assert.ok(await has('Load the window again')); await wait(500); const n = asked; await wait(2500); assert.equal(asked, n, 'a file that stays away is not asked for without end')
    free(); await keyList(); await there('.shortcuts'); await p.key('Escape'); await not('.shortcuts'); await wait(5200); await keyList(); await there('.shortcuts')
  }))
  await test('again: “Open it again” opens a page once its file can be read', () => lost(/assets\/settings-/, async (free) => {
    const press = () => p.run(() => [...document.querySelectorAll('button')].find((b) => b.innerText.includes('Open it again')).click())
    await p.key(',', { ctrl: true }); await sees('This page broke'); const n = asked; await wait(1500); assert.equal(asked, n, 'it waits for you')
    free(); await press(); await there('.set-page')
  }))
  // As on Linux, where the page itself goes on refusing a file.
  await test('again: when a second try fails too, the button loads the window again', () => lost(/assets\/settings-/, async (free) => {
    const press = (t) => p.run((t) => [...document.querySelectorAll('button')].find((b) => b.innerText.includes(t)).click(), t)
    await p.key(',', { ctrl: true }); await sees('This page broke'); await press('Open it again'); await sees('Load the window again'); free(); await p.run(() => { window.old = true }); await press('Load the window again'); await until(p, '!window.old', 'the window again'); await there('.nav.task, .set-page')
  }))
  await test('again: without the small messages the window stays, says so, and deletes nothing', () => lost(/assets\/toasts-/, async (free) => {
    const line = `document.querySelector('.lost')?.innerText.includes('Messages can’t be shown')`, press = () => p.run(() => document.querySelector('.lost .b').click())
    await until(p, line, 'the line'); assert.ok(!(await has('The window can’t be shown')))
    // It covers nothing, also in Settings, in the changes and in a small window.
    const clear = async (at) => assert.deepEqual(await p.run(() => { const e = document.querySelector('.lost'), a = e.getBoundingClientRect(); return [a.bottom <= innerHeight && a.left >= 0 && a.right <= innerWidth ? '' : 'outside the window', ...[...document.querySelectorAll('button, input, textarea, h1, h2, .box, .wins, header.title')].filter((x) => { if (e.contains(x) || !x.checkVisibility()) return false; const b = x.getBoundingClientRect(), c = x.closest('.app > *')?.getBoundingClientRect() ?? b, end = Math.min(b.bottom, c.bottom); return b.width && end > b.top && !(a.right <= b.left || b.right <= a.left || a.bottom <= b.top || end <= a.top) }).map((x) => x.ariaLabel || x.innerText || x.className)].filter(Boolean) }), [], at)
    const still = () => until(p, `(() => { const e = document.querySelector('.lost'); return e && !e.getAnimations().length })()`, 'the line stands still')
    const both = async (at) => { await wait(400); await still(); await clear(at); await p.size(480, 560); await wait(500); await still(); await clear(at + ', small'); await photo('lost ' + at); await p.size(1440, 900); await wait(400) }
    await both('new'); await p.key(',', { ctrl: true }); await there('.set-find'); await both('settings'); await p.key('Escape'); await not('.set-find'); await task('Fix double charge'); await there('.review .sect'); await both('changes')
    await task('Upgrade to Vite 8'); await until(p, line, 'the line on another screen'); await focus('.box textarea'); await p.type('half a thought, not sent')
    await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) })
    // The second one has nothing that isn't merged, so it would only have Undo, and that can't be shown either.
    for (const t of ['Upgrade to Vite 8', 'Where do we']) { await p.run(() => document.activeElement?.blur()); await remove(t); await until(p, `document.activeElement?.closest('.lost')`, 'the line has the keys'); await wait(300); assert.deepEqual(await said('task.delete'), [], 'nothing is deleted') }
    assert.equal(await text(), 'half a thought, not sent')
    // At once, without waiting for the draft to be saved by itself.
    await focus('.box textarea'); await p.type('!'); free(); await p.run(() => { window.old = true }); await press(); await until(p, '!window.old', 'the window again'); await there('.nav.task'); await there('.box textarea')
    if (await text() !== 'half a thought, not sent!') await task('Upgrade to Vite 8'); assert.equal(await text(), 'half a thought, not sent!', 'what was typed is still there'); assert.ok(!(await p.run(() => !!document.querySelector('.lost')))); await not('.dialog.going')
  }))
  await test('again: Delete asks, also when the small messages couldn’t be read before', () => lost(/assets\/toasts-/, async (free) => {
    free(); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }); await remove('Upgrade to Vite 8'); await there('.dialog.going'); assert.deepEqual(await said('task.delete'), [], 'nothing is deleted yet')
    await p.key('Escape'); await not('.dialog.going')
  }))
  await test('again: when only the question can’t be shown, nothing is deleted and the messages stay', async () => {
    await open('?full&still'); try { refused = /assets\/deleting-/; asked = 0
      await remove('Upgrade to Vite 8'); await sees('Nothing is deleted, because the question before it can’t be shown'); assert.ok(asked > 0, 'it was refused'); assert.deepEqual(await said('task.delete'), []); assert.ok(!(await p.run(() => !!document.querySelector('.lost'))))
      // One that only has Undo goes, and shows it.
      await remove('Where do we'); await sees('is deleted'); assert.ok(await has('Undo')); assert.equal((await said('task.delete')).length, 1)
      refused = null; await remove('Upgrade to Vite 8'); await there('.dialog.going'); assert.deepEqual(await said('task.delete'), []); await p.key('Escape'); await not('.dialog.going')
    } finally { refused = null }
  })
  await test('again: an automation stays while its Undo can’t be shown', () => lost(/assets\/toasts-/, async (free) => {
    await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r); window.line = document.querySelector('.lost'); [...document.querySelectorAll('.side .nav')].find((b) => b.innerText.startsWith('Automations')).click() }); await there('[data-auto=au2]')
    await remove('[data-auto=au2]'); await until(p, `document.activeElement?.closest('.lost')`, 'the line has the keys'); await wait(300); assert.deepEqual(await said('auto.delete'), [], 'nothing is deleted'); await there('[data-auto=au2]')
    assert.ok(await p.run(() => window.line.isConnected), 'the line stays in its place on another screen')
    free(); await remove('[data-auto=au2]'); await not('[data-auto=au2]'); await sees('is deleted'); assert.ok(await has('Undo'))
  }, '&autos'))
  await test('again: a comment you are typing in the changes is still there after loading again', async () => {
    const box = '.review .comment textarea', words = () => p.run((s) => document.querySelector(s).value, box)
    await open('?full&still&keep', 'Fix double charge'); await there('.review .num'); await wait(300); await p.run(() => [...document.querySelectorAll('.review .num')].at(3).scrollIntoView({ block: 'center' })); await mouse(...await spot('.review .num', 3)); await there(box); await p.type('Why twice?')
    await p.run(() => { window.old = true; location.reload() }); await until(p, '!window.old', 'the window again'); await there('.nav.task'); if (!(await p.run(() => !!document.querySelector('.review')))) await task('Fix double charge'); await there(box); assert.equal(await words(), 'Why twice?')
    // Kept as always, and then only once.
    await focus(box); await p.key('Enter'); await not(box); assert.equal(await p.run(() => document.querySelectorAll('.review .comment').length), 1)
  })
  await test('again: a message brings its own part back', () => lost(/assets\/toasts-/, async (free) => {
    free(); await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Where do we')).scrollIntoView({ block: 'center' })); const i = await p.run(() => [...document.querySelectorAll('.nav.task')].findIndex((b) => b.title.startsWith('Where do we')))
    await mouse(...await spot('.nav.task', i), 'right'); await there('[role=menu]'); await p.run(() => [...document.querySelectorAll('[role=menu] button, [role=menu] [role=menuitem]')].find((b) => /^Delete/.test(b.innerText)).click()); await sees('is deleted'); assert.ok(await has('Undo'))
  }))
  await test('box: Ctrl Z still works after a look at another chat', async () => {
    await open('?full&still', 'Upgrade to Vite 8'); await focus('.box textarea'); await p.type('first words'); await wait(1300); await p.type(' and more'); await wait(100)
    await p.run(() => { const e = document.querySelector('.box textarea'); e.select() }); await p.type('gone'); assert.equal(await text(), 'gone'); await wait(100)
    await task('Where do we'); await task('Upgrade to Vite 8'); await focus('.box textarea'); assert.equal(await text(), 'gone')
    const z = () => ctrl('z', 'Z', {}); await z(); assert.equal(await text(), 'first words and more'); await z(); assert.equal(await text(), 'first words')
    await ctrl('y', 'Y'); assert.equal(await text(), 'first words and more')
    // What you type now is undone by the browser itself, and then it goes on with what was before.
    await p.type('!'); assert.equal(await text(), 'first words and more!'); await z(); assert.equal(await text(), 'first words and more')
    // Nothing comes back in another chat.
    await task('Where do we'); await focus('.box textarea'); await z(); assert.equal(await text(), '')
  })
  await test('box: one very long line becomes a file', async () => {
    await open('?full&still', 'Upgrade to Vite 8'); await focus('.box textarea')
    await p.run(() => { const d = new DataTransfer(); d.setData('text/plain', 'x'.repeat(3_000_000)); document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true })) })
    await there('.chips'); assert.equal(await text(), '')
  })
  await test('box: a draft is kept while you go on typing', async () => {
    await open('?full&still', 'Upgrade to Vite 8'); await focus('.box textarea')
    const t = Date.now(); while (Date.now() - t < 1500) { await p.type('a'); await wait(50) }
    // As after a crash: nothing says goodbye to the page.
    const kept = await p.run(() => Object.keys(localStorage).filter((k) => k.startsWith('draft:')).map((k) => localStorage.getItem(k)).find((x) => /^"a+"$/.test(x)))
    assert.ok(kept?.length > 5, `kept: ${kept}`)
  })
  const answered = async (text) => { await open('?full&still', 'Upgrade to Vite 8'); await p.run((t) => window.answered('Upgrade to Vite 8', t), text); await wait(400) }
  const right = async (s, i = -1) => { await p.run((s, i) => [...document.querySelectorAll(s)].at(i).scrollIntoView({ block: 'center' }), s, i); await wait(150); const [x, y] = await spot(s, i); await mouse(x, y, 'right'); await there('[role=menu]') }
  const pick = async (t) => { await p.run((t) => [...document.querySelectorAll('[role=menu] button, [role=menu] [role=menuitem]')].find((b) => b.innerText.startsWith(t)).click(), t); await wait(150) }
  await test('words: a table goes to Excel and to a chat app', async () => {
    await answered('Here:\n\n| Plan | Price |\n|:--|--:|\n| Small<br>team | $1,200 |\n| =1+1 | 007 |\n')
    await p.run(() => { window.clips = []; navigator.clipboard.write = async (all) => { for (const x of all) window.clips.push({ html: await (await x.getType('text/html')).text(), text: await (await x.getType('text/plain')).text() }) }; navigator.clipboard.writeText = async (t) => { window.clips.push(t) } })
    await there('.tablewrap td br'); await p.run(() => document.querySelector('.tablewrap').scrollIntoView({ block: 'center' })); await mouse(...await spot('.tablewrap td')); await there('.table-c'); await mouse(...await spot('.table-c')); await there('[role=menu]'); await photo('table-menu')
    await pick('Copy the table'); const [one] = await p.run(() => window.clips); assert.match(one.html, /<table><tr><th[^>]*>Plan/); assert.match(one.text, /Small team\t\$1,200/); await sees('Copied. Paste it in Excel')
    await right('.tablewrap td'); await pick('Copy as text'); assert.match((await p.run(() => window.clips))[1], /^```\nPlan +Price\n/)
  })
  await test('words: formulas are drawn, and money stays money', async () => {
    await answered('It costs $5 and $10. The root is $x = \\frac{-b \\pm \\sqrt{b^2-4ac}}{2a}$ and $\\vec{v}$.\n\n$$\\int_0^\\infty e^{-x^2}\\,dx = \\frac{\\sqrt{\\pi}}{2}$$\n\n\\[ A = \\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}, \\quad f(x) = \\begin{cases} 1 & x > 0 \\\\ 0 & \\text{otherwise} \\end{cases} \\]\n\nBroken: $\\frac{a$ and $\\nosuch{x}$.\n\nTakes 3~5 minutes, 7~9 at most.')
    await until(p, `document.querySelectorAll('[data-chat] math').length >= 4`, 'four formulas'); await sees('It costs $5 and $10'); assert.equal(await p.run(() => document.querySelectorAll('.md del').length), 0)
    const big = await p.run(() => { const f = document.querySelector('.math-b mfrac').getBoundingClientRect(); return [f.width, f.height] }); assert.ok(big[1] > 25, `a fraction is high: ${big}`)
    await p.run(() => document.querySelectorAll('.math-b')[1].scrollIntoView({ block: 'center' })); await wait(200); await photo('formulas')
    await p.run(() => { navigator.clipboard.writeText = (t) => { window.clip = t; return Promise.resolve() } }); await right('.math-b math', 0); await pick('Copy the formula'); assert.match(await p.run(() => window.clip), /^\\int_0/)
    await p.size(500, 800); await wait(300); assert.ok(await p.run(() => document.querySelector('.scroll').scrollWidth <= document.querySelector('.scroll').clientWidth + 1), 'nothing is too wide'); await photo('formulas-small')
  })
  await test('words: a path of Windows opens the file', async () => {
    await answered('See `src\\cart.js`, `cart.js(12,5)` and `node src/cart.js`.');
    // Older replies already contain two links. Wait for this answer, then check the paths.
    await until(p, () => [...document.querySelectorAll('[data-chat] .md')].some(e => e.textContent.includes('node src/cart.js') && e.querySelectorAll('.path').length >= 2), 'two links in the new answer')
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.path')].slice(-2).map((e) => e.dataset.file)), ['src/cart.js', 'cart.js:12'])
  })
  await test('menu: spelling comes first, and replaces the word', async () => {
    await open('?full&still', 'Upgrade to Vite 8'); await focus('.box textarea'); await p.type('This is teh word'); await p.run(() => { const e = document.querySelector('.box textarea'); e.setSelectionRange(9, 9) })
    const [x, y] = await spot('.box textarea'); await p.run((x, y) => { document.querySelector('.box textarea').dispatchEvent(new MouseEvent('contextmenu', { clientX: x, clientY: y, bubbles: true, cancelable: true })); setTimeout(() => window.spelled?.(['the', 'tea']), 20) }, x, y)
    await there('[role=menu]'); await photo('spelling'); await pick('the'); assert.equal(await text(), 'This is the word')
    // Without an answer the menu still comes.
    await p.run((x, y) => { document.querySelector('.box textarea').dispatchEvent(new MouseEvent('contextmenu', { clientX: x, clientY: y, bubbles: true, cancelable: true })) }, x, y); await there('[role=menu]'); assert.ok(await has('Paste'))
  })
  await test('broken: one quiet line after the page came back', async () => { await open('?full&still&cameback'); await sees('The window had stopped. It’s back'); await photo('came-back') })
  await test('sign in: one button, and your message stays', async () => {
    const press = async (t) => { await until(p, `[...document.querySelectorAll('button')].some((b) => b.innerText.trim() === ${str(t)})`, t); await p.run((t) => [...document.querySelectorAll('button')].find((b) => b.innerText.trim() === t).click(), t) }, none = (t) => until(p, `!document.body.innerText.includes(${str(t)})`, 'no ' + t)
    await open('?empty&signcode'); await sees('Your browser opens, and you sign in with your Claude account. The free plan doesn’t include Claude Code.'); await photo('sign-in'); assert.ok(!(await has('terminal')))
    // Sending doesn't throw your words away.
    await focus('.box textarea'); await p.type('make me a page'); await p.key('Enter'); await sees('Your message goes once you’re signed in'); assert.equal(await p.run(() => document.querySelector('.chat .r-me .bubble').innerText), 'make me a page'); assert.ok(await p.run(() => localStorage.early.includes('make me a page')), 'kept on this computer'); assert.deepEqual(await said('task.start'), [])
    await press('Sign in to Claude'); await sees('Finish it in your browser'); await there('.sign-m input'); await photo('sign-in-wait'); assert.deepEqual(await said('agent.signin'), [{ agent: 'claude', account: '' }])
    await press('Open it'); assert.match(await p.run(() => window.opened.at(-1)), /^https:\/\/claude\.ai\//)
    await focus('.sign-m input'); await p.type('half'); await press('Continue'); await sees('That code isn’t right'); await photo('sign-in-wrong')
    await focus('.sign-m input'); await p.type(' good '); await p.key('Enter'); await none('isn’t signed in'); await until(p, () => window.said.some((r) => r.cmd === 'task.start' && r.args.text === 'make me a page'), 'it goes by itself once signed in')
    assert.ok(!(await p.run(() => JSON.stringify({ ...localStorage }).includes('half'))), 'a code is kept nowhere')
    await open('?empty&signedout&still'); await press('Sign in to Claude'); await sees('Finish it in your browser'); await press('Cancel'); await sees('Your browser opens'); assert.equal((await said('agent.signin.stop')).length, 1)
    await open('?empty&signedno'); await press('Sign in to Claude'); await sees('The sign-in didn’t finish'); await there('.fr-a .b')
  })
  await test('sign in: from a chat that failed, and it goes on by itself', async () => {
    await open('?full', 'Upgrade to Vite 8'); await p.run(() => window.failed('Upgrade to Vite 8', { kind: 'signed_out', text: 'You are signed out of Claude Code. Sign in again to go on.', detail: null })); await sees('Sign in to Claude'); await photo('sign-in-chat'); await wait(900); await said('')
    await p.run(() => [...document.querySelectorAll('.card .b')].find((b) => b.innerText.trim() === 'Sign in to Claude').click()); await until(p, `window.said.some((r) => r.cmd === 'task.continue')`, 'it goes on')
  })
  await test('settings: which editor opens files', async () => {
    await open('?full&still'); await p.key(',', { ctrl: true }); await there('.set-find'); await p.run(() => [...document.querySelectorAll('.side-l .nav')].find((b) => b.innerText.trim() === 'General').click()); await sees('Open files in'); await photo('editor')
    await p.run(() => document.querySelector('[aria-label^="Open files in"]').click()); await there('[role=menu], [role=listbox]'); await pick('WebStorm'); assert.equal(await p.run(() => JSON.parse(localStorage.getItem('editor'))), 'webstorm')
  })
}, { more })
if (failed.length) { console.log(`\n${failed.length} failed`); process.exit(1) }
