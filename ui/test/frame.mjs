// The frame around the chat: sidebar, deleting, merging, finding, right click, comments. With the real mouse and the real keys of Edge.
// Run one part with: node test/frame.mjs merge
import assert from 'node:assert/strict'
import { late, until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify
await withEdge(async (p) => {
  const has = (t) => `document.body.innerText.includes(${str(t)})`, sees = (t, ms) => until(p, has(t), t, ms), there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms), not = (s) => until(p, `!document.querySelector(${str(s)})`, `no ${s}`)
  const text = (s) => p.run(`document.querySelector(${str(s)})?.innerText ?? null`), n = (s) => p.run(`document.querySelectorAll(${str(s)}).length`)
  const spot = (s, i = 0) => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].at(${i}); if (!e) throw new Error('Not there: ' + ${str(s)}); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
  const send = (type, x, y, more = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1, ...more })
  const click = async (s, i = 0, { right, mod = 0, times = 1 } = {}) => {
    const [x, y] = typeof s === 'string' ? await spot(s, i) : s, button = right ? 'right' : 'left'
    await send('mouseMoved', x, y, { button: 'none' })
    for (let k = 1; k <= times; k++) { await send('mousePressed', x, y, { button, clickCount: k, modifiers: mod }); await send('mouseReleased', x, y, { button, clickCount: k, modifiers: mod }) }
    await wait(60)
  }
  const named = (t) => p.run(`[...document.querySelectorAll('.nav.task')].findIndex((b) => b.title.startsWith(${str(t)}))`)
  const task = async (t, how) => { await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith(${str(t)}))`, `${t} in the sidebar`); await click('.nav.task', await named(t), how); await wait(150) }
  const menu = () => p.run(`[...document.querySelectorAll('.menu .mi')].map((b) => b.innerText.split('\\n')[0])`)
  const choose = async (t) => { const i = (await menu()).indexOf(t); assert.ok(i >= 0, `${t} is in the menu: ${await menu()}`); await click('.menu .mi', i); await wait(100) }
  const title = () => text('.title h1')
  /// Everything the window asked of the engine since the last time.
  const asked = () => p.run(`(window.said ??= []).splice(0)`)
  const open = async (q, w = 1440, h = 900) => { const t = Date.now(); await p.size(w, h); await p.open(q); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts', 20000); late(t, `the load of ${q}`); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }); await wait(250) }
  const part = async (name, f) => { if (only && only !== name) return; const t = Date.now(); await f(); assert.deepEqual(p.errors, [], name); console.log(`${name}: good, ${Math.round((Date.now() - t) / 100) / 10} s`) }

  await part('esc', async () => {
    await open('?full&still'); await task('Upgrade to Vite 8'); await asked()
    await p.run(() => document.querySelector('.side .nav.on').focus()); await p.key('Escape'); await wait(100)
    assert.ok(!(await asked()).some((r) => r.cmd === 'task.stop'), 'Esc in the sidebar stops nothing')
    await click('.title h1'); await p.key('b', { ctrl: true }); await p.key('b', { ctrl: true }); await p.run(() => document.querySelector('.box textarea').focus()); await p.key('Escape'); await wait(100)
    assert.ok((await asked()).some((r) => r.cmd === 'task.stop'), 'Esc in the chat does')
  })

  await part('places', async () => {
    await open('?full&still'); await task('Fix double charge'); await there('.review .sect')
    await p.run(() => { document.querySelector('.review-r').scrollTop = 420 }); await wait(300)
    const was = await p.run(() => [...document.querySelectorAll('.review .dl')].map((x) => [x.closest('.sect').dataset.path + x.dataset.l, Math.round(x.getBoundingClientRect().top)]).find((x) => x[1] > 100))
    await task('Upgrade to Vite 8'); await there('.box textarea'); await task('Fix double charge'); await there('.review .sect'); await wait(300)
    const now = await p.run((k) => Math.round([...document.querySelectorAll('.review .dl')].find((x) => x.closest('.sect').dataset.path + x.dataset.l === k)?.getBoundingClientRect().top), was[0])
    assert.ok(Math.abs(now - was[1]) <= 2, `Review opens at the same line: ${was} now ${now}`)
    // A new start of the app. The recording empties what was saved, the app doesn't.
    const { identifier } = await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: 'Storage.prototype.clear = () => {}' })
    // The place in the chat too, per task: the row at the top stays at the top.
    const top = () => p.run(() => { const v = document.querySelector('[data-chat]').getBoundingClientRect().top, r = [...document.querySelectorAll('.row[data-i]')].find((x) => x.getBoundingClientRect().bottom > v + 5); return [r.innerText.slice(0, 40), Math.round(r.getBoundingClientRect().top - v)] })
    await task('Rewrite the hosting'); await p.size(900, 480); await there('.row[data-i]'); await wait(200); await p.run(() => { const b = document.querySelector('[data-chat]'); b.scrollTop = Math.round((b.scrollHeight - b.clientHeight) / 2) }); await wait(400)
    const before = await top(); assert.ok(await p.run(() => document.querySelector('[data-chat]').scrollTop > 0), 'the chat scrolled')
    await p.size(1440, 900); await task('Where do we'); await there('.box textarea'); await wait(200)
    await p.open('?full&still', true); await there('.title h1'); await there('.box textarea')
    assert.equal(await title(), 'Where do we round prices?', 'the last task opens after a restart')
    await task('Rewrite the hosting'); await p.size(900, 480); await there('.row[data-i]'); await wait(300); assert.deepEqual(await top(), before, 'the chat opens where you were')
    await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier })
  })

  // One task has a place in its chat and one in Review. Neither may take the other's away.
  await part('both places', async () => {
    await open('?full&still'); await p.size(900, 480); await task('Fix double charge'); await there('.review .sect')
    const chat = () => p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => /^Chat/.test(b.innerText.trim())).click())
    const inReview = () => p.run(() => { const v = document.querySelector('.review-r').getBoundingClientRect().top, x = [...document.querySelectorAll('.review .dl')].find((e) => e.getBoundingClientRect().top > v + 40); return [x.closest('.sect').dataset.path, x.dataset.l, Math.round(x.getBoundingClientRect().top - v)] })
    const inChat = () => p.run(() => { const v = document.querySelector('[data-chat]').getBoundingClientRect().top, r = [...document.querySelectorAll('.row[data-i]')].find((x) => x.getBoundingClientRect().bottom > v + 5); return [r.dataset.i, Math.round(r.getBoundingClientRect().top - v)] })
    await p.run(() => { document.querySelector('.review-r').scrollTop = 600 }); await wait(400); const review = await inReview()
    await chat(); await there('.row[data-i]'); await wait(200); await p.run(() => { const b = document.querySelector('[data-chat]'); b.scrollTop = Math.round((b.scrollHeight - b.clientHeight) / 2) }); await wait(400); const row = await inChat()
    await task('Where do we').catch(() => {}); await wait(300)
    const saved = await p.run(() => { const id = Object.keys(JSON.parse(localStorage['review-places'] ?? '{}'))[0]; return [Array.isArray(JSON.parse(localStorage.places ?? '{}')[id]), !!id] }); assert.deepEqual(saved, [true, true], 'both are kept')
    const { identifier } = await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: 'Storage.prototype.clear = () => {}' })
    await p.open('?full&still', true); await there('.title h1'); await p.size(900, 480); await task('Fix double charge')
    await until(p, () => document.querySelector('.review .sect, .row[data-i]'), 'the task'); await wait(500)
    const near = (a, b, what) => assert.ok(a.slice(0, -1).join() === b.slice(0, -1).join() && Math.abs(a.at(-1) - b.at(-1)) <= 8, `${what}: ${a} then ${b}`)
    if (await p.run(() => !!document.querySelector('.review'))) { near(review, await inReview(), 'Review'); await chat(); await there('.row[data-i]'); await wait(400); near(row, await inChat(), 'the chat') }
    else { near(row, await inChat(), 'the chat'); await p.run(() => [...document.querySelectorAll('main button')].find((b) => /^Read the changes/.test(b.innerText.trim())).click()); await there('.review .sect'); await wait(500); near(review, await inReview(), 'Review') }
    await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier }); await p.size(1440, 900)
  })

  await part('file', async () => {
    await open('?full&still'); await task('Where do we'); await click('.md .path'); await there('.fp .dl.cur')
    const at = await p.run(() => { const l = document.querySelector('.fp .dl.cur'), r = l?.getBoundingClientRect(), b = l?.closest('.fp-s').getBoundingClientRect(); return !!l && r.top >= b.top && r.bottom <= b.bottom })
    assert.ok(at, 'a file that this task did not change opens at its line')
    await click('.fp [aria-label="Close the file"]'); await not('.fp')
  })

  await part('title', async () => {
    await open('?full&still'); await task('Where do we')
    // Tauri listens the same way, and would maximise the window.
    await p.run(() => { window.max = 0; document.addEventListener('mousedown', (e) => { if (e.target.closest('[data-tauri-drag-region]') && e.detail === 2) window.max++ }) })
    await click('.title h1', 0, { times: 2 }); await there('.rename'); assert.equal(await p.run('window.max'), 0)
    await p.type('Prices'); await p.key('Enter'); await until(p, `document.querySelector('.title h1')?.innerText === 'Prices'`, 'the new name')
    await click([await p.run(() => { const r = document.querySelector('.title-l').getBoundingClientRect(); return r.right - 10 }), 20], 0, { times: 2 }); assert.equal(await p.run('window.max'), 1, 'next to the name it still maximises')
  })

  await part('send back', async () => {
    await open('?full&still'); await task('Fix double charge'); await there('.review .num'); await click('.review .num', 3); await there('.review textarea')
    await p.type('Why twice?'); await p.key('Enter'); await wait(200); await asked()
    await p.run(() => document.activeElement.blur()); await p.key('s'); await p.key('s'); await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => /Send/.test(b.innerText))?.click()); await wait(300)
    const sent = (await asked()).filter((r) => r.cmd === 'task.send'); assert.equal(sent.length, 1, 'sent once'); assert.match(sent[0].args.text, /retry\.ts, removed line 19[\s\S]*Why twice\?/)
  })

  await part('comments', async () => {
    await open('?full&still'); await task('Fix double charge'); await there('.review .num')
    const [x, y1] = await spot('.review .num', 4), [, y2] = await spot('.review .num', 7)
    await send('mouseMoved', x, y1, { button: 'none' }); await send('mousePressed', x, y1); for (let i = 1; i <= 4; i++) await send('mouseMoved', x, y1 + (y2 - y1) * i / 4, { buttons: 1 }); await send('mouseReleased', x, y2)
    await there('.review textarea'); assert.ok(await p.run(has('Lines 19 to 22')), 'dragged over four lines'); await p.type('Put this in one line'); await p.key('Enter'); await wait(100)
    assert.equal(await p.run(() => document.activeElement?.tagName !== 'TEXTAREA'), true)
    await click('.review .num', 1); await there('.review textarea'); await p.key('Escape'); await not('.review textarea')
    await p.run(() => document.querySelector('.review-r').focus()); await p.key('ArrowDown'); await p.key('ArrowDown', { shift: true }); await p.key('c'); await there('.review textarea'); assert.match(await p.run(() => document.querySelector('.review textarea').closest('.cm, [class]').parentElement.innerText), /Lines \d+ to \d+/); await p.key('Escape'); await wait(80)
    await p.key('w'); await wait(150); assert.ok(await n('.review .wrap, .review.wrap'), 'W wraps'); await p.key('w')
    await click('.review-l header .b'); assert.ok((await menu()).some((t) => /^Since your last message/.test(t)))
  })

  await part('merge', async () => {
    await open('?full&still'); await task('Fix double charge'); await there('.review .sect'); await wait(300); await asked()
    // A program that still runs changes a file. The window doesn't know, so the merge must not happen.
    await p.run(() => window.savrionDemo.sneak('Fix double charge', 'payments/keys.ts'))
    await p.key('M', { ctrl: true, shift: true }); await sees('1 file changed since you looked'); assert.ok(!(await p.run(has('Nothing is merged yet'))))
    await click('.newer .b'); await sees('// added while you looked')
    const heard = await asked(), i = heard.findIndex((r) => r.cmd === 'task.merge'); assert.ok(heard[i].args.seen, 'it says which list you saw'); assert.ok(!heard.slice(0, i).some((r) => r.cmd === 'task.files'), 'the list is not read again in the press itself')
    await wait(200); await p.key('M', { ctrl: true, shift: true }); await sees('Nothing is merged yet'); assert.equal(await n('.newer'), 0)
    // It follows you to every other screen, and can be undone there.
    for (const go of [() => task('Where do we'), () => p.key('n', { ctrl: true }), () => p.key(',', { ctrl: true })]) { await go(); await until(p, `/merges into main/.test(document.querySelector('.toast-a')?.innerText ?? '')`, 'the line of the merge') }
    await p.run(() => document.activeElement?.blur()); await p.key('z', { ctrl: true }); await until(p, `!/merges into/.test(document.querySelector('.toast-a')?.innerText ?? '')`, 'undone')
    await p.key('ArrowLeft', { alt: true }); await p.key('ArrowLeft', { alt: true }); await task('Fix double charge'); await there('.review .sect'); await wait(300); await p.key('M', { ctrl: true, shift: true }); await sees('Nothing is merged yet'); await task('Where do we')
    await until(p, `/merged into main/.test(document.querySelector('.toast-a')?.innerText ?? '')`, 'Merged', 15_000)
  })

  await part('merge of a part', async () => {
    await open('?full&still'); await task('Fix double charge'); await there('.review .sect'); await click('.review-l header .b')
    const i = (await menu()).findIndex((t) => /^Since/.test(t)); await click('.menu .mi', i); await wait(400); const part = await n('.review .sect'); await asked()
    await p.key('M', { ctrl: true, shift: true }); await wait(400); assert.ok(!(await asked()).some((r) => r.cmd === 'task.merge'), 'a merge takes everything, so first you see everything'); assert.ok(await n('.review .sect') >= part)
    await p.key('M', { ctrl: true, shift: true }); await sees('Nothing is merged yet')
  })

  await part('allow', async () => {
    // Search may only allow a command that stands there whole.
    for (const [q, name] of [['?odd&still', 'Try the migration'], ['?full&still', 'Change the rules file']]) {
      await open(q); await p.key('k', { ctrl: true }); await there('[role=dialog] input'); await p.type(name); await wait(250)
      assert.ok(!(await p.run(() => [...document.querySelectorAll('[role=dialog] .b')].some((b) => /^Allow/.test(b.innerText)))), `no Allow for ${name}`)
      await p.key('1', { alt: true }); await wait(150); assert.ok(!(await asked()).some((r) => r.cmd === 'task.answer'))
      await p.key('Escape')
    }
    // The overview shows the change itself, and Allow waits until all of it was in view.
    await open('?full&still', 1440, 900); await p.run(() => [...document.querySelectorAll('.side .nav')].find((b) => /^Overview/.test(b.innerText)).click()); await there('.ov')
    const open1 = () => p.run(() => document.querySelector('.ov-need.open')?.innerText.includes('Change the rules file'))
    for (let i = 0; i < 8 && !(await open1()); i++) { await p.key('j'); await wait(200) }
    assert.ok(await open1(), 'the card of the edit'); assert.ok(await n('.ov-need.open .cmd .wl'), 'shows the lines of the change, not only the path')
  })

  await part('sidebar', async () => {
    await open('?full&still'); await task('Fix double charge'); await task('Keys for old', { mod: 2 }); await task('Try the', { mod: 2 }); await sees('2 selected'); assert.equal(await title(), 'Fix double charge on retry')
    await p.key('Escape'); await until(p, `!${has('2 selected')}`, 'cleared'); await task('Change the rules', { mod: 8 }); const many = await n('.nav.task.sel'); assert.ok(many >= 2, `Shift takes all between, ${many}`); await p.key('Escape')
    await p.run(() => document.querySelector('.nav.task.on').focus()); await p.key('ArrowDown'); const a = await p.run('document.activeElement.title'); await p.key('ArrowUp'); assert.equal(await p.run('document.activeElement.title'), 'Fix double charge on retry'); await p.key('ArrowDown'); await p.key('Enter'); await wait(200); assert.equal(await title(), a)
    // Folding, which also keeps the open task.
    const rows = await n('.nav.task'); await click('.side-p'); assert.ok(await n('.nav.task') < rows); assert.equal(await n('.nav.task.on'), 1); await click('.side-p')
    // Unread, and text you didn't send.
    await task('Where do we'); await click('.box textarea'); await p.type('half a thought'); await wait(600); await task('Fix double charge'); await wait(100)
    assert.ok(await p.run(() => !![...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Where do we')).querySelector('svg[aria-label^=Text]')), 'the pencil')
    await task('Where do we', { right: true }); await choose('Mark as unread'); assert.ok(await p.run(() => !![...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Where do we')).querySelector('.new')), 'the dot')
    const w = await p.run(() => document.querySelector('.side').offsetWidth), [x, y] = await p.run(() => { const r = document.querySelector('.grip.right').getBoundingClientRect(); return [r.x + r.width / 2, 400] })
    await send('mouseMoved', x, y, { button: 'none' }); await send('mousePressed', x, y); await send('mouseMoved', x + 60, y, { buttons: 1 }); await send('mouseReleased', x + 60, y); await wait(100)
    assert.ok(Math.abs(await p.run(() => document.querySelector('.side').offsetWidth) - w - 60) < 4, 'the edge can be dragged')
  })

  await part('many tasks', async () => {
    await open('?tasks&still'); await wait(500); assert.ok(await n('.nav.task') < 90, `only what is near: ${await n('.nav.task')}`)
    await p.key('j', { ctrl: true }); await wait(300); assert.ok(await p.run(() => { const r = document.querySelector('.nav.task.on')?.getBoundingClientRect(), b = document.querySelector('.side-l').getBoundingClientRect(); return r && r.top >= b.top && r.bottom <= b.bottom }), 'the opened task is in view')
    // A project shows its newest under Older. Opened, all of its thousands are in the list, and that is what is scrolled here.
    await p.run(() => { document.querySelector('.side-l').scrollTop = 0; document.querySelector('.nav.older[aria-expanded=false]').click() }); await wait(300)
    // The first paint after the start draws the planets once, which takes long without a graphics card. That isn't the list.
    await p.run(async () => { document.querySelector('.side-l').scrollTop = 1; await new Promise(requestAnimationFrame) })
    const all = await p.run(async () => { const b = document.querySelector('.side-l'), out = []; await new Promise(requestAnimationFrame); let last = performance.now(); for (let i = 0; i < 40; i++) { b.scrollTop += 700; await new Promise(requestAnimationFrame); const t = performance.now(); out.push(t - last); last = t } return out.sort((x, y) => x - y) })
    // A headless browser sometimes stops for a moment by itself. The one but slowest frame says more.
    console.log(`  frames while scrolling 5,000 tasks: half under ${Math.round(all[20])} ms, the one but slowest ${Math.round(all[38])} ms`); assert.ok(all[38] < 100)
    const deep = await p.run(() => document.querySelector('.side-l').scrollTop); assert.ok(deep > 10_000); await p.run(() => document.querySelectorAll('.nav.task')[20].focus()); for (let i = 0; i < 30; i++) await p.key('ArrowDown'); await wait(100); const f = await p.run(() => { const e = document.activeElement, r = e.getBoundingClientRect(); return [e.closest('.side-l') ? 'nav task' : e.className, e.title, Math.round(r.top), Math.round(r.bottom), innerHeight] }); assert.ok(f[0].includes('nav task') && f[2] > 0 && f[3] < f[4], 'the arrows keep the focus in view: ' + f)
  })

  await part('delete', async () => {
    await open('?full&still'); await task('Upgrade to Vite', { right: true }); await choose('Stop and delete'); await there('.going'); assert.match(await text('.going'), /working/); assert.match(await text('.going'), /Changes not merged/); assert.match(await text('.going'), /until 14 January|until/)
    assert.ok(await p.run(() => /Keep/.test(document.activeElement.innerText)), 'Enter keeps it'); await p.run(() => [...document.querySelectorAll('.going .b')].find((b) => b.innerText.startsWith('Stop and delete')).click())
    await until(p, `![...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith('Upgrade'))`, 'gone'); await wait(150); await p.key('z', { ctrl: true }); await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith('Upgrade'))`, 'back')
    // Nothing to lose: no question, only Undo. Afterwards Search still has it.
    await task('Where do we', { right: true }); await choose('Delete'); await until(p, `/Undo/.test(document.querySelector('.toast-a').innerText)`, 'Undo'); assert.equal(await n('.going'), 0)
    const [x, y] = await spot('.toast'); await send('mouseMoved', x, y, { button: 'none' }); await wait(11_000); assert.ok(await n('.toast'), 'stays while you point at it'); await send('mouseMoved', 5, 500, { button: 'none' })
    await p.key('k', { ctrl: true }); await there('[role=dialog] input'); await p.type('round prices'); await sees('Bring back'); await p.key('Enter'); await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith('Where do we'))`, 'back from Search')
  })

  await part('quiet sidebar', async () => {
    await open('?full&still'); assert.equal(await n('.nav.task .new'), 0, 'what was there before the first start isn’t new')
    assert.equal(await n('.horizon .planet'), 0, 'New task has its own planet, the sidebar none'); assert.equal(await n('.sky .planet'), 1)
    await task('Where do we'); assert.equal(await n('.horizon .planet'), 0, 'the sidebar only has one when you choose that')
    await there('.nav.use .gauge'); const use = await p.run(() => [...document.querySelectorAll('.nav.use')].map((x) => x.innerText.replace(/\s+/g, ' ')))
    assert.ok(use.some((x) => /^Codex 91%, resets /.test(x)) && !use.some((x) => /% used|should last/i.test(x)), `a nearly full plan says how much and when it starts again: ${use}`)
    await click('.side > .nav', 2); await there('.side-l[aria-label=Projects]'); assert.equal(await n('.side-l[aria-label=Projects] .nav'), 3, 'one line per project'); assert.equal(await n('.nav.task'), 0)
    await click('.side-l[aria-label=Projects] .nav', 1); await there('.ov-chip'); await click('.side-l[aria-label=Projects] .nav', 1); await not('.ov-chip')
    // An agent that is off isn't offered for new tasks.
    await click('.side-b .nav', -1); await click('.side-l .nav', 3); await there('[aria-label="Use Codex for new tasks"]'); await click('[aria-label="Use Codex for new tasks"]')
    await p.key('Escape'); await click('.side > .nav', 0); await click('[aria-label^=Model]'); await there('.models'); assert.ok(!(await text('.models')).includes('GPT'), 'no Codex model')
  })

  await part('open folder', async () => {
    await open('?full&still'); await click('.side-p', 0, { right: true }); await choose('Open folder')
    const shown = await p.run(() => window.shown ?? [])
    assert.equal(shown.length, 1, 'Explorer is asked once'); assert.ok(shown[0].project && !shown[0].task && !shown[0].path, `with only the project: ${str(shown)}`)
  })

  await part('web link', async () => {
    await open('?full&still'); await task('Where do'); const opened = () => p.run(() => window.opened ?? [])
    assert.equal((await text('.md a[href] .host'))?.trim(), 'example.com', 'the host stands next to the text')
    // The chat may still be scrolling to its end: click once the link stays put.
    for (let was = '', k = 0; k < 30; k++) { const now = JSON.stringify(await spot('.md a[href]')); if (now === was) break; was = now; await wait(200) }
    await click('.md a[href]'); await there('[role=dialog] .addr'); assert.equal(await text('[role=dialog] .addr'), 'https://example.com/rounding', 'the first click asks, with the whole address'); assert.equal((await opened()).length, 0, 'and opens nothing yet')
    await p.key('Escape'); assert.equal((await opened()).length, 0, 'Esc opens nothing')
    await click('.md a[href]'); await there('[role=dialog]'); await until(p, `!document.querySelector('.dialog')?.getAnimations().length`, 'the question stands still'); await click('[role=dialog] button', 1); assert.deepEqual(await opened(), ['https://example.com/rounding'], 'Open opens it')
    await click('.md a[href]'); assert.equal(await n('[role=dialog]'), 0, 'a site you opened once does not ask again'); assert.equal((await opened()).length, 2)
  })

  await part('right click', async () => {
    await open('?full&still'); await task('Where do we'); await click('.bubble', 0, { right: true }); assert.deepEqual(await menu(), ['Copy your message', 'Edit and send again', 'Go back to this message…', 'New chat from here']); await p.key('Escape')
    await click('.md .path', 0, { right: true }); assert.equal((await menu())[0], 'Open at line 41'); await p.key('Escape'); await not('.menu'); await click('.box textarea', 0, { right: true }); await there('.menu .mi'); assert.deepEqual(await menu(), ['Paste']); await p.key('Escape')
    await p.run(() => { const g = getSelection(), r = document.createRange(); r.selectNodeContents(document.querySelector('.bubble')); g.removeAllRanges(); g.addRange(r) }); await click('.bubble', 0, { right: true }); assert.deepEqual((await menu()).slice(0, 2), ['Copy', 'Ask about this']); await choose('Ask about this'); await there('.dock .qc'); assert.match(await text('.dock .qc'), /^Where do we round prices\?/, 'a quote card above the box (bd8631f), the box keeps only your words')
    await click([900, 200], 0, { right: true }); assert.deepEqual(await menu(), ['Ask on the side', 'Hand over to another agent…', 'Continue in a new chat'], 'the chat itself'); await p.key('Escape'); await not('.menu')
    await open('?full&still'); await click([900, 200], 0, { right: true }); assert.equal(await n('.menu'), 0, 'nothing opens where nothing fits')
    await task('Fix double charge'); await there('.review .dl'); await click('.review .dl', 3, { right: true }); assert.deepEqual((await menu()).slice(0, 2), ['Comment on this line', 'Copy this line']); await choose('Comment on this line'); await there('.review textarea')
  })

  await part('find', async () => {
    await open('?full&still'); await task('Where do we'); await p.key('f', { ctrl: true }); await there('.finder input'); await p.type('round'); await sees('1 of 2'); await p.key('Enter'); await sees('2 of 2'); await p.key('Escape'); await not('.finder')
    // Inside the diff of a step.
    await task('Show canc'); await p.key('f', { ctrl: true }); await there('.finder input'); await p.type('!l.cancelled'); await sees('1 of 1')
    await until(p, () => [...CSS.highlights.get('find-on') ?? []].some((r) => r.startContainer.parentElement.closest('.out.diff')), 'the line in the diff, marked'); await p.key('Escape'); await not('.finder')
    await task('Fix double charge'); await there('.review .sect'); await p.key('f', { ctrl: true }); await there('.finder input'); await p.type('order'); await sees(' of 17'); await p.key('Enter', { shift: true }); await sees('17 of 17'); await p.key('Escape'); await not('.finder'); assert.equal(await title(), 'Fix double charge on retry')
    // 10,000 lines in one file.
    await open('?long&still'); await wait(500); const t = Date.now(); await p.key('f', { ctrl: true }); if (await n('.finder input')) { await p.type('the'); await until(p, `/ of /.test(document.querySelector('.finder').innerText)`, 'the long chat searched'); console.log(`  a long chat searched in ${Date.now() - t} ms`) }
  })

  await part('typing', async () => {
    await open('?full&still'); await task('Where do we'); await click('.title-l'); await p.run(() => document.activeElement?.blur()); await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'H', text: 'H', modifiers: 8, windowsVirtualKeyCode: 72 }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: 'H' }); await wait(60); assert.equal(await p.run(() => document.querySelector('.box textarea').value), 'H', 'the first letter is not lost')
    await p.key('+', { ctrl: true }); await until(p, `/110%/.test(document.querySelector('.toast-a').innerText)`, '110%'); await p.key('0', { ctrl: true }); await sees('100%')
  })

  await part('small lines', async () => {
    await open('?full&still'); await task('Where do we'); await sees('You switched to')
    const h = await p.run(() => Object.fromEntries([...document.querySelectorAll('.row[data-i]')].filter((r) => /^(You switched|Older messages)/.test(r.innerText.trim())).map((r) => [r.innerText.trim().slice(0, 12), Math.round(r.getBoundingClientRect().height)])))
    assert.equal(h['You switched'], h['Older messag'], `"You switched to" is as high as the other small lines: ${str(h)}`)
    // The copy button says that it copied.
    await p.cdp('Browser.grantPermissions', { permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'] }).catch(() => {})
    const i = await p.run(() => [...document.querySelectorAll('.b')].findIndex((b) => /^Copy/.test(b.getAttribute('aria-label') ?? '')))
    await click('.b', i); await until(p, `document.querySelector('.b.copied svg')`, 'the tick')
    // Rows, folds and menu lines change when pressed.
    // Two days later there is something under Earlier.
    await p.run(() => { const was = Date.now; Date.now = () => was() + 2 * 864e5 }); await p.key('b', { ctrl: true }); await until(p, `!document.querySelector('.side-l')`, 'no sidebar'); await p.key('b', { ctrl: true }); await until(p, `document.querySelector('.nav.quiet')`, 'Earlier')
    await p.cdp('DOM.enable'); await p.cdp('CSS.enable'); const { root } = await p.cdp('DOM.getDocument', { depth: -1 })
    for (const sel of ['.nav.task', '.side-p', '.nav.quiet']) {
      const { nodeId } = await p.cdp('DOM.querySelector', { nodeId: root.nodeId, selector: sel }), bg = () => p.run(`getComputedStyle(document.querySelector(${str(sel)})).backgroundColor`)
      const was = await bg(); await p.cdp('CSS.forcePseudoState', { nodeId, forcedPseudoClasses: ['active'] }); await wait(250); const now = await bg(); await p.cdp('CSS.forcePseudoState', { nodeId, forcedPseudoClasses: [] })
      assert.notEqual(now, was, `${sel} reacts when pressed`)
    }
  })

  await part('slow changes', async () => {
    await open('?full&still'); await p.run(() => window.savrionDemo.slow(1500))
    // When the first grey line came, counted from the click.
    await p.run(() => { addEventListener('pointerdown', () => { const t = performance.now(), o = new MutationObserver(() => { if (document.querySelector('.ghost')) { window.ghost = performance.now() - t; o.disconnect() } }); o.observe(document.body, { subtree: true, childList: true }) }, { once: true, capture: true }) })
    await task('Fix double charge'); await there('.ghost'); const at = await p.run('window.ghost'); assert.ok(at > 280 && at < 600, `grey lines after 0.3 s, not at once: ${at}`)
    await there('.review .dl', 6000); await until(p, `!document.querySelector('.ghost')`, 'and then the real ones', 6000)
  })
})
