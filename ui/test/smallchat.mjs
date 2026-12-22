// The small everyday things of a chat, with the real mouse and keys of Edge on the recording: saving and copying a whole chat,
// editing an earlier message, opening a closed chat again, Ctrl 1 to 9, favourite models and what Enter does while an agent works.
// One part: node test/smallchat.mjs save      Pictures too: SHOTS=<folder> node test/smallchat.mjs
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify, shots = process.env.SHOTS
await withEdge(async (p) => {
  const there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms), sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t), gone = (s) => until(p, `!document.querySelector(${str(s)})`, 'gone: ' + s)
  const click = async (s, i = 0, button = 'left') => {
    // Only once it stands still and nothing lies over it: the list and the notices may still move for a moment.
    const at = () => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].at(${i}); if (!e) throw new Error('Not there: ' + ${str(s)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2, on = document.elementFromPoint(x, y); return [x, y, !!on && (e.contains(on) || on.contains(e))] })()`)
    let was = await at(), x, y
    for (let n = 0; ; n++) { await wait(60); const now = await at(); if (now[2] && now[0] === was[0] && now[1] === was[1]) { [x, y] = now; break } assert.ok(n < 100, 'It never stands still or something covers it: ' + s); was = now }
    const send = (type, more) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button, clickCount: 1, ...more })
    await send('mouseMoved', { button: 'none' }); await send('mousePressed'); await send('mouseReleased'); await wait(80)
  }
  const press = async (t, s) => { const q = `[...document.querySelectorAll(${str(s + ' button')})].find((b) => b.offsetParent && (b.innerText.trim() || b.getAttribute('aria-label') || '').startsWith(${str(t)}))`; await until(p, q, `the button ${t}`); await p.run(`${q}.setAttribute('data-press', '')`); await click('[data-press]'); await p.run(`document.querySelector('[data-press]')?.removeAttribute('data-press')`) }
  const open = async (q = '', [w, h] = [1440, 900], scheme = 'dark', keep = false) => {
    await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await p.size(w, h); await p.open('?full&still' + q, keep); await there('.nav.task'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'the screens')
    await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r); window.clips = []; navigator.clipboard.writeText = async (t) => { window.clips.push(t) } })
  }
  const asked = (cmd) => p.run(`window.said.filter((r) => r.cmd === ${str(cmd)}).map((r) => r.args)`), title = () => p.run(`document.querySelector('.title h1')?.innerText ?? ''`)
  const tasks = () => p.run(`[...document.querySelectorAll('.side-l .nav.task')].map((b) => b.title)`)
  const toTask = async (t) => { await p.run(`[...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(${str(t)})).click()`); await until(p, `document.querySelector('.title h1')?.innerText.startsWith(${str(t)})`, t); if (!(await p.run(`!!document.querySelector('.chat .box')`))) await p.run(`[...document.querySelectorAll('.review .bar .b')].find((b) => /^Chat/.test(b.innerText.trim() || b.getAttribute('aria-label'))).click()`); await there('.chat .box'); await wait(250) }
  const menuOf = async (t) => { await p.run(`[...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(${str(t)})).setAttribute('data-menu', '')`); await click('[data-menu]', 0, 'right'); await there('.menu .mi'); await p.run(`document.querySelector('[data-menu]').removeAttribute('data-menu')`) }
  const shot = async (name) => { if (shots) { await wait(450); writeFileSync(join(shots, name + '.png'), await p.shot()) } }
  const part = async (name, f) => { if (only && only !== name) return; const t = Date.now(); try { await f() } catch (e) { console.log(name, p.errors); throw e } assert.deepEqual(p.errors, [], name); console.log(`${name}: good, ${Math.round((Date.now() - t) / 100) / 10} s`) }
  const T = 'Fix double'

  await part('save', async () => {
    // From the sidebar, also when the chat was never opened.
    await open(); await menuOf(T); await shot('save-menu-dark'); await press('Copy or save', '.menu'); await press('Save the chat as a file', '.menu'); await sees('Saved as Fix double')
    const [f] = await p.run(`window.savedTexts`); assert.match(f.name, /^Fix double.*\.md$/); assert.match(f.text, /^# Fix double/); assert.match(f.text, /\n## You, \d+ \w+ \d{4} at \d\d:\d\d\n/); assert.match(f.text, /\n## Claude\n/); assert.doesNotMatch(f.text, /Users[\\/]|undefined|\[object/)
    await menuOf(T); await press('Copy or save', '.menu'); await press('Copy the whole chat', '.menu'); await sees('The whole chat is copied'); assert.equal(await p.run(`window.clips.at(-1)`), f.text)
    // The same behind / in the chat.
    await toTask(T); await click('.box textarea'); await p.type('/export'); await sees('To read or share it anywhere'); await wait(150); await p.key('Enter'); await until(p, `window.savedTexts.length === 2`, 'saved with /export')
    // Changed your mind in the window to save: nothing is said.
    await open('&nosave'); await menuOf(T); await press('Copy or save', '.menu'); await press('Save the chat as a file', '.menu'); await wait(500); assert.equal(await p.run(`document.body.innerText.includes('Saved as') || document.body.innerText.includes('Couldn’t')`), false)
  })
  await part('edit', async () => {
    const field = () => p.run(`document.querySelector('.me-ed textarea')?.value`), edit = async () => { await p.run(`document.querySelector('.r-me .bubble').scrollIntoView({ block: 'center' })`); await wait(150); await click('.me [aria-label^="Edit and send again"]'); await there('.me-ed .pri:not([aria-disabled=true]):not([disabled])') }
    await open(); await toTask(T); const was = await p.run(`document.querySelector('.r-me .bubble').innerText.trim()`); await click('.box textarea'); await p.type('A draft of my own')
    await edit(); assert.equal((await field()).replace(/\s+/g, ' '), was.replace(/\s+/g, ' ')); assert.equal(await p.run(`document.activeElement.closest('.me-ed') !== null`), true, 'you can type at once'); await sees('You can bring that back with one click'); await sees('back to how'); await wait(300); assert.ok(await p.run(`document.querySelector('.me-ed').getBoundingClientRect().top >= document.querySelector('.chat [data-chat]').getBoundingClientRect().top`), 'all of the field is in view'); await shot('edit-dark')
    // Esc leaves everything as it was, also while the agent works, and what you typed can come back.
    await p.key('End', { ctrl: true }); await p.type(' And add a test.'); await p.key('Escape'); await gone('.me-ed'); assert.deepEqual([await asked('task.back'), await asked('task.stop'), await asked('task.send')], [[], [], []])
    await sees('Your message stays as it was'); await press('Undo', '.toast-a'); await there('.me-ed'); assert.match(await field(), / And add a test\.$/)
    // Shift Enter is a new line, Enter sends. One command goes back, one sends, and the draft in the box isn't touched.
    await until(p, `document.querySelector('.me-ed .pri:not([aria-disabled=true]):not([disabled])')`, 'ready'); await click('.me-ed textarea'); await p.key('End', { ctrl: true }); await p.key('Enter', { shift: true }); await p.type('Thanks'); assert.match(await field(), /test\.\nThanks$/); await p.key('Enter'); await gone('.me-ed'); await sees('You went back')
    await until(p, `window.said.some((r) => r.cmd === 'task.send')`, 'sent'); const [b] = await asked('task.back'), [s] = await asked('task.send'); assert.ok(b.files && b.seen.length); assert.match(s.text, /And add a test\.\nThanks$/); assert.equal(s.when, 'now'); assert.equal(await p.run(`document.querySelector('.box textarea').value`), 'A draft of my own')
    await sees('Bring the newer part back')
    // Without the files, and the window with every file keeps the new words.
    await open(); await toTask(T); await edit(); await there('.me-ed input'); await click('.me-ed input'); await p.run(`document.querySelector('.me-ed .pri').click()`); await until(p, `window.said.some((r) => r.cmd === 'task.send')`, 'sent'); assert.equal((await asked('task.back'))[0].files, false)
    await open(); await toTask(T); await edit(); await click('.me-ed textarea'); await p.key('End', { ctrl: true }); await p.type(' XY'); assert.match(await field(), / XY$/, 'typed in the field'); await press('Which files', '.me-ed'); await there('.goback .go-c'); assert.match(await p.run(`document.querySelector('.goback .go-q').innerText`), / XY$/)
    // Refused after going back: the words are in the box.
    // The other button sends the same words at the end: nothing goes back, and nothing leaves the chat.
    await open(); await toTask(T); await edit(); await click('.me-ed textarea'); await p.key('End', { ctrl: true }); await p.type(' Once more.'); await shot('edit-anew'); await press('Send as a new message', '.me-ed'); await gone('.me-ed'); await until(p, `window.said.some((r) => r.cmd === 'task.send')`, 'sent as a new message'); { const [m] = await asked('task.send'); assert.match(m.text, / Once more\.$/); assert.equal(m.when, 'after_step'); assert.deepEqual(await asked('task.back'), []) } await until(p, `[...document.querySelectorAll('.r-me .bubble')].at(-1)?.innerText.endsWith('Once more.')`, 'it stands at the end')
    await open('&refuseonce'); await toTask(T); await edit(); await p.run(`document.querySelector('.me-ed .pri').click()`); await until(p, `document.querySelector('.box textarea').value.length > 5`, 'the words in the box')
    if (shots) for (const [n, size, scheme] of [['light', [1440, 900], 'light'], ['narrow', [560, 800], 'dark']]) { await open('', [1440, 900], scheme); await toTask(T); await p.size(...size); await wait(300); await edit(); await shot('edit-' + n) }
  })
  await part('reopen', async () => {
    const again = () => p.key('t', { ctrl: true, shift: true }), at = (t) => until(p, `document.querySelector('.title h1')?.innerText.startsWith(${str(t)})`, t)
    await open(); const [a, b, c] = (await tasks()).filter((t) => t.length > 8)
    await again(); await sees('No closed chat to open again')
    // Archived and then another one: the last one comes first, and each comes back out of the archive.
    for (const t of [a, b]) { await toTask(t); await p.key('a', { ctrl: true, shift: true }); await until(p, `![...document.querySelectorAll('.side-l .nav.task')].some((x) => x.title === ${str(t)})`, 'put away: ' + t) }
    await toTask(c); await again(); await at(b); await again(); await at(a); await until(p, `[${str(a)}, ${str(b)}].every((t) => [...document.querySelectorAll('.side-l .nav.task')].some((x) => x.title === t))`, 'both are back'); assert.deepEqual((await asked('task.archive')).map((x) => x.archived), [true, true, false, false])
    // One that is back by Undo already isn't opened again.
    await toTask(c); await p.key('a', { ctrl: true, shift: true }); await sees(`${c.slice(0, 20)}`); await sees('in the archive'); await wait(300); await p.key('z', { ctrl: true }); await until(p, `window.said.filter((r) => r.cmd === 'task.archive').length === 6`, 'undone'); await toTask(a); await again(); await sees('No closed chat to open again'); await at(a)
    // Beside another chat, closed with Ctrl W: it comes back at its own side.
    await open('', [1700, 900]); await toTask(a); await menuOf(b); await press('Open beside', '.menu'); await until(p, `document.querySelectorAll('.col').length === 2`, 'two chats'); await wait(300)
    for (let i = 0; i < 3 && await p.run(`document.querySelectorAll('.col').length`) === 2; i++) { await p.key('w', { ctrl: true }); await wait(300) }
    assert.equal(await p.run(`document.querySelectorAll('.col').length`) < 2, true, 'closed'); await again(); await until(p, `document.querySelectorAll('.col').length === 2`, 'two chats again')
  })

  await part('numbers', async () => {
    // With the place of the key, as a real keyboard gives it: Shift makes another sign of a number.
    const digit = async (n) => { for (const type of ['keyDown', 'keyUp']) await p.cdp('Input.dispatchKeyEvent', { type, key: '!@#$%^&*('[n - 1], code: 'Digit' + n, modifiers: 9, windowsVirtualKeyCode: 48 + n }) }
    await open(); const all = await tasks(), here = () => p.run(`document.querySelector('.side-l .nav.task.on')?.title ?? ''`)
    for (const n of [1, 3, 2]) { await p.key(String(n), { ctrl: true }); await until(p, `document.querySelector('.side-l .nav.task.on')?.title === ${str(all[n - 1])}`, `chat ${n}`) }
    // From the message box, with its words left alone, and with the sidebar hidden.
    if (await p.run(`!!document.querySelector('.box textarea')`)) { await click('.box textarea'); await p.type('Half a sentence') }
    await p.key('b', { ctrl: true }); await gone('.side'); await p.key('1', { ctrl: true }); await until(p, `document.querySelector('.title h1')?.innerText.trim() === ${str(all[0])}.trim()`, 'the first chat'); await p.key('b', { ctrl: true }); await there('.side'); assert.equal(await here(), all[0])
    // In the list of shortcuts, and changed there for all nine at once.
    await p.key('/', { ctrl: true }); await there('.shortcuts'); await sees('Chat in the sidebar'); await sees('Open a closed chat again'); await shot('keys-dark'); await press('Change shortcuts', '.shortcuts')
    await until(p, `[...document.querySelectorAll('.sc')].some((x) => x.innerText.includes('Chat in the sidebar'))`, 'the page'); await p.run(`[...document.querySelectorAll('button.sc')].find((x) => x.innerText.includes('Chat in the sidebar')).setAttribute('data-nine', '')`); await click('[data-nine]'); await there('.ask-k')
    await p.key('q', { ctrl: true }); await sees('Press them with a number'); await digit(7); await gone('.ask-k'); assert.deepEqual(await p.run(`JSON.parse(localStorage.settings).keys`), { chats: 'Alt Shift 1 to Alt Shift 9' })
    await p.key('Escape'); await there('.nav.task'); await digit(2); await until(p, `document.querySelector('.side-l .nav.task.on')?.title === ${str(all[1])}`, 'your own keys')
  })
  await part('layouts', async () => {
    // The place of the key counts, also where its sign means larger or smaller: 1 on a Czech keyboard is +, and 6 on a French one is -.
    await open(); const all = await tasks()
    for (const [n, key] of [[2, 'ě'], [1, '+'], [6, '-'], [1, '&']]) { for (const type of ['keyDown', 'keyUp']) await p.cdp('Input.dispatchKeyEvent', { type, key, code: 'Digit' + n, modifiers: 2, windowsVirtualKeyCode: 48 + n }); await until(p, `document.querySelector('.side-l .nav.task.on')?.title === ${str(all[n - 1])}`, `chat ${n} with ${key}`); assert.equal(await p.run(`localStorage.getItem('zoom')`), null) }
    for (const type of ['keyDown', 'keyUp']) await p.cdp('Input.dispatchKeyEvent', { type, key: '+', code: 'BracketRight', modifiers: 2, windowsVirtualKeyCode: 187 }); await until(p, `localStorage.getItem('zoom') !== null`, 'larger')
  })
  await part('older', async () => {
    // With Older open every chat stays in its own place, also the one that is open, and the numbers count the same way.
    await open('&tasks'); await p.run(`document.querySelector('.nav.older[aria-expanded=false]').scrollIntoView({ block: 'center' })`); await click('.nav.older[aria-expanded=false]'); await wait(300); await p.run(`document.querySelector('.side-l').scrollTop = 0`); await wait(200)
    const drawn = () => p.run(`[...document.querySelectorAll('.side-l .nav.task')].slice(0, 9).map((b) => b.dataset.key)`), on = () => p.run(`document.querySelector('.side-l .nav.task.on')?.dataset.key ?? ''`)
    for (const n of [9, 7, 8, 9]) { const all = await drawn(); assert.equal(all.length, 9); await p.key(String(n), { ctrl: true }); await until(p, `document.querySelector('.side-l .nav.task.on')`, 'open'); await wait(200); assert.equal(await on(), all[n - 1], `chat ${n}`); await p.run(`document.querySelector('.side-l').scrollTop = 0`); await wait(150); assert.deepEqual(await drawn(), all) }
  })

  await part('favourites', async () => {
    const menu = async () => { await click('[data-shot=pick]'); await there('.menu.pk .pk-o') }, favs = () => p.run(`[...document.querySelectorAll('.pk-fav .pk-o b')].map((x) => x.innerText)`)
    await open(); await p.key('n', { ctrl: true }); await there('[data-shot=pick]'); await menu(); assert.deepEqual(await favs(), [])
    const names = await p.run(`[...document.querySelectorAll('.pk-g .pk-o b')].map((x) => x.innerText)`)
    await click('.pk-g .pk-star', 1); assert.deepEqual(await favs(), [names[1]]); await click('.pk-g .pk-star', -1); assert.deepEqual(await favs(), [names[1], names.at(-1)])
    // With the keyboard: * on a model. It stays where it is in its own list.
    await p.run(`document.querySelectorAll('.pk-g .pk-o')[0].focus()`); await p.key('*'); assert.deepEqual(await favs(), [names[1], names.at(-1), names[0]]); await p.key('*'); assert.equal((await favs()).length, 2)
    await p.run(`document.querySelector('.pk-list').scrollTop = 0`); await shot('favourites-dark')
    await click('.pk-fav .pk-o', 1); await until(p, `document.querySelector('[data-shot=pick]').innerText.includes(${str(names.at(-1))})`, 'chosen')
    // They are still there after a restart. A search looks in all models once, so without the favourites above it.
    await open('&ownagent&knownagent&keep', [1440, 900], 'dark', true); await p.key('n', { ctrl: true }); await there('[data-shot=pick]'); await menu(); assert.deepEqual(await favs(), [names[1], names.at(-1)]); await there('.pk-s input'); await until(p, `document.activeElement === document.querySelector('.pk-s input')`, 'the focus in the search'); await p.type(names[1].slice(0, 4)); await until(p, `document.querySelector('.menu.pk .pk-g .pk-m') && !document.querySelector('.pk-fav')`, 'no favourites in a search')
    await open('&keep', [1440, 900], 'light', true); await p.key('n', { ctrl: true }); await there('[data-shot=pick]'); await menu(); assert.deepEqual(await favs(), [names[1], names.at(-1)]); await shot('favourites-light')
    await click('.pk-fav .pk-star', 0); assert.deepEqual(await favs(), [names.at(-1)])
  })

  await part('enter', async () => {
    const works = async () => { for (const t of await tasks()) { await p.run(`[...document.querySelectorAll('.nav.task')].find((b) => b.title === ${str(t)}).click()`); await wait(250); if (await p.run(`!!document.querySelector('.chat .send.run:not(.quiet)')`) && !(await p.run(`!!document.querySelector('.chat .ask, .chat .card.q')`))) return } throw new Error('No chat works') }
    const say = async (t, mod) => { const n = (await asked('task.send')).length; await click('.box textarea'); await p.type(t); await p.key('Enter', mod); await until(p, `window.said.filter((r) => r.cmd === 'task.send').length === ${n + 1}`, 'sent'); return (await asked('task.send')).at(-1).when }
    await open(); await works(); assert.equal(await say('One'), 'after_step'); assert.equal(await say('Two', { alt: true }), 'when_done'); assert.equal(await say('Three', { ctrl: true }), 'now')
    await open(); await p.key(',', { ctrl: true }); await there('.set-in'); await p.run(`[...document.querySelectorAll('nav button, .side button')].find((b) => b.innerText.trim() === 'General').click()`); await there('.set-general'); await shot('enter-dark')
    await press('When it’s done', '.set-general'); await sees('It waits until the agent is done. Alt Enter sends it after this step'); await p.key('Escape'); await there('.nav.task')
    await works(); assert.equal(await say('One'), 'when_done'); assert.equal(await say('Two', { alt: true }), 'after_step'); assert.equal(await say('Three', { ctrl: true }), 'now')
    await click('.box textarea'); await p.type('Four'); const n = (await asked('task.send')).length; await click('.box .send'); await until(p, `window.said.filter((r) => r.cmd === 'task.send').length === ${n + 1}`, 'sent'); assert.equal((await asked('task.send')).at(-1).when, 'when_done')
    // A question came while you typed: your words aren't the answer, so they wait as you chose. An answer still goes at once.
    const q = await p.run(`(async () => { for (const b of document.querySelectorAll('.side-l .nav.task')) { b.click(); await new Promise((r) => setTimeout(r, 300)); if (document.querySelector('.chat .box textarea') && document.querySelector('.chat .send.quiet')) return [b.dataset.key, b.title] } })()`); assert.ok(q, 'a chat with a question')
    await p.run(`[...document.querySelectorAll('.nav.task')].find((b) => b.title !== ${str(q[1])}).click()`); await wait(300); await p.run(`localStorage.setItem('draft:' + ${str(q[0])}, JSON.stringify('Also do this later'))`); await p.run(`window.said = []`)
    await toTask(q[1]); await sees('You began this before the question'); await click('.box textarea'); await p.key('Enter'); await until(p, `window.said.some((r) => r.cmd === 'task.send')`, 'sent'); assert.equal((await asked('task.send'))[0].when, 'when_done')
    await click('.box textarea'); await p.type('My answer'); await p.key('Enter'); await wait(500); assert.equal((await asked('task.send')).length, 1)
  })
})
