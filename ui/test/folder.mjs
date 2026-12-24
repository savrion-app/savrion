// Work in your own folder, and chats without one, with the real keys of Edge. Pictures too: SHOTS=<folder> node test/folder.mjs
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, shots = process.env.SHOTS, only = process.argv[2], failed = []
await withEdge(async (p) => {
  const has = (t) => `document.body.innerText.includes(${str(t)})`, sees = (t, ms) => until(p, has(t), t, ms), not = (t) => until(p, `!${has(t)}`, `no ${t}`), there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms)
  const shot = async (name) => { if (shots) { await wait(450); writeFileSync(join(shots, name + '.png'), Buffer.from((await p.cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64')) } }
  const one = (sel, t) => `[...document.querySelectorAll(${str(sel)})].filter((b) => b.checkVisibility()).find((b) => (b.innerText.trim() || b.getAttribute('aria-label') || '').startsWith(${str(t)}))`
  const press = async (sel, t) => { await until(p, one(sel, t), `${sel} ${t}`); await p.run(`${one(sel, t)}.click()`); await wait(120) }
  const text = (s = 'body') => p.run(`document.querySelector(${str(s)})?.innerText ?? ''`)
  const open = async (q, t) => { await p.open(q); await wait(300); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }); if (t) { await press('.nav.task', t); await there('.chat .box') } }
  const asked = () => p.run(`(window.said ??= []).splice(0)`), cmds = async (c) => (await asked()).filter((r) => r.cmd === c).map((r) => r.args)
  const heads = () => p.run(`[...document.querySelectorAll('.side-l .side-p')].map((x) => x.innerText.trim())`)
  const part = async (name, f) => { if (only && only !== name) return; await p.size(1440, 900); p.errors.length = 0
    // All parts are tried, so one run says everything that is wrong.
    try { await f(); assert.deepEqual(p.errors, []); console.log(`ok   ${name}`) } catch (e) {
      failed.push(name); const at = /folder\.mjs:(\d+)/.exec(e.stack?.split('\n').slice(1).filter((l) => !/open|press/.test(l)).join('\n') ?? '')?.[1]
      console.log(`NOT  ${name}, line ${at}: ${e.message.slice(0, 300)}\n     errors: ${p.errors.join(' | ').slice(0, 400)}\n     page: ${(await text().catch(() => '')).replace(/\s+/g, ' ').slice(0, 500)}`); await shot(`NOT-${name}`).catch(() => {})
    } }

  await part('first', async () => {
    // Opening the app, typing and Enter. Nothing to choose, nothing to click.
    await open('?empty&speed=8'); await sees('What do you want to work on?'); assert.equal(await p.run(`document.activeElement.tagName`), 'TEXTAREA', 'the box has the keyboard'); assert.match(await text('.box-u'), /No folder/)
    await p.type('Is it fine to round per line?'); await p.key('Enter'); await sees('Short answer: yes')
    const [s] = await cmds('task.start'); assert.equal(s.project, ''); assert.equal(s.works, 'alone')
    assert.deepEqual(await heads(), ['Chats']); assert.ok(!/needs you|Read the changes|second opinion|Merge|ready/i.test(await text('.chat')))
    // The rest of the app works without a project as well.
    await press('.side .nav', 'Overview'); await sees('Nothing needs you'); await sees('Done')
    await p.key('k', { ctrl: true }); await there('.find-h input'); await p.type('round'); await sees('Chats, answered'); await p.key('Escape')
    await p.key('n', { ctrl: true }); await there('.start .box'); assert.match(await text('.box-u'), /No folder/)
  })

  await part('start', async () => {
    await open('?full&speed=8'); await press('.side .nav', 'New task'); await there('.start .box'); assert.match(await text('.box-u'), /No folder/); assert.ok(!(await p.run(`!!document.querySelector('.where')`)), 'nothing about copies without a folder')
    await p.run(`document.querySelector('[aria-label^="Folder:"]').click()`); await there('.menu.projects'); assert.equal(await p.run(`document.querySelector('.menu [aria-checked=true]').innerText.split('\\n')[0]`), 'No folder'); await press('.menu .mi', 'tidepool')
    assert.match(await text('.where'), /In the folder itself/); assert.equal(await p.run(`document.activeElement.tagName`), 'TEXTAREA', 'you can go on typing')
    await press('.where .pick', 'In the folder'); await press('.menu .mi', 'In its own copy'); await sees('then merge them')
    await p.type('Fix it'); await p.key('Enter'); await there('.chat .box:not(.waits)'); const [s] = await cmds('task.start'); assert.equal(s.works, 'copy')
    // The last choice of this project, and the last folder.
    await p.key('n', { ctrl: true }); await there('.start .box'); assert.match(await text('.box-u'), /tidepool/); assert.match(await text('.where'), /In its own copy/)
    await press('.where .pick', 'In its own'); await press('.menu .mi', 'In the folder itself'); await p.run(`dropFolder('C:\\\\Projects\\\\pool-site')`); await until(p, `document.querySelector('.box-u').innerText.includes('pool-site')`, 'a dropped folder is chosen')
    assert.ok(!(await p.run(`!!document.querySelector('.box .chip')`)), 'and isn’t added as a file')
  })

  await part('done', async () => {
    await open('?full&folder&speed=8', 'Charge an order')
    assert.ok(!(await p.run(`[...document.querySelectorAll('.b')].some((b) => b.offsetParent && /^(Read the changes|Merge)/.test(b.innerText))`)), 'no Read the changes and no Merge'); await sees('2 files changed')
    assert.ok(await p.run(`!document.querySelector('.nav.task.you[title^="Charge"]')`)); assert.ok(!(await p.run(`[...document.querySelectorAll('.nav.task.you')].some((b) => /Use cents|newsletter|round per/i.test(b.title))`)), 'none of them asks for you')
    // Only this message, and one of its files can't go back, so there is one question.
    await asked(); await press('.done-l .b', 'Undo'); await sees('1 file can’t be put back'); await sees('Git leaves this file out'); await shot('undo-left')
    let u = await cmds('task.undo'); assert.equal(u.length, 1); assert.equal(u[0].look, true); await press('.dialog .b', 'Undo the other'); await sees('0042_pay_key.sql is as before'); await sees('Put back 1 file, and left 1')
    u = await cmds('task.undo'); assert.equal(u[0].look, false)
    await press('.toast .b', 'Undo'); await sees('The changes are back'); await until(p, `[...document.querySelectorAll('.panel .file-h')].length === 5`, 'all five again')
    // One file, without a question, and taken back in the chat.
    await p.run(`document.querySelector('.file-u[aria-label="Undo keys.ts"]').click()`); await sees('keys.ts is as before'); assert.equal(await p.run(`document.querySelectorAll('.dialog').length`), 0)
    await press('.info .b', 'Bring it back'); await until(p, `[...document.querySelectorAll('.panel .file-h')].length === 5`, 'back')
    await until(p, `[...document.querySelectorAll('.info')].some((x) => /Brought back 1 file/.test(x.innerText)) && ![...document.querySelectorAll('.info .b')].some((x) => x.innerText.startsWith('Bring '))`, 'it says they came back')
    await sees('Also changed by'); await sees('Undo can’t put this back'); await sees('so it can also be your own change')
    await press('.file-w button', 'Use cents'); await until(p, `document.querySelector('.title h1').innerText.startsWith('Use cents')`, 'the other task'); await press('.nav.task', 'Charge an order'); await there('.panel .bar')
    await press('.panel .bar .b', 'Undo everything'); await sees('can’t be put back'); await p.key('Escape'); await not('can’t be put back.')
    // A pull request from the folder starts with the same page as one from a copy.
    await shot('pull-b'); await press('.panel .bar .b', 'Pull request'); await there('.gh-step'); await sees('opens after the push'); await shot('pull'); await press('.bar .b', 'Back to the chat'); await there('.panel .bar')
  })

  await part('commit', async () => {
    await open('?full&folder&speed=8', 'Charge an order'); await press('.done-l .b', 'Commit'); await there('.commit textarea'); await wait(150); await shot('commit')
    assert.match(await p.run(`document.querySelector('.commit textarea').value`), /^Charge an order only once/); await sees('1 file stays out'); await p.run(`document.querySelectorAll('.com-l input')[2].click()`); await sees('Commit 3 files')
    await p.run(`document.querySelector('.commit textarea').focus()`); await p.key('Enter', { ctrl: true }); await sees('Committed 3 files on main'); const [c] = await cmds('task.commit'); assert.equal(c.leave.length, 1); assert.ok(c.seen)
    assert.ok(!(await p.run(`!!${one('.done-l .b', 'Commit')}`)), 'it isn’t offered again')
    // Git doesn't know who you are: two empty fields, only for this project unless you say so, and then it commits by itself.
    // The agent writes a text after a click, and yours comes back.
    await open('?full&folder&speed=8', 'Charge an order'); await press('.done-l .b', 'Commit'); await there('.commit textarea'); await wait(150); await sees('uses its plan')
    const mine = await p.run(`document.querySelector('.commit textarea').value`); await press('.com-g .b', 'Write it for me'); await until(p, `document.querySelector('.commit textarea').value.startsWith('Charge each order once')`, 'the text of the agent')
    await press('.com-g .b', 'Put my text back'); assert.equal(await p.run(`document.querySelector('.commit textarea').value`), mine); await p.key('Escape')
    await open('?full&folder&speed=8&noname', 'Charge an order'); await press('.done-l .b', 'Commit'); await there('.commit textarea'); await wait(150); await p.key('Enter', { ctrl: true }); await there('.com-w')
    assert.deepEqual(await p.run(`[...document.querySelectorAll('.com-i')].map((x) => x.value)`), ['', '']); assert.equal(await p.run(`document.querySelector('.com-a input').checked`), false); await until(p, `document.activeElement?.classList.contains('com-i')`, 'the name first'); await wait(450)
    await p.type('Sam de Vries'); await p.key('Enter'); await until(p, `document.activeElement?.type === 'email'`, 'then the address'); assert.equal((await cmds('git.name')).length, 0)
    await p.type('sam'); await p.key('Enter'); await sees('isn’t a whole email address'); await wait(450); await shot('who'); assert.ok(await p.run(`(() => { const d = document.querySelector('.commit'), [a, b] = document.querySelectorAll('.com-i'); return d.scrollWidth <= d.clientWidth && b.getBoundingClientRect().top > a.getBoundingClientRect().bottom })()`), 'the fields are under each other, inside the window'); await p.type('@example.com'); await p.key('Enter'); await sees('Committed 4 files on main')
    const called = await cmds('git.name'); assert.deepEqual({ ...called.at(-1), project: 0 }, { project: 0, name: 'Sam de Vries', email: 'sam@example.com', all: false })
    // A folder without Git has nothing to commit to, and says nothing about it.
    await open('?full&folder&nogit', 'Charge an order'); await sees('2 files changed'); assert.ok(!(await p.run(`!!${one('.b', 'Commit')}`)))
  })

  await part('chat', async () => {
    await open('?full&folder&speed=8', 'Autumn newsletter'); assert.ok((await heads()).includes('Chats')); await there('.made-in .made-f'); assert.equal(await p.run(`document.querySelectorAll('.made-in .made-f').length`), 3); assert.match(await text('.panel [data-tab=changes]'), /Made/)
    await press('.made-in .b', 'Open'); assert.deepEqual(await p.run(`window.edited.at(-1).path`), 'Newsletter autumn.docx'); await press('.made-in .b', 'Save as'); await sees('Saved as Newsletter autumn.docx'); assert.match((await p.run(`window.saved.at(-1)`)).to, /Desktop/)
    await p.run(`document.querySelector('.made-in .b[aria-label^="More for"]').click()`); await press('.menu .mi', 'Show in folder'); assert.equal(await p.run(`window.shown.at(-1).path`), 'Newsletter autumn.docx')
    // A web page opens as a page. Its code is the second choice.
    await press('.panel .made-b', 'Newsletter preview'); let ed = await p.run(`window.edited.at(-1)`); assert.equal(ed.path, 'Newsletter preview.html'); assert.equal(ed.own, true); assert.match(await text('.panel [role=tab][aria-selected=true]'), /Made/)
    await p.run(`document.querySelector('.panel .b[aria-label="More for Newsletter preview.html"]').click()`); await press('.menu .mi', 'Look at the code'); await until(p, `/Files/.test(document.querySelector('.panel [role=tab][aria-selected=true]')?.innerText ?? '')`, 'the code next to the chat'); await sees('Autumn at the pool'); await press('.panel [role=tab]', 'Made')
    // A folder for this chat: from its title, with its files.
    await press('.title .place .b', 'Add a folder'); await there('.menu.projects'); await shot('give-folder'); await press('.menu .mi', 'docs-site'); await sees('This chat now works in docs-site'); const [pl] = await cmds('task.place'); assert.equal(pl.works, 'folder'); assert.equal(pl.bring, true)
    await sees('came along'); await press('.info button', 'Works in docs-site'); await sees('already has a file with this name'); await shot('placed')
    assert.ok(!(await p.run(`document.querySelector('.side-l [data-key=":chats"] ~ *') && [...document.querySelectorAll('.side-l [data-line]')].some((x, i, l) => x.innerText.startsWith('Chats') && l[i + 1]?.innerText.startsWith('Autumn'))`)))
    // And taken away again.
    await press('.title .place-b', 'docs-site'); await press('.menu .mi', 'Take the folder away'); await sees('This chat has no folder anymore'); await there('.title .place .b')
    // Dropped on the chat.
    await p.run(`dropFolder('C:\\\\Projects\\\\letters')`); await sees('This chat now works in letters')
  })

  await part('own', async () => {
    // What Savrion has no copy of, what can be your own change, a file outside the folder and a folder with too many to list.
    await open('?full&folder&own&speed=8', 'Sort the pictures'); await sees('Keeping a copy of your files first, 1,200 of 2,500'); await shot('keeping')
    await press('.nav.task', 'Make the pages'); await sees('Savrion has no copy of 3 files, so changes in them can’t be undone'); await press('.info button', 'Savrion has no copy'); await sees('And 1 more'); await sees('It changed while a command ran'); await sees('cache/'); await shot('own')
    assert.equal(await p.run(`document.querySelectorAll('.chat .work').length`), 1, 'one piece of work'); assert.ok(!(await p.run(`!!document.querySelector('.file-u[aria-label="Undo cache/"]')`)), 'a folder is not one file')
    await asked(); await press('.panel .bar .b', 'Undo everything'); await sees('1 folder can’t be put back'); await sees('If you saved one of them yourself'); await shot('own-undo'); await p.run(`[...document.querySelectorAll('.dialog .com-l label')].find((x) => x.innerText.includes('prices.html')).click()`); await wait(100); await press('.dialog .b', 'Undo the other 2'); await sees('2 files are as before')
    const u = (await cmds('task.undo')).at(-1); assert.ok(!u.look && u.files.length === 3 && !u.files.includes('site/prices.html')); await sees('Put back 2 files, and left 1')
    // Nothing that stays behind, only a file that can be yours. Leaving all of it out is no Undo.
    await press('.nav.task', 'Round the totals'); await there('.done-l'); await press('.panel .bar .b', 'Undo everything'); await sees('Undo 2 files?'); await sees('If you saved it yourself'); await shot('own-ask'); await asked(); await p.key('Enter'); await sees('2 files are as before'); assert.equal((await cmds('task.undo'))[0].files, null)
    // One file from the list has the words under its name, so there is no question.
    await press('.info .b', 'Bring them back'); await sees('The changes are back'); await there('.file-u[aria-label="Undo total.ts"]'); await p.run(`document.querySelector('.file-u[aria-label="Undo total.ts"]').click()`); await sees('total.ts is as before'); await p.settled(); assert.equal(await p.run(`document.querySelectorAll('.dialog').length`), 0)
  })
  await part('keys', async () => {
    // With the keyboard alone: choose a folder, then where it works.
    await open('?full&speed=8'); await p.key('n', { ctrl: true }); await there('.start .box'); await until(p, `document.activeElement.tagName === 'TEXTAREA'`, 'the box has the keyboard'); await wait(200); await p.run(`document.querySelector('.start [aria-label^="Folder:"]').focus()`); await p.key('Enter'); await there('.menu.projects'); await p.key('ArrowDown'); await p.key('Enter'); await until(p, `!document.querySelector('.box-u').innerText.includes('No folder')`, 'a folder')
    await wait(100); await p.type('Why is it slow?'); await p.key('Enter'); await there('.chat .box:not(.waits)'); await p.key('n', { ctrl: true }); await there('.start .box')
    // Two fast presses on Undo are one Undo.
    await open('?full&folder&speed=8', 'Use cents')
    // The composer can be ready before the separately loaded row with Undo.
    const undo = one('.done-l .b', 'Undo')
    await until(p, undo, 'the visible Undo button')
    await asked(); await p.run(`(() => { const b = ${undo}; b.click(); b.click() })()`); await sees('as before'); assert.equal((await cmds('task.undo')).filter((x) => !x.look).length, 1)
  })

  await part('earlier', async () => {
    // Finished and looked at: on another day it goes to Earlier by itself. Something new, or what needs you, stays.
    await open('?full&folder&speed=8', 'Use cents'); await press('.nav.task', 'Is it fine'); await wait(200)
    const list = () => p.run(`[...document.querySelectorAll('.side-l .nav.task, .side-l .side-p, .side-l .nav.quiet')].map((b) => b.title && b.classList.contains('task') ? b.title : b.innerText.split('\\n')[0].trim())`)
    assert.ok(!(await list()).includes('Earlier'), 'today nothing goes'); await p.run(() => { const was = Date.now; Date.now = () => was() + 2 * 864e5 }); await press('.nav.task', 'Keys for old'); await until(p, `document.querySelector('.side-l .nav.quiet')`, 'Earlier')
    let l = await list(); assert.ok(!l.includes('Use cents everywhere') && !l.includes('Is it fine to round per line?'), l.join()); assert.ok(l.includes('Keys for old orders') && l.includes('Fix double charge on retry') && l.includes('Upgrade to Vite 8') && l.includes('Rewrite the hosting guide'), l.join()); await shot('earlier')
    await press('.side-l .nav.quiet', 'Earlier'); await press('.nav.task', 'Use cents'); await wait(200); l = await list(); assert.ok(l.indexOf('Use cents everywhere') > l.indexOf('Earlier'), 'looking doesn’t move it')
    await p.run(`document.querySelector('.box textarea').focus()`); await p.type('And in the mails'); await p.key('Enter'); await until(p, `[...document.querySelectorAll('.side-l .nav.task, .side-l .side-p')].findIndex((b) => b.title === 'Use cents everywhere') === [...document.querySelectorAll('.side-l .nav.task, .side-l .side-p')].findIndex((b) => b.innerText.startsWith('tidepool')) + 1`, 'on top of its project')
  })

  await part('together', async () => {
    // A second task in a folder where one works: one line, and Enter simply goes on.
    let begun = false; const start = async () => { if (begun) await until(p, `!document.querySelector('.start')`, 'the last one began'); begun = true; await p.key('n', { ctrl: true }); await there('.start .box'); await wait(150); if (!/tidepool/.test(await text('.box-u'))) { await p.run(`document.querySelector('.start [aria-label^="Folder:"]').click()`); await press('.menu.projects .mi', 'tidepool') } }
    await open('?full&speed=1'); await start(); assert.ok(!(await p.run(`!!document.querySelector('.where-o')`)), 'a task in its own copy is no reason'); await p.type('Fix the double charge'); await p.key('Enter'); await there('.chat .box:not(.waits)')
    await start(); await sees('works here too'); await shot('together'); await p.type('Second'); await press('.where-o .b', 'Use its own copy'); assert.equal(await p.run(`document.activeElement.value`), 'Second', 'you can go on typing'); assert.match(await text('.where'), /In its own copy/); await asked(); await p.key('Enter'); await there('.chat .box:not(.waits)'); assert.equal((await cmds('task.start'))[0].works, 'copy')
    await start(); assert.match(await text('.where'), /In the folder itself/, 'only that one task'); await p.type('Third'); await p.key('Enter'); await there('.chat .box:not(.waits)'); assert.equal((await cmds('task.start'))[0].works, 'folder')
    // Once it runs there's one line above the box. Its own copy is a short stop, and then it goes on by itself.
    await start(); await p.type('Fourth one here'); await p.key('Enter'); await there('.chat .beside'); await sees('works in this folder too'); await shot('beside'); await asked(); await press('.beside .b', 'Use its own copy'); await sees('now has its own copy'); await until(p, `!document.querySelector('.beside')`, 'the line is gone')
    const went = (await asked()).map((r) => r.cmd).filter((c) => /^task\.(stop|place|continue)$/.test(c)); assert.deepEqual(went, ['task.stop', 'task.place', 'task.continue']); await there('.busy'); await shot('beside-copy')
    // Not signed in: the card says it, and nothing lies over the choice at the bottom.
    await open('?empty&signedout&still'); await there('.start .box .perm'); await p.run(`document.querySelector('.start .box textarea').focus()`); await p.type('make me a page'); await p.key('Enter'); await sees('Your message goes once you’re signed in'); await wait(600); await shot('signed-out'); assert.ok(!(await p.run(`!!document.querySelector('.toast')`)), 'no message over the page')
    await p.run(`window.dispatchEvent(new Event('focus'))`); await wait(200)
    assert.equal(await text('.chat .r-me .bubble'), 'make me a page'); assert.deepEqual(await cmds('task.start'), [], 'it waits, and nothing went')
    await press('.fr-e button', 'Edit message'); await there('.fr-ed textarea'); assert.equal(await p.run(`document.querySelector('.fr-ed textarea').value`), 'make me a page', 'you can still change it')
  })

  for (const [w, h] of [[1000, 700], [480, 640]]) await part(`small ${w}`, async () => {
    await open('?full&folder', null); await p.size(w, h); await wait(200); if (w < 800) { await p.run(`document.querySelector('.show-side').click()`); await wait(250) } await press('.nav.task', 'Autumn'); await there('.made-in'); await shot(`chat-${w}`); assert.ok(await p.run(`document.documentElement.scrollWidth <= innerWidth`))
    if (w < 800) { await p.run(`document.querySelector('.show-side').click()`); await wait(250) } await press('.nav.task', 'Charge'); await there('.done-l'); await shot(`done-${w}`)
  })
})
if (failed.length) { console.log(`Not good: ${failed.join(', ')}`); process.exit(1) }
console.log('folder: all good')
