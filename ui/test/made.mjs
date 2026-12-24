// Pictures and files that an agent made: in the answer, under it, large, saved, copied and opened. And what you sent before, with Up and Down.
// node test/made.mjs, after npm run demo. SHOTS=<folder> also saves how each of them looks.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], failed = [], J = JSON.stringify
await withEdge(async (p) => {
  const there = (s, what = s) => until(p, `!!document.querySelector(${J(s)})`, what), text = (s) => p.run((s) => [...document.querySelectorAll(s)].map((e) => e.innerText.replace(/\s+/g, ' ').trim()), s)
  const mouse = async (s, button = 'left', n = 0) => {
    // The rows above are drawn and measured after the scroll, so where it stands is only known when that is over.
    let was = ''
    for (let i = 0; i < 40; i++) { const now = J(await p.run((s, n, first) => { const e = [...document.querySelectorAll(s)].at(n), y = () => e.getBoundingClientRect(), r = y(); if (first || r.top < 90 || r.bottom > innerHeight - 130) e.scrollIntoView({ block: 'center' }); const at = y(); return [at.x + at.width / 2, at.y + at.height / 2] }, s, n, !i)); if (now === was) break; was = now; await wait(90) }
    const xy = JSON.parse(was)
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x: xy[0], y: xy[1], button: type === 'mouseMoved' ? 'none' : button, clickCount: 1 })
    await wait(80)
  }
  const open = async (q, title) => {
    await p.open(q); await until(p, `document.documentElement.dataset.parts !== undefined && document.querySelector('.nav.task')`, 'the window')
    await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), title); await until(p, `document.querySelector('.dock .box textarea, .review')`, title)
    // Work that is ready opens in Review.
    await p.run(() => { if (document.querySelector('.review')) [...document.querySelectorAll('button')].find((b) => b.innerText.trim() === 'Chat')?.click() }); await there('.dock .box textarea'); await until(p, `document.querySelector('.title h1')?.innerText.startsWith(${J(title.slice(0, 12))})`, title); await wait(400)
  }
  const menu = (t) => p.run((t) => [...document.querySelectorAll('[role=menuitem]')].find((x) => x.innerText.trim() === t)?.click() ?? 'none', t)
  const shot = async (name) => { if (process.env.SHOTS) { await wait(250); writeFileSync(join(process.env.SHOTS, `${name}.png`), await p.shot()) } }
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1366, 860); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`FAIL ${name}\n${e.stack}`) } }
  const REPORT = 'Report about the tides'

  for (const theme of ['dark', 'light']) await test(`a picture stands in the answer, ${theme}`, async () => {
    await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' }); await open('?full&still&made', REPORT)
    await until(p, `[...document.querySelectorAll('.say-p img')].filter((i) => i.naturalWidth > 0).length === 2`, 'both pictures')
    // The one that is gone is still a picture until the disk has answered.
    await until(p, `document.querySelector('.say .pic-no')?.innerText.includes('last year')`, 'the one that is gone')
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.say-p')].map((b) => b.getAttribute('aria-label'))), ['Open High water in each month', 'Open From the sensor to the report'])
    // From the internet: a link, and nothing was asked of that site. Gone or outside: words, never an address.
    assert.equal(await p.run(() => document.querySelector('.say a[href]').href), 'https://example.com/tides.png'); assert.ok(await p.run(() => performance.getEntriesByType('resource').every((e) => !e.name.includes('example.com'))))
    assert.ok(await p.run(() => [...document.images].every((i) => !/private|server|share/.test(i.src))))
    // It never gets wider than the text, and black lines on nothing get a light ground in the dark only.
    assert.ok(await p.run(() => [...document.querySelectorAll('.say-p')].every((b) => b.offsetWidth <= b.closest('.md').offsetWidth)))
    await until(p, `document.querySelectorAll('.say-p')[1].classList.contains('ink-dark')`, 'the ground'); assert.equal(await p.run(() => getComputedStyle(document.querySelectorAll('.say-p')[1]).backgroundColor), theme === 'dark' ? 'rgb(244, 244, 245)' : 'rgba(0, 0, 0, 0)')
    await p.run(() => document.querySelector('.say-p').scrollIntoView({ block: 'start' })); await shot(`files-1-answer-${theme}`)
    // The keyboard opens it, the arrows go through the chat, and Esc gives you back your place.
    await p.run(() => document.querySelector('.say-p').focus()); await p.key('Enter'); await there('.pic img'); assert.match((await text('.pic header'))[0], /^tides\.png 1 of 2/)
    await p.key('ArrowRight'); await until(p, `/^plan\\.svg 2 of 2/.test(document.querySelector('.pic header')?.innerText.replace(/\\s+/g, ' '))`, 'the next picture'); await until(p, `document.querySelector('.pic img.ink-dark')`, 'the ground, large'); await shot(`files-3-viewer-drawing-${theme}`)
    await p.key('Escape'); await wait(100); assert.ok(await p.run(() => document.activeElement?.classList.contains('say-p')))
  })

  for (const theme of ['dark', 'light']) await test(`files to use stand under the answer, ${theme}`, async () => {
    await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' }); await open('?full&still&made', REPORT); await there('.made-in')
    // No code, no zip, and not the pictures that the answer shows already. They stay where they were made after a later answer.
    assert.deepEqual(await text('.made-in .made-b b'), ['Tides 2027.pdf', 'Tides 2027.xlsx', 'Intro.mp4']); assert.deepEqual(await text('.made-in .made-b small'), ['PDF', 'Excel sheet', 'Video']); assert.equal(await p.run(() => document.querySelectorAll('.made-in').length), 1)
    assert.ok(await p.run(() => { const m = document.querySelector('.made-in'), last = [...document.querySelectorAll('.say')].at(-1); return !!(m.compareDocumentPosition(last) & 4) }), 'under the answer that made them')
    await p.run(() => document.querySelector('.made-in').scrollIntoView({ block: 'center' })); await shot(`files-2-cards-${theme}`)
    await mouse('.made-in .made-f:nth-child(3) .b:not(.made-s)'); assert.equal((await p.run('window.edited')).at(-1).path, 'report/Intro.mp4'); assert.equal((await p.run('window.edited')).at(-1).own, true)
    await mouse('.made-in .made-s'); await until(p, `document.body.innerText.includes('Saved as Tides 2027.pdf')`, 'saved')
    await mouse('.made-in [aria-haspopup=menu]'); await there('[role=menu]'); assert.deepEqual(await text('[role=menuitem]'), ['Open', 'Show in folder', 'Save as', 'Undo this file']); await p.key('Escape')
    // The folder has the zip: named for what the button does.
    await open('?full&still&made', 'A price list'); await there('.made-in'); assert.deepEqual(await text('.made-in .made-b b'), ['Prices 2027.pdf'], 'also in a copy')
    await mouse('.made-in [aria-haspopup=menu]'); await there('[role=menu]'); assert.deepEqual(await text('[role=menuitem]'), ['Open', 'Show in folder', 'Save as'], 'a copy has its own Undo'); await p.key('Escape'); await shot(`files-2-cards-copy-${theme}`)
    await open('?full&still&made', 'Pictures of every'); await there('.made-in'); assert.deepEqual(await text('.made-in .made-b b'), ['January.png', 'February.png', 'March.png']); await shot(`files-2-cards-many-${theme}`)
    // Ten changed files or more: the names of the tabs beside it are still whole.
    await there('.panel .tabs'); assert.deepEqual(await p.run(() => [...document.querySelectorAll('.panel .tabs span')].filter((e) => e.scrollWidth > e.clientWidth).map((e) => e.innerText)), [], 'whole tab names')
    await mouse('.made-m'); assert.equal((await text('.made-in .made-b b')).length, 7, 'without what tools keep for themselves'); assert.equal((await text('.made-m'))[0], 'Show fewer')
    // Only code: no card at all.
    await open('?full&still&folder', 'Charge an order'); await wait(600); assert.equal(await p.run(() => document.querySelectorAll('.made-in').length), 0)
  })

  await test('pictures from tools and from the agent itself go with the others', async () => {
    await p.media({ 'prefers-color-scheme': 'dark', 'prefers-reduced-motion': 'reduce' }); await open('?full&still&made', 'Compare the pictures')
    await until(p, `[...document.querySelectorAll('.shots img')].filter((i) => i.naturalWidth > 0).length === 3`, 'the pictures')
    // The chart stands in the answer, so it has no card. What is only under the folded work has one.
    await until(p, `document.querySelectorAll('.made-in .made-b b').length === 2`, 'the cards'); assert.deepEqual(await text('.made-in .made-b b'), ['plan.svg', 'Tides 2027.pdf'])
    await mouse('.shots .pic-t', 'left', -1); await there('.pic img'); const names = [(await text('.pic header'))[0]]
    for (let i = 0; i < 3; i++) { await p.key('ArrowLeft'); names.unshift((await text('.pic header'))[0]) }
    assert.deepEqual(names.map((n) => n.replace(/ of.*/, '')), ['start-night.png 1', 'plan.svg 2', 'start-morning.png 3', 'tides.png 4']); await p.key('Escape'); await wait(80)
    await mouse('.shots .pic-t', 'right', -1); await there('[role=menu]'); assert.deepEqual((await text('[role=menuitem]')).slice(0, 2), ['Copy the picture', 'Save as']); await p.key('Escape'); await wait(80)
    // The window gets the address of the kept file, copies what is in it and saves the file itself.
    const png = Buffer.from(await p.run(() => { const c = document.createElement('canvas'); c.width = 64; c.height = 32; return c.toDataURL('image/png').split(',')[1] }), 'base64')
    p.on('Fetch.requestPaused', ({ requestId, request }) => void p.cdp('Fetch.fulfillRequest', { requestId, responseCode: 200, responseHeaders: [['Content-Type', 'image/png'], ['Access-Control-Allow-Origin', new URL(request.headers.Referer ?? 'http://none').origin]].map(([name, value]) => ({ name, value })), body: png.toString('base64') }))
    await p.cdp('Fetch.enable', { patterns: [{ urlPattern: 'http://pic.localhost/*' }] })
    try {
      await p.cdp('Browser.grantPermissions', { permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'] }); await open('?full&still&made&realpics', 'Compare the pictures')
      await until(p, `[...document.querySelectorAll('.shots img')].filter((i) => i.naturalWidth > 0).length === 3`, 'the pictures'); assert.equal(await p.run(() => [...document.querySelectorAll('.shots img')].at(-1).src), 'http://pic.localhost/files/01tidespng/tides.png')
      await mouse('.shots .pic-t', 'left', -1); await there('.pic img'); await mouse('.pic header .b'); await until(p, `document.querySelector('.pic header .b').innerText === 'Copied'`, 'the tick')
      assert.deepEqual(await p.run(async () => { const b = await createImageBitmap(await (await navigator.clipboard.read())[0].getType('image/png')); return [b.width, b.height] }), [64, 32])
      await mouse('.pic header .b', 'left', 1); await until(p, `window.savedPictures?.length === 1`, 'saved'); assert.match((await p.run('window.savedPictures'))[0], /files\/01tidespng\/tides\.png/)
    } finally { await p.cdp('Fetch.disable'); p.on('Fetch.requestPaused') }
  })

  for (const theme of ['dark', 'light']) await test(`a picture can be copied and saved, ${theme}`, async () => {
    // What the window sends back, in the browser that also draws the real one: the same address, type and rules (main.rs).
    const evil = [], png = Buffer.from(await (async () => { await p.open('?full&still'); return p.run(() => { const c = document.createElement('canvas'); c.width = 64; c.height = 32; c.getContext('2d').fillStyle = '#2F72E0'; c.getContext('2d').fillRect(0, 0, 64, 32); return c.toDataURL('image/png').split(',')[1] }) })(), 'base64')
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="300" height="100" viewBox="0 0 300 100"><script>new Image().src='http://evil.example/script'</script><image href="http://evil.example/image.png" width="9" height="9"/><style>@import url(http://evil.example/style.css);</style><rect width="300" height="100" fill="#fff" onload="new Image().src='http://evil.example/onload'"/><text x="20" y="60" font-size="30">Safe</text></svg>`
    p.on('Fetch.requestPaused', ({ requestId, request }) => {
      const at = new URL(request.url), is = at.pathname.endsWith('.svg') ? 'image/svg+xml' : 'image/png', body = at.host !== 'pic.localhost' ? (evil.push(request.url), null) : at.pathname.endsWith('tides.png') ? png : at.pathname.endsWith('plan.svg') ? Buffer.from(svg) : null
      void p.cdp('Fetch.fulfillRequest', { requestId, responseCode: body ? 200 : 404, responseHeaders: [['Content-Type', is], ['X-Content-Type-Options', 'nosniff'], ['Cache-Control', 'no-store'], ['Access-Control-Allow-Origin', new URL(request.headers.Referer ?? 'http://none').origin], ...(is.includes('svg') ? [['Content-Security-Policy', "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; sandbox"]] : [])].map(([name, value]) => ({ name, value })), body: (body ?? Buffer.from('')).toString('base64') })
    })
    await p.cdp('Fetch.enable', { patterns: [{ urlPattern: 'http://pic.localhost/*' }, { urlPattern: '*evil.example*' }] })
    try {
      await p.cdp('Browser.grantPermissions', { permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'] })
      await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' }); await open('?full&still&made&realpics', REPORT); await until(p, `[...document.querySelectorAll('.say-p img')].filter((i) => i.naturalWidth > 0).length === 2`, 'both pictures')
      assert.match(await p.run(() => document.querySelector('.say-p img').src), /^http:\/\/pic\.localhost\/copies\/\w+\/report\/tides\.png\?/)
      const has = () => p.run(async () => { const [i] = await navigator.clipboard.read(), b = await createImageBitmap(await i.getType('image/png')); return [i.types.join(), b.width, b.height] })
      await mouse('.say-p'); await there('.pic img'); assert.deepEqual((await text('.pic header .b')).slice(0, 2), ['Copy', 'Save as']); await shot(`files-3-viewer-${theme}`)
      await mouse('.pic header .b'); await until(p, `document.querySelector('.pic header .b').innerText === 'Copied'`, 'the tick'); assert.deepEqual(await has(), ['image/png', 64, 32])
      await mouse('.pic header .b', 'left', 1); await until(p, `window.savedPictures?.length === 1`, 'saved'); assert.match((await p.run('window.savedPictures'))[0], /report\/tides\.png/)
      // A drawing is copied large enough to use, with Ctrl C. Nothing in it ran, and nothing was fetched.
      await p.key('ArrowRight'); await until(p, `document.querySelector('.pic img')?.src.includes('plan.svg')`, 'the drawing'); await wait(200); await p.key('c', { ctrl: true }); await until(p, `document.querySelector('.pic header .b').innerText === 'Copied'`, 'the tick'); const [, w, h] = await has(); assert.ok(w === 1024 && Math.abs(h - 341) < 2, `${w} by ${h}`)
      // The right click, on the large one above everything else, and on the one in the answer.
      await mouse('.pic img', 'right'); await there('[role=menu]'); assert.deepEqual(await text('[role=menuitem]'), ['Copy the picture', 'Save as'])
      assert.ok(await p.run(() => { const r = document.querySelector('[role=menu]').getBoundingClientRect(); return !!document.elementFromPoint(r.x + 30, r.y + 18).closest('[role=menu]') }), 'the menu lies on top'); await shot(`files-3-menu-viewer-${theme}`)
      await p.key('Escape'); await wait(80); assert.ok(await p.run(() => !!document.querySelector('.pic')), 'Esc closes only the menu')
      await mouse('.pic img', 'right'); await there('[role=menu]'); await mouse('[role=menuitem]', 'left', 1); await until(p, `window.savedPictures?.length === 2`, 'saved from the menu of the large one'); assert.ok(await p.run(() => !!document.querySelector('.pic')), 'a choice in the menu leaves the picture open'); await p.key('Escape'); await wait(80)
      await mouse('.say-p', 'right'); await there('[role=menu]'); assert.deepEqual((await text('[role=menuitem]')).slice(0, 2), ['Copy the picture', 'Save as']); await shot(`files-3-menu-${theme}`)
      await menu('Save as'); await until(p, `window.savedPictures?.length === 3`, 'saved from the menu'); await until(p, `document.body.innerText.includes('Saved as Tides.png')`, 'it says so')
      assert.deepEqual(evil, [], 'nothing in a drawing reaches the internet')
    } finally { await p.cdp('Fetch.disable'); p.on('Fetch.requestPaused') }
  })

  for (const theme of ['dark', 'light']) await test(`a drawing shows as a picture, ${theme}`, async () => {
    await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' }); await open('?full&still&made', REPORT)
    await there('.panel'); await p.run(() => [...document.querySelectorAll('.panel [role=tab], .panel button')].find((b) => b.innerText.trim().startsWith('Files')).click()); await there('.ft-r .tr')
    await until(p, `[...document.querySelectorAll('.tr')].some((r) => r.innerText.includes('plan.svg'))`, 'the file'); await p.run(() => [...document.querySelectorAll('.tr')].find((r) => r.innerText.includes('plan.svg')).click())
    await until(p, `document.querySelector('.fp-pic img')?.naturalWidth > 0`, 'as a picture'); await shot(`files-4-drawing-${theme}`)
    await p.run(() => document.querySelector('[aria-label="Show the text itself"]').click()); await until(p, `!document.querySelector('.fp-pic')`, 'the text'); await p.run(() => document.querySelector('[aria-label="Show as a picture"]').click()); await there('.fp-pic img')
  })

  await test('Up and Down go through what you sent, and a draft stays', async () => {
    await p.media({ 'prefers-reduced-motion': 'reduce' }); await open('?full&still&made', REPORT)
    const box = () => p.run(() => document.querySelector('.dock textarea').value), at = (n) => p.run((n) => document.querySelector('.dock textarea').setSelectionRange(n, n), n)
    await p.run(() => document.querySelector('.dock textarea').focus())
    await p.key('ArrowDown'); assert.equal(await box(), ''); await p.key('ArrowUp'); assert.equal(await box(), 'Round the numbers too.'); await p.key('ArrowUp'); assert.match(await box(), /^Make a report about the tides/)
    await p.key('ArrowUp'); assert.match(await box(), /^Make a report/, 'the first one stays'); await at(999); await p.key('ArrowDown'); assert.equal(await box(), 'Round the numbers too.'); await p.key('ArrowDown'); assert.equal(await box(), '', 'back to the empty box')
    // Once you change it, it's yours: the arrows only move the cursor, and nothing takes its place.
    await p.key('ArrowUp'); await p.type(' And the date.'); await p.key('ArrowUp'); await p.key('ArrowUp'); await p.key('ArrowDown'); assert.equal(await box(), 'Round the numbers too. And the date.')
    await p.run(() => { const e = document.querySelector('.dock textarea'); e.select(); document.execCommand('delete') }); await p.type('My own words'); await p.key('ArrowUp'); await p.key('ArrowDown'); assert.equal(await box(), 'My own words')
    await p.run(() => { const e = document.querySelector('.dock textarea'); e.select(); document.execCommand('delete') })
    // Files that wait in the box stay too, and the cursor inside an older message only moves.
    await p.run(() => window.dropFiles(['C:\\Users\\sam\\Music\\Theme.mp3', 'C:\\Users\\sam\\logo.svg', 'C:\\Users\\sam\\notes.txt'])); await until(p, `document.querySelectorAll('.dock .chip').length === 3`, 'the files'); await p.key('ArrowUp'); assert.equal(await box(), 'Round the numbers too.'); assert.equal(await p.run(() => document.querySelectorAll('.dock .chip').length), 3)
    await at(5); await p.key('ArrowUp'); assert.equal(await box(), 'Round the numbers too.'); await at(999); await p.key('ArrowDown'); assert.equal(await box(), ''); assert.equal(await p.run(() => document.querySelectorAll('.dock .chip').length), 3)
  })
  for (const theme of ['dark', 'light']) await test(`a file says when only its name reaches the agent, ${theme}`, async () => {
    await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' }); await open('?full&still&made', REPORT)
    await p.run(() => window.dropFiles(['C:\\Users\\sam\\Music\\Theme.mp3', 'C:\\Users\\sam\\logo.svg', 'C:\\Users\\sam\\notes.txt'])); await until(p, `document.querySelectorAll('.dock .chip-l p').length === 2`, 'the lines')
    assert.deepEqual(await text('.dock .chip-l p'), ['Theme.mp3 The agent gets its name and place, not what is in it.', 'logo.svg The agent reads it as text, not as a picture.']); await shot(`files-7-chips-${theme}`)
    await p.run(() => document.querySelector('.dock textarea').focus()); await p.type('Use this'); await p.key('Enter'); await until(p, `[...document.querySelectorAll('.bubble')].some((b) => b.innerText.includes('Use this'))`, 'it goes at once')
  })
})
if (failed.length) { console.log(`${failed.length} failed`); process.exitCode = 1 } else console.log('Pictures and files are right')
