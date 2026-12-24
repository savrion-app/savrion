// Working with files: text in all files, changing one and saving it, and making, renaming, moving and deleting. One part:
// node test/work.mjs clash. With SHOTS=<folder>: pictures, dark and light.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify, shots = process.env.SHOTS
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const send = (type, x, y, o) => p.cdp('Input.dispatchMouseEvent', { type, x, y, ...o })
  const find = (s, t = '') => `[...document.querySelectorAll(${str(s)})].find((e) => e.checkVisibility() && (e.ariaLabel || e.innerText || e.title || '').trim().startsWith(${str(t)}))`
  const at = async (s, t) => { await until(p, find(s, t), `${s} ${t ?? ''}`); return p.run(`(() => { const e = ${find(s, t)}; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + Math.min(r.width / 2, 60), r.y + r.height / 2] })()`) }
  const click = async (s, t, { right, mod = 0 } = {}) => { const [x, y] = await at(s, t), button = right ? 'right' : 'left'; await send('mouseMoved', x, y, { button: 'none' }); await send('mousePressed', x, y, { button, clickCount: 1, modifiers: mod }); await send('mouseReleased', x, y, { button, clickCount: 1, modifiers: mod }); await wait(60) }
  const drag = async (a, b) => { const [x, y] = a, [x2, y2] = b; await send('mouseMoved', x, y, { button: 'none' }); await send('mousePressed', x, y, { button: 'left', clickCount: 1 }); for (let i = 1; i <= 5; i++) await send('mouseMoved', x + (x2 - x) * i / 5, y + (y2 - y) * i / 5, { button: 'left', buttons: 1 }); await wait(60); const into = await p.run(`document.querySelector('.into')?.innerText.trim()`); await send('mouseReleased', x2, y2, { button: 'left', clickCount: 1 }); await wait(80); return into }
  const n = (s) => p.run(`document.querySelectorAll(${str(s)}).length`), text = (s) => p.run(`(document.querySelector(${str(s)})?.innerText ?? '').replace(/\\s+/g, ' ')`)
  const sees = (t, s = 'body') => until(p, `(document.querySelector(${str(s)})?.innerText ?? '').replace(/\\s+/g, ' ').includes(${str(t)})`, `${t} in ${s}`), not = (s) => until(p, `!document.querySelector(${str(s)})`, `no ${s}`)
  const asked = (cmd) => p.run((c) => window.asked.filter((r) => r.cmd === c).map((r) => r.args), cmd)
  const shot = async (name) => { if (shots) writeFileSync(join(shots, name + '.png'), await p.shot()) }
  const open = async (q = '', w = 1440, h = 900, keep = false) => {
    await p.size(w, h); await p.open(`?full&still${q}`, keep); await p.run(() => { window.asked = []; window.heard = (r) => window.asked.push(r) })
    if (!keep) await click('.nav.task', 'Fix double'); else await until(p, `document.querySelector('.nav.task')`, 'the tasks')
    if (keep && !(await n('[data-tab=files]'))) await click('.nav.task', 'Fix double')
    await until(p, `document.querySelector('.review:not(.leaving)') || document.querySelector('.chat .box textarea')`, 'the task')
    if (await n('.review:not(.leaving)')) await click('.review .bar .b', 'Chat')
    await until(p, `document.querySelector('.chat .box textarea')`, 'the chat')
  }
  const files = async () => { await click('[data-tab=files]'); await until(p, `document.querySelector('.tr')`, 'the folders') }
  const rowOf = (path) => `.tr[data-path=${str(path)}]`
  /// By its whole path. Only the rows in view are there, so it's looked for.
  const row = async (path, o) => { const s = rowOf(path); for (let i = 0; i < 40 && !(await n(s)); i++) { await p.run((y) => { document.querySelector('.ft-r').scrollTop = y }, i * 200); await wait(50) } await click(s, '', o) }
  /// The Undo of this message: older ones can still be there.
  const undo = async (t) => { await sees(t); await p.run((t) => [...document.querySelectorAll('.toast')].filter((e) => e.innerText.includes(t)).at(-1).querySelector('.b').click(), t) }
  const inAll = async () => { await p.key('f', { ctrl: true, shift: true }); await until(p, `document.activeElement?.placeholder === 'Find text in all files'`, 'the box for text') }
  const choose = (t) => click('.menu .mi', t)
  const ctrl = { ctrl: true }, DOC = `[...document.querySelectorAll('.ed .cm-line')].map((e) => e.innerText.replace(/\\n$/, '')).join('\\n')`, doc = () => p.run(DOC)
  const outside = (path, s) => p.run((path, s) => window.savrionDemo.write('Fix double', path, s), path, s)
  /// Only the lines around the view are drawn, and a moment later.
  const holds = (t) => until(p, `${DOC}.includes(${str(t)})`, `${t} in the editor`)
  const inFile = (path) => p.run((path) => window.asked.filter((r) => r.cmd === 'task.write' && r.args.path === path).at(-1)?.args.text, path)
  const toEnd = async () => { await click('.ed .cm-line'); await p.key('End', ctrl) }
  const edit = async (path) => { await row(path); await click('.fp .b', 'Change this file'); await until(p, `document.querySelector('.ed .cm-content')`, 'the editor'); await wait(80) }
  const part = async (name, f) => { if (only && only !== name) return; try { await f() } catch (e) { if (process.env.SHOT) writeFileSync(process.env.SHOT, await p.shot()); throw e } assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }

  await part('search', async () => {
    await open(); await inAll()
    await p.type('lesson'); await until(p, `document.querySelectorAll('.sx-l').length > 5`, 'lines'); await sees('lines in', '.sx-s')
    assert.ok(await n('.sx-l mark') > 5); // The word is in view, also in a narrow list and far in a line.
    const seen = () => p.run(`[...document.querySelectorAll('.sx-l')].every((e) => { const m = e.querySelector('mark').getBoundingClientRect(), s = e.querySelector('span').getBoundingClientRect(); return m.right <= s.right + 1 })`); assert.ok(await seen())
    assert.ok(await n('.sx-f') > 1)
    assert.ok(!(await text('.sx')).includes('node_modules'))
    // The arrows go over the lines, and Enter opens the file there.
    await p.key('ArrowDown'); await p.key('ArrowDown'); const line = await p.run(`+document.querySelector('.sx-l.on i').innerText`); await p.key('Enter')
    await until(p, `document.querySelector('.fp .dl.cur')`, 'the line'); assert.equal(await p.run(`+document.querySelector('.fp .dl.cur .num').innerText`), line)
    await wait(100); assert.ok(await seen(), 'next to an open file'); await shot('search')
    const many = await n('.sx-l'); await click('.sx-o button', 'Match capitals'); await p.run(() => document.querySelector('.ft-f input').select()); await p.type('LESSON'); await sees('No file has “LESSON” in it', '.sx')
    await click('.sx-o button', 'Match capitals'); await until(p, `document.querySelectorAll('.sx-l').length === ${many}`, 'all again')
    await click('.sx-o button', 'Whole words'); await p.run(() => document.querySelector('.ft-f input').select()); await p.type('lesso'); await sees('No file has “lesso” in it', '.sx')
    // Esc empties the box, and once more goes back to the names.
    await p.run(() => document.querySelector('.ft-f input').focus()); await p.key('Escape'); await sees('Type a word', '.sx'); await p.key('Escape'); await until(p, `document.querySelector('.tr')`, 'the folders')
  })

  await part('stop', async () => {
    await open('&slowsearch&largefile'); await inAll(); await p.type('const'); await until(p, `document.querySelectorAll('.sx-l').length > 0`, 'the first ones come early')
    await click('.sx-s .b', 'Stop'); await sees('Stopped.', '.sx-s'); const was = await n('.sx-l'); await wait(500); assert.equal(await n('.sx-l'), was); assert.equal((await asked('task.search.stop')).length, 1)
    // Something else in the box ends the last one by itself.
    await p.type(' '); await until(p, `window.asked.filter((r) => r.cmd === 'task.search').length === 2`, 'a new search')
  })

  await part('edit', async () => {
    await open(); await files(); await row('src'); await edit('README.md')
    const was = await p.run(() => window.savrionDemo.read('Fix double', 'README.md')); assert.ok(was.length > 500); await toEnd(); await p.type('One more line'); await sees('Not saved', '.fp header'); await sees('not saved', '.ft-r')
    // Closed, another task, the app closed: the text is still there.
    await click('.fp .b', 'Close the file'); await not('.fp'); await click('.ft-u', 'README.md isn’t saved yet'); await until(p, `document.querySelector('.ed .cm-content')`, 'the editor by itself'); await toEnd(); await holds('One more line'); await sees('Not saved', '.fp header')
    await wait(400); await open('&keep', 1440, 900, true); await files(); await sees('not saved', '.ft-r'); await row('README.md'); await until(p, `document.querySelector('.ed .cm-content')`, 'after a new start'); await toEnd(); await holds('One more line')
    // Quit asks every window whether all is saved. The last words are in the database before it answers, not a moment later.
    await until(p, () => { if (typeof window.askTyped !== 'function') return false; window.askTyped(900); return window.updatesAsked.some((w) => w.probe === 900) }, 'the question of Quit')
    // Opening the file started that timer too. It has to be over, or it would write what is typed below.
    await wait(600)
    const quit = (words, probe) => p.run((words, probe) => new Promise((yes) => {
      // Its own timer of 0.3 s doesn't come, so only the question can make it write.
      const l = window.updatesAsked, push = l.push, timer = window.setTimeout; let began = 0; window.setTimeout = (f, ms, ...a) => timer(f, ms === 300 ? 60_000 : ms, ...a)
      l.push = function (w) {
        if (w.probe === probe) {
          window.setTimeout = timer; l.push = push; const took = performance.now() - began, r = indexedDB.open('unsaved', 1)
          r.onsuccess = () => { const all = window.reading(r.result).objectStore('drafts').getAll(); all.onsuccess = () => { r.result.close(); yes({ took, saving: !!w.saving, text: all.result.map((d) => d.text).join() }) } }
        }
        return push.call(this, w)
      }
      document.querySelector('.ed .cm-content').focus(); if (words) document.execCommand('insertText', false, words)
      // The editor sees what was typed a moment later.
      timer(() => { began = performance.now(); window.askTyped(probe) }, 200)
    }), words, probe)
    await p.run(() => { const was = IDBDatabase.prototype.transaction; window.reading = (db) => was.call(db, 'drafts') })
    const kept = await quit(' LAST WORDS', 901); assert.match(kept.text, /One more line LAST WORDS/); assert.equal(kept.saving, false)
    // The disk is full: it says so once, and a second Quit goes through.
    await p.run(() => { const was = IDBObjectStore.prototype.put; IDBObjectStore.prototype.put = () => { throw new DOMException('Full', 'QuotaExceededError') }; window.again = () => { IDBObjectStore.prototype.put = was } })
    const full = await quit(' FULL', 902); assert.equal(full.saving, true, 'a write that fails is not saved'); assert.doesNotMatch(full.text, /FULL/); assert.equal((await quit('', 903)).saving, false, 'nobody gets stuck'); await p.run(() => window.again())
    // The database never answers: the desktop window still hears it within its three seconds.
    await p.run(() => { const was = IDBDatabase.prototype.transaction; IDBDatabase.prototype.transaction = () => ({ objectStore: () => ({ put() {}, delete() {} }) }); window.again = () => { IDBDatabase.prototype.transaction = was } })
    const slow = await quit(' SLOW', 904); assert.equal(slow.saving, true); assert.ok(slow.took < 2900, `${slow.took} ms`); await p.run(() => window.again())
    for (let i = 0; i < 9 && await p.run(`/LAST WORDS|FULL|SLOW/.test(${DOC})`); i++) { await p.key('z', ctrl); await wait(60) }
    assert.equal(await p.run(`/LAST WORDS|FULL|SLOW/.test(${DOC})`), false, 'taken back'); await holds('One more line')
    // Back to what is in the file with Ctrl Z, and forward again.
    await p.key('z', ctrl); await until(p, `!document.querySelector('.fp header').innerText.includes('Not saved')`, 'as in the file'); await until(p, `!${DOC}.includes('One more line')`, 'without the new line'); await p.key('y', ctrl); await sees('Not saved', '.fp header')
    await p.key('s', ctrl); await sees('Saved', '.fp header'); assert.equal(await inFile('README.md'), was + 'One more line'); await until(p, `!document.querySelector('.ft-r').innerText.includes('not saved')`, 'no mark')
    // Done asks when there is something to lose.
    await p.type('x'); await click('.fp .b', 'Done'); await sees('Save your text?', '.dialog'); await click('.dialog .b', 'Don’t save'); await not('.ed'); assert.ok(!(await inFile('README.md')).endsWith('x'))
    await row('.env'); await sees('holds secrets', '.fp'); assert.equal(await p.run(`!!${find('.fp .b', 'Change this file')}`), false)
  })

  await part('own window', async () => {
    // Typed here, typed on in a window of its own, and back: the newest words are there, not the ones this window remembers.
    await open(); await files(); await row('src'); await edit('README.md'); await toEnd(); await p.type('From the first window'); await sees('Not saved', '.fp header'); await wait(600)
    await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.key('n', { ctrl: true, shift: true }); await until(p, `document.querySelector('.nav.task [aria-label="In its own window"]')`, 'the chat has a window of its own'); await not('.ed')
    // The other window isn't there in the demo, so what it writes is written here, in the same place.
    const id = await p.run(() => new Promise((yes, no) => {
      const r = indexedDB.open('unsaved', 1); r.onerror = no
      r.onsuccess = () => { const t = r.result.transaction('drafts', 'readwrite'), s = t.objectStore('drafts'), c = s.openCursor(); let id; c.onsuccess = () => { const x = c.result; if (!x) return; id = x.value.task; x.update({ ...x.value, text: x.value.text + ' and the second' }) }; t.oncomplete = () => { r.result.close(); yes(id) } }
    }))
    await p.run((task) => { window.fromWindow({ is: 'list', all: [] }); window.fromWindow({ is: 'left', task, draft: null, then: 'open' }) }, id)
    await until(p, `document.querySelector('.chat .box textarea')`, 'the chat is back'); if (!(await n('.tr'))) await files(); if (!(await n('.ed .cm-content'))) await row('README.md')
    await until(p, `document.querySelector('.ed .cm-content')`, 'the editor'); await toEnd(); await holds('From the first window and the second')
    // And it stays that way in what is kept.
    await p.type('!'); await wait(700); await click('.fp .b', 'Close the file'); await not('.fp'); await click('.ft-u', 'README.md isn’t saved yet'); await until(p, `document.querySelector('.ed .cm-content')`, 'once more'); await toEnd(); await holds('and the second!')
    // A text that could not be written is only in this window. So it is still here when the chat comes back.
    await p.run(() => { const was = IDBObjectStore.prototype.put; IDBObjectStore.prototype.put = () => { throw new DOMException('Full', 'QuotaExceededError') }; window.room = () => { IDBObjectStore.prototype.put = was } })
    await p.type(' Only here'); await holds('Only here'); await wait(700)
    await p.run((task) => { window.fromWindow({ is: 'left', task, draft: null, then: 'open' }) }, id); await wait(300)
    await click('.fp .b', 'Close the file'); await not('.fp'); await click('.ft-u', 'README.md isn’t saved yet'); await until(p, `document.querySelector('.ed .cm-content')`, 'and again'); await toEnd(); await holds('and the second! Only here')
    await p.run(() => window.room()); await p.type('.'); await wait(700)
  })

  await part('two back', async () => {
    // Two chats come back right after each other. The first reading still finds the older text of the second chat, and it doesn't count.
    await open(); await files(); await edit('README.md'); await toEnd(); await p.type('Of the first chat'); await sees('Not saved', '.fp header')
    await click('.nav.task', 'Upgrade to'); await until(p, `document.querySelector('.chat .box textarea') && !document.querySelector('.ed')`, 'the other chat'); if (!(await n('.tr'))) await files(); await edit('README.md'); await toEnd(); await p.type('The older words'); await sees('Not saved', '.fp header'); await wait(700)
    const [one, two] = await p.run(() => new Promise((yes, no) => { const r = indexedDB.open('unsaved', 1); r.onerror = no; r.onsuccess = () => { const q = r.result.transaction('drafts').objectStore('drafts').getAll(); q.onsuccess = () => { r.result.close(); const of = (t) => q.result.find((d) => d.text.includes(t)).task; yes([of('Of the first chat'), of('The older words')]) } } }))
    assert.notEqual(one, two); await click('.nav.task', 'Fix double'); await until(p, `document.querySelector('.ed .cm-content')`, 'the first chat')
    // What a reading found is given later, in the order in which they were asked.
    await p.run(() => { const was = IDBObjectStore.prototype.getAll; window.found = []; IDBObjectStore.prototype.getAll = function () { const q = was.call(this), o = {}; q.onsuccess = () => window.found.push(() => { o.result = q.result; o.onsuccess() }); return o }; window.give = () => { IDBObjectStore.prototype.getAll = was; for (const f of window.found) f() } })
    await p.run((task) => window.fromWindow({ is: 'left', task, draft: null, then: 'nothing' }), one); await until(p, 'window.found.length === 1', 'the first reading')
    await p.run((task) => new Promise((yes, no) => { const r = indexedDB.open('unsaved', 1); r.onerror = no; r.onsuccess = () => { const t = r.result.transaction('drafts', 'readwrite'), c = t.objectStore('drafts').openCursor(); c.onsuccess = () => { const x = c.result; if (!x) return; if (x.value.task === task) x.update({ ...x.value, text: x.value.text.replace('The older words', 'The newer words') }); x.continue() }; t.oncomplete = () => { r.result.close(); yes() } } }), two)
    await p.run((task) => window.fromWindow({ is: 'left', task, draft: null, then: 'open' }), two); await until(p, 'window.found.length === 2', 'the second reading'); await p.run(() => window.give())
    await until(p, `document.querySelector('.nav.task.on')?.innerText.includes('Upgrade to') && document.querySelector('.chat .box textarea')`, 'the second chat'); if (!(await n('.tr'))) await files(); if (!(await n('.ed .cm-content'))) await row('README.md')
    await until(p, `document.querySelector('.ed .cm-content')`, 'its editor'); await toEnd(); await holds('The newer words')
  })

  await part('not written', async () => {
    const texts = () => p.run(() => new Promise((yes, no) => { const r = indexedDB.open('unsaved', 1); r.onerror = no; r.onsuccess = () => { const q = r.result.transaction('drafts').objectStore('drafts').getAll(); q.onsuccess = () => { r.result.close(); yes(q.result.map((d) => [d.path, d.text])) } } }))
    const full = () => p.run(() => { const was = IDBObjectStore.prototype.put; IDBObjectStore.prototype.put = () => { throw new DOMException('Full', 'QuotaExceededError') }; window.room = () => { IDBObjectStore.prototype.put = was } }), room = () => p.run(() => window.room())
    const has = async (path, t) => (await texts()).some(([x, y]) => x === path && y.includes(t)), again = async (name) => { await click('.fp .b', 'Close the file'); await not('.fp'); await click('.ft-u', `${name} isn’t saved yet`); await until(p, `document.querySelector('.ed .cm-content')`, 'the editor again'); await toEnd() }
    let probe = 700; const quit = (n = ++probe) => p.run((n) => new Promise((yes) => { const look = () => { const w = window.updatesAsked.find((w) => w.probe === n); if (w) yes({ saving: !!w.saving, any: w.any }); else setTimeout(look, 20) }; window.askTyped(n); look() }), n)
    await open(); await until(p, () => typeof window.askTyped === 'function', 'the question of Quit'); await files(); await edit('README.md'); await toEnd(); await p.type('Kept words'); await wait(700); assert.ok(await has('README.md', 'Kept words'))
    // A new name while there is no room: the text stays under the old one until it stands under the new one.
    await full(); await row('README.md'); await p.key('F2'); await until(p, `document.activeElement?.ariaLabel === 'New name'`, 'the name'); await p.type('START'); await p.key('Enter'); await sees('Renamed to'); await wait(700)
    assert.ok(await has('README.md', 'Kept words'), 'the old name still has it'); assert.equal(await has('START.md', 'Kept words'), false)
    // Quit tries it again. It says once that it didn't work, and then it lets you go. An update doesn't restart by itself meanwhile.
    const one = await quit(); assert.deepEqual(one, { saving: true, any: true }); assert.deepEqual(await quit(), { saving: false, any: true })
    await room(); assert.deepEqual(await quit(), { saving: false, any: false }); assert.ok(await has('START.md', 'Kept words')); assert.equal(await has('README.md', 'Kept words'), false, 'the old name is gone')
    // Words that are being written while the texts are read: the older ones that the reading finds don't count.
    const id = await p.run(() => document.querySelector('.nav.task.on').dataset.key); await again('START.md'); await holds('Kept words')
    await p.run(() => {
      const all = IDBObjectStore.prototype.getAll; IDBObjectStore.prototype.getAll = function () { const q = all.call(this), o = {}; q.onsuccess = () => { window.give = () => { o.result = q.result; o.onsuccess() } }; IDBObjectStore.prototype.getAll = all; return o }
      const was = IDBDatabase.prototype.transaction; IDBDatabase.prototype.transaction = function (...a) { const t = was.apply(this, a); if (a[1] !== 'readwrite') return t; IDBDatabase.prototype.transaction = was; let f; t.addEventListener('complete', () => { window.done = () => f() }); return { objectStore: (n) => t.objectStore(n), set oncomplete(x) { f = x }, set onerror(x) {}, set onabort(x) {} } }
    })
    await p.run((task) => window.fromWindow({ is: 'left', task, draft: null, then: 'open' }), id); await until(p, () => !!window.give, 'the reading'); await toEnd(); await p.type(' and newer'); await until(p, () => !!window.done, 'the writing')
    await p.run(() => window.give()); await wait(100); await p.run(() => window.done()); await wait(100); await again('START.md'); await holds('Kept words and newer')
  })

  await part('keys', async () => {
    await open(); await files(); await row('src'); await row('src/app'); await edit('src/app/planner.ts'); await toEnd()
    // Tab is room in the way of the file, and the colours follow a comment that is still open.
    await p.key('Enter'); await p.type('if (a) {'); await p.key('Enter'); await p.key('Tab'); await p.type('go()'); assert.ok((await doc()).endsWith('if (a) {\n  go()'), await doc())
    await p.key('Home', ctrl); await p.type('/*'); await until(p, `document.querySelectorAll('.ed .cm-line')[1].querySelector('.h-c')`, 'all of it is a comment now'); await p.key('z', ctrl); await until(p, `!document.querySelectorAll('.ed .cm-line')[1].querySelector('.h-c')`, 'and not anymore')
    await p.key('f', ctrl); await until(p, `document.querySelector('.finder input') === document.activeElement`, 'the find bar'); await p.type('lesson'); await until(p, `CSS.highlights.get('find-on')?.size === 1`, 'found'); await p.key('Escape')
    // An empty past undoes nothing else in the app.
    await click('.ed .cm-line'); for (let i = 0; i < 8; i++) await p.key('z', ctrl); assert.ok(!(await text('.fp header')).includes('Not saved'))
  })

  await part('clash', async () => {
    await open(); await files(); await edit('README.md'); const was = await doc()
    // Nothing of yours yet: the new text just comes.
    await outside('README.md', 'From the agent\n' + was); await p.run(() => dispatchEvent(new Event('focus'))); await until(p, `document.querySelector('.ed .cm-line').innerText.includes('From the agent')`, 'the new text'); assert.equal(await n('.ed-c'), 0)
    await toEnd(); await p.type('Mine'); await outside('README.md', 'Again\n' + was); await p.key('s', ctrl); await sees('changed while you were writing', '.ed-c'); assert.equal(await p.run(`window.asked.filter((r) => r.cmd === 'task.write').length`), 1)
    await shot('clash'); await click('.ed-c .b', 'Compare them'); await until(p, `document.querySelector('.ed .dl.add') && document.querySelector('.ed .dl.del')`, 'both'); await sees('Mine', '.ed .fp-s'); await sees('Again', '.ed .fp-s'); await shot('compare'); await click('.ed-c .b', 'Back to my text')
    // No key saves over it by accident.
    await p.key('s', ctrl); await wait(100); assert.equal(await p.run(`window.asked.filter((r) => r.cmd === 'task.write').length`), 1)
    await click('.ed-c .b', 'Keep my text'); await not('.ed-c'); assert.ok((await inFile('README.md')).endsWith('Mine')); await undo('saved over the other one'); await until(p, `document.querySelector('.ed .cm-line').innerText.startsWith('Again')`, 'theirs is back')
    // The other way: theirs, and Ctrl Z brings yours.
    await toEnd(); await p.type('Mine again'); await outside('README.md', 'Third\n' + was); await p.run(() => dispatchEvent(new Event('focus'))); await sees('changed while', '.ed-c'); await click('.ed-c .b', 'Take the other'); await until(p, `document.querySelector('.ed .cm-line').innerText.startsWith('Third')`, 'theirs'); await p.key('z', ctrl); await until(p, `document.querySelector('.ed .cm-content').innerText.includes('Mine again')`, 'yours'); await sees('Not saved', '.fp header')
    // Gone: it can be saved again.
    await outside('README.md', null); await p.run(() => dispatchEvent(new Event('focus'))); await sees('isn’t there anymore', '.ed-c'); await click('.ed-c .b', 'Save it again'); await not('.ed-c'); assert.ok((await inFile('README.md')).endsWith('Mine again'))
  })

  // The file was closed while an agent wrote in it. The warning stays until you choose, and Ctrl S doesn't choose for you.
  await part('reopen', async () => {
    const writes = () => p.run(`window.asked.filter((r) => r.cmd === 'task.write').length`), back = async () => { await click('.ft-u', 'README.md isn’t saved yet'); await until(p, `document.querySelector('.ed .cm-content')`, 'the editor by itself') }
    await open(); await files(); await edit('README.md'); const was = await doc(); await toEnd(); await p.type('Mine'); await sees('Not saved', '.fp header'); await click('.fp .b', 'Close the file'); await not('.fp')
    await outside('README.md', 'From the agent\n' + was); await back(); await sees('changed while you were writing', '.ed-c'); await wait(700); await p.run(() => dispatchEvent(new Event('focus'))); await wait(300)
    assert.equal(await n('.ed-c'), 1, 'the warning stays'); await click('.ed .cm-line'); await p.key('s', ctrl); await wait(300)
    assert.equal(await writes(), 0, 'nothing is saved without a choice'); assert.ok((await p.run(() => window.savrionDemo.read('Fix double', 'README.md'))).startsWith('From the agent')); assert.equal(await n('.ed-c'), 1)
    // Closed and opened once more: still both.
    await click('.fp .b', 'Close the file'); await not('.fp'); await back(); await wait(700); assert.equal(await n('.ed-c'), 1, 'the warning stays the second time')
    // The agent takes its change back: nothing is in the way anymore, and your text can be saved.
    await outside('README.md', was); await p.run(() => dispatchEvent(new Event('focus'))); await not('.ed-c'); await sees('Not saved', '.fp header'); await holds('Mine'); await p.key('s', ctrl); await sees('Saved', '.fp header'); assert.equal(await inFile('README.md'), was + 'Mine')
    // The other one was chosen.
    await toEnd(); await p.type('More'); await sees('Not saved', '.fp header'); await click('.fp .b', 'Close the file'); await not('.fp'); await outside('README.md', 'Again\n' + was); await back(); await sees('changed while', '.ed-c'); await wait(500); await click('.ed-c .b', 'Take the other'); await not('.ed-c'); await until(p, `document.querySelector('.ed .cm-line').innerText.startsWith('Again')`, 'theirs'); await until(p, `!document.querySelector('.fp header').innerText.includes('Not saved')`, 'as in the file')
    // Gone: the text can be copied too, for when it can't be saved there.
    await toEnd(); await p.type('Last'); await outside('README.md', null); await p.run(() => dispatchEvent(new Event('focus'))); await sees('isn’t there anymore', '.ed-c'); assert.equal(await p.run(`!!${find('.ed-c .b', 'Copy your text')}`), true, 'Copy your text'); await shot('gone')
  })

  // An agent can take a file away for a moment. When it's back as it was, nothing was changed while you were writing.
  await part('away', async () => {
    const writes = () => p.run(`window.asked.filter((r) => r.cmd === 'task.write').length`), focus = () => p.run(() => dispatchEvent(new Event('focus'))), close = async () => { await click('.fp .b', 'Close the file'); await not('.fp') }
    const back = async () => { await click('.ft-u', 'README.md isn’t saved yet'); await until(p, `document.querySelector('.ed .cm-content')`, 'the editor by itself') }
    await open(); await files(); await edit('README.md'); const was = await doc(); await toEnd(); await p.type('Mine'); await sees('Not saved', '.fp header'); await close()
    await outside('README.md', null); await back(); await sees('isn’t there anymore', '.ed-c'); await sees('Not saved', '.fp header'); await holds('Mine')
    // Closed and opened once more while it's away.
    await close(); await back(); await sees('isn’t there anymore', '.ed-c')
    await outside('README.md', was); await focus(); await not('.ed-c'); await wait(700); await focus(); await wait(300)
    assert.equal(await n('.ed-c'), 0, 'no warning'); await sees('Not saved', '.fp header'); assert.equal(await writes(), 0)
    await click('.ed .cm-line'); await p.key('s', ctrl); await sees('Saved', '.fp header'); assert.equal(await writes(), 1); assert.equal(await inFile('README.md'), was + 'Mine')
    // Back with another text: that one is asked about.
    await toEnd(); await p.type('More'); await sees('Not saved', '.fp header'); await close(); await outside('README.md', null); await back(); await sees('isn’t there anymore', '.ed-c'); await outside('README.md', 'Again\n' + was); await focus(); await sees('changed while you were writing', '.ed-c')
    await click('.ed-c .b', 'Take the other'); await not('.ed-c'); await until(p, `!document.querySelector('.fp header').innerText.includes('Not saved')`, 'as in the file')
    // Your text can be empty too, and is still yours.
    await click('.ed .cm-line'); await p.key('a', ctrl); await p.key('Delete'); await sees('Not saved', '.fp header'); await close(); await outside('README.md', null); await back(); await sees('isn’t there anymore', '.ed-c'); await sees('Not saved', '.fp header')
    await outside('README.md', 'Again\n' + was); await focus(); await not('.ed-c'); await sees('Not saved', '.fp header'); await p.key('s', ctrl); await sees('Saved', '.fp header'); assert.equal(await inFile('README.md'), '')
  })

  // Only what changed is in view, so a folder there has more in it than you see.
  await part('changed', async () => {
    await open(); await files(); await p.run(() => [...document.querySelectorAll('.seg button')].find((b) => /changed$/.test(b.innerText.trim())).click()); await until(p, `document.querySelector('.tr.dir')`, 'a folder with changes')
    const [folder, file] = await p.run(() => [document.querySelector('.tr.dir').dataset.path, document.querySelector('.tr:not(.dir, .gone)').dataset.path]), menu = () => p.run(() => [...document.querySelectorAll('.menu .mi')].map((e) => e.innerText.trim()))
    await click(rowOf(folder), '', { right: true }); let l = await menu(); await shot('changed'); assert.ok(l.some((t) => t.startsWith('Copy path'))); assert.ok(!l.some((t) => /^(Delete|Move|Rename)/.test(t)), `a folder: ${l}`); await p.key('Escape'); await not('.menu')
    await p.run(() => document.querySelector('.ft-r').focus()); await p.key('Delete'); await wait(200); assert.equal((await asked('task.remove')).length, 0, 'the Delete key on a folder')
    // One file still can. Together with a folder it's only about the file.
    await click(rowOf(file), '', { right: true }); l = await menu(); assert.ok(l.some((t) => t.startsWith('Delete')) && l.some((t) => t.startsWith('Move to a folder')), `a file: ${l}`); await p.key('Escape'); await not('.menu')
    await click(rowOf(folder), '', { mod: 2 }); await p.run(() => document.querySelector('.ft-r').focus()); await p.key('Delete'); await until(p, `window.asked.some((r) => r.cmd === 'task.remove')`, 'the file goes'); assert.deepEqual((await asked('task.remove'))[0].paths, [file])
    // All files in view: a folder is all of it, and can go.
    await click('.seg button', 'All'); await until(p, `document.querySelectorAll('.tr').length > 3`, 'all files'); await row('src', { right: true }); l = await menu(); assert.ok(l.some((t) => t.startsWith('Delete')) && l.some((t) => t.startsWith('Move to a folder')), `a folder in All: ${l}`); await p.key('Escape')
  })

  await part('files', async () => {
    await open(); await files()
    await click('.chip-x', 'New file or folder'); await choose('New file'); await until(p, `document.activeElement?.ariaLabel === 'Name of the new file'`, 'the name'); await p.type('nul'); await p.key('Enter'); await sees('Windows keeps this name', '.naming'); await shot('name')
    await p.run(() => document.activeElement.select()); await p.type('notes/plan.md'); await p.key('Enter'); await until(p, `document.querySelector('.ed .cm-content')`, 'open to write'); await p.type('Plan'); await p.key('s', ctrl); await sees('Saved', '.fp header'); assert.equal(await inFile('notes/plan.md'), 'Plan')
    // Another name, with F2. What isn't saved goes along.
    await p.type(' B'); await row('notes/plan.md'); await p.key('F2'); await until(p, `document.activeElement?.ariaLabel === 'New name'`, 'the name'); assert.deepEqual(await p.run(`[document.activeElement.selectionStart, document.activeElement.selectionEnd]`), [0, 4]); await p.type('idea'); await p.key('Enter'); await sees('idea.md', '.ft-r'); await sees('Renamed to “idea.md”')
    await until(p, `document.querySelector('.fp').dataset.path === 'notes/idea.md' && document.querySelector('.ed .cm-content')?.innerText.includes('Plan B')`, 'the open file has its new name'); await sees('not saved', '.ft-r')
    // Esc keeps the name.
    await row('notes/idea.md'); await p.key('F2'); await p.type('zzz'); await p.key('Escape'); await not('.naming'); assert.ok((await text('.ft-r')).includes('idea.md'))
    // Unsaved text asks first.
    await row('notes/idea.md', { right: true }); await choose('Delete'); await sees('That goes for good', '.dialog'); await click('.dialog .b', 'Keep it'); assert.equal((await asked('task.remove')).length, 0)
    await click('.fp .b', 'Save'); await sees('Saved', '.fp header')
    // In another folder: from the menu, by dragging, and back.
    await row('notes/idea.md', { right: true }); await choose('Move to a folder'); await sees('Move “idea.md” to', '.dialog'); await p.type('docs'); await until(p, `document.querySelector('.mv-l .on')?.innerText.startsWith('docs')`, 'the folder'); await shot('move'); await p.key('Enter'); await until(p, `window.asked.some((r) => r.cmd === 'task.rename' && r.args.to === 'docs/idea.md')`, 'moved'); await sees('moved to docs')
    await wait(200); assert.equal(await drag(await at(rowOf('docs/idea.md')), await at(rowOf('notes'))), 'notes'); await until(p, `window.asked.at(-1) && window.asked.some((r) => r.cmd === 'task.rename' && r.args.from === 'docs/idea.md' && r.args.to === 'notes/idea.md')`, 'dragged')
    await until(p, `document.querySelector('.fp').dataset.path === 'notes/idea.md'`, 'the open file follows')
    // The Recycle Bin, and out of it again.
    await row('notes'); await wait(60); await p.run(() => document.querySelector('.ft-r').focus()); await p.key('Delete'); await until(p, `![...document.querySelectorAll('.tr-n')].some((e) => e.innerText.startsWith('notes'))`, 'gone'); await not('.fp'); await undo('is in the Recycle Bin'); await until(p, `[...document.querySelectorAll('.tr-n')].some((e) => e.innerText.startsWith('notes'))`, 'back')
  })

  await part('no bin', async () => {
    await open('&nobin'); await files(); await row('package.json', { right: true }); await choose('Delete'); await sees('for good?', '.dialog'); assert.equal(await p.run(`document.activeElement.innerText.startsWith('Keep it')`), true); await shot('forever')
    await p.key('Enter'); await not('.dialog'); assert.ok((await text('.ft-r')).includes('package.json')); assert.equal((await asked('task.remove')).filter((a) => a.forever).length, 0)
    await row('package.json', { right: true }); await choose('Delete'); await click('.dialog .b', 'Delete for good'); await until(p, `!document.querySelector('.ft-r').innerText.includes('package.json')`, 'gone')
  })

  await part('narrow', async () => {
    await p.media({ 'prefers-color-scheme': 'light' }); await open('', 820, 700); await p.key('p', ctrl); await until(p, `document.querySelector('.tr')`, 'the folders'); await edit('README.md'); await toEnd(); await p.type('Line'); await sees('Not saved', '.fp header')
    assert.ok(await p.run(`document.querySelector('.fp header').scrollWidth <= document.querySelector('.fp header').clientWidth + 1`), 'the header fits'); await shot('narrow-light')
    // The keys of the app work while you write, also where the file covers the folders.
    await inAll(); await p.key('Escape'); await sees('README.md isn’t saved yet', '.ft-u')
    await open(); await files(); await row('src'); await row('src/app'); await edit('src/app/planner.ts'); await toEnd(); await p.key('Enter'); await p.type('// A note of mine'); await wait(100); await shot('edit-light'); await p.media({ 'prefers-color-scheme': 'dark' }); await wait(250); await shot('edit-dark')
    await inAll(); await p.type('lesson'); await until(p, `document.querySelectorAll('.sx-l').length > 5`, 'lines'); await wait(150); await shot('search-dark'); await p.media({ 'prefers-color-scheme': 'light' }); await wait(400); await shot('search-light')
  })
})
