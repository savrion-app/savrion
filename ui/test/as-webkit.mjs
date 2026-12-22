// What the page does itself where a Mac or Linux differs from WebView2: a box that grows with its text, and the keys of a Mac on
// buttons and menus. In Edge, which is told that it can't do the first and that it is a Mac. The real WebKit: e2e/mac-linux-page.mjs.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const failed = [], BOX = '.box textarea'
await withEdge(async (p) => {
  const test = async (name, f) => { p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`FAIL ${name}: ${e.stack}`) } }
  const TEXTS = ['', 'One line', 'a\nb\nc', Array(10).fill('A line of text').join('\n'), 'A sentence that goes on and on, so that it needs more than one line of the box. '.repeat(9), Array(80).fill('More than fits').join('\n'), 'Short again']
  const open = async () => { await p.open('?full&still'); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts'); await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith('Upgrade to Vite 8'))`, 'the task'); await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Upgrade to Vite 8')).click()); await until(p, `document.querySelector('.title h1') && document.querySelector('${BOX}')`, 'the chat'); await wait(400); await p.run((s) => document.querySelector(s).focus(), BOX) }
  /// Types each text as a person does, and gives how high the box is every time.
  const heights = async () => { const all = []; for (const t of TEXTS) { await p.run((s) => document.querySelector(s).select(), BOX); if (t) await p.type(t); else await p.key('Backspace'); await wait(60); all.push(await p.run((s) => { const e = document.querySelector(s), r = e.getBoundingClientRect(); return [Math.round(r.height), Math.round(r.width)] }, BOX)) } return all }
  const chatAt = () => p.run(() => document.querySelector('[data-chat]')?.scrollTop)

  await p.size(1100, 800); await open(); const native = await heights()
  const places = () => p.run(() => [...document.querySelectorAll('.side, .side .nav, .title h1, .box, .box button')].filter((e) => e.checkVisibility()).map((e) => { const r = e.getBoundingClientRect(); return [r.y, r.height].map(Math.round).join() })), nativePlaces = await places()
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{ const had = CSS.supports.bind(CSS); CSS.supports = (...a) => (a[0] === 'field-sizing' ? false : had(...a)); addEventListener('DOMContentLoaded', () => { const s = document.createElement('style'); s.textContent = 'textarea { field-sizing: fixed !important }'; document.head.append(s) }) }` })
  await p.cdp('Emulation.setUserAgentOverride', { userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)', platform: 'MacIntel' })
  await test('a box grows and shrinks with its text, as high as where the browser does it', async () => {
    await open(); await until(p, `getComputedStyle(document.querySelector('${BOX}')).fieldSizing === 'fixed'`, 'a browser that can’t'); const own = await heights()
    assert.equal(new Set(native.map(([h]) => h)).size > 3, true, 'the texts have several heights')
    own.forEach(([h, w], i) => { assert.equal(w, native[i][1]); assert.ok(Math.abs(h - native[i][0]) <= 1, `“${TEXTS[i].slice(0, 20)}” is ${h} high, and ${native[i][0]} where the browser does it`) })
  })
  await test('a length is as large as where the browser takes a small size in %', async () => {
    // WebKit draws no size in % under 9 px, so there it has to be px.
    assert.equal(await p.run(() => document.documentElement.style.fontSize), '1px')
    assert.deepEqual(await places(), nativePlaces)
  })
  await test('the chat above it stays where it was', async () => {
    await p.run(() => { const c = document.querySelector('[data-chat]'); c.scrollTop = Math.round((c.scrollHeight - c.clientHeight) / 2) }); await wait(200); const at = await chatAt()
    for (const c of 'abcd') { await p.type(c); await wait(40) }
    assert.equal(await chatAt(), at)
  })
  await test('text that the page puts there counts too, and another width', async () => {
    const high = () => p.run((s) => document.querySelector(s).offsetHeight, BOX), small = await high()
    await p.run((s, t) => { const e = document.querySelector(s); e.value = t }, BOX, TEXTS[3]); const big = await high(); assert.ok(big > small + 80, `${small} became ${big}`)
    await p.run((s) => { document.querySelector(s).value = '' }, BOX); assert.equal(await high(), native[0][0])
    // Typed, because the page draws its own text again in another layout. A small window has no sidebar, so the box is wider there.
    await p.run((s) => document.querySelector(s).focus(), BOX); await p.type(TEXTS[4].slice(0, 240)); await wait(100); const narrow = await high(); await p.size(620, 800); await wait(400); const wide = await high(); assert.ok(wide < narrow && wide > native[0][0], `${narrow} became ${wide} in a wider box`)
    await p.size(1100, 800); await wait(400); assert.equal(await high(), narrow); await p.run((s) => document.querySelector(s).select(), BOX); await p.key('Backspace')
  })
  await test('a right click in a box is for the menu of WebKit, and only for that', async () => {
    const click = (s) => p.run((s) => { const e = document.querySelector(s), b = e.getBoundingClientRect(); return e.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: b.x + 9, clientY: b.y + 9, button: 2 })) }, s)
    assert.equal(await click(BOX), true, 'nobody stops it'); await wait(900); assert.equal(await p.run(() => document.querySelectorAll('.menu').length), 0, 'no second menu')
    assert.equal(await click('.md'), false, 'elsewhere the one of WebKit stays away')
  })
  await test('buttons and menus have the keys of a Mac', async () => {
    const wrong = () => p.run(() => [...document.querySelectorAll('.kbd, kbd, .mi-r, [title], [aria-label]')].flatMap((e) => [e.matches('.kbd, kbd, .mi-r') ? e.textContent : '', e.title ?? '', e.ariaLabel ?? '']).filter((t) => /\b(Ctrl(?! (`|Tab))|Alt|Explorer|Windows)\b/.test(t))) // Those two are Ctrl on a Mac as well.
    await open(); assert.deepEqual(await wrong(), [])
    await p.run(() => { const e = document.querySelector('.r-me, .bubble, .md'), r = document.createRange(); r.selectNodeContents(e); getSelection().removeAllRanges(); getSelection().addRange(r); const b = e.getBoundingClientRect(); e.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: b.x + 5, clientY: b.y + 5, button: 2 })) })
    await until(p, `document.querySelector('.menu .mi-r')`, 'the menu'); assert.deepEqual(await wrong(), []); assert.ok((await p.run(() => [...document.querySelectorAll('.menu .mi-r')].map((e) => e.textContent))).includes('Cmd C'))
    assert.ok((await p.run(() => [...document.querySelectorAll('.menu [aria-keyshortcuts]')].map((e) => e.getAttribute('aria-keyshortcuts')))).includes('Meta+C')); await p.key('Escape')
  })
})
if (failed.length) { console.log(`\n${failed.length} failed: ${failed.join(', ')}`); process.exit(1) }
