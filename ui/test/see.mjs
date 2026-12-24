// Every kind of file beside the chat. One part: node test/see.mjs zoom. SHOTS=<folder> keeps pictures.
import assert from 'node:assert/strict'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:net'
import { join } from 'node:path'
import { late, till, until, wait, withEdge } from './edge.mjs'
import { DOCUMENTS, fromHere, makePdf } from './see-files.mjs'

const only = process.argv[2], SHOTS = process.env.SHOTS; if (SHOTS) mkdirSync(SHOTS, { recursive: true })
// Where a document from outside would like to go. Whoever knocks is counted, also when it isn't let in.
const knocks = []; const away = createServer((c) => { knocks.push(1); c.destroy() }); await new Promise((r) => away.listen(0, '127.0.0.1', r)); const OUT = `https://127.0.0.1:${away.address().port}`
let version = ''
const PAGES = {
  'report.html': `<!doctype html><html lang=en><meta charset=utf-8><title>Report</title><link rel=stylesheet href=style.css><link rel=stylesheet href="${OUT}/far.css"><body><h1>Tides of 2027</h1><p id=o>The page as it is, café.</p><img src=dot.svg width=60 height=60 id=near><img src="${OUT}/a.png" onerror="document.title='ran'">
<p><a id=out href="https://example.org/tides?x=1">The source</a> <a id=low href="#end">Down</a> <a id=more href="more.html">More</a></p><div style="height:1600px"></div><p id=end>The end</p>
<script>o.textContent = 'It ran'; const tries = {}; const t = (n, f) => { try { f(); tries[n] = 'did' } catch (e) { tries[n] = e.name } }
t('parent', () => parent.document.title); t('top', () => { top.location = '${OUT}/top' }); t('store', () => localStorage.setItem('a', '1')); t('open', () => { tries.window = String(open('${OUT}/open')) })
t('socket', () => new WebSocket('${OUT}'.replace('https', 'wss'))); t('beacon', () => navigator.sendBeacon('${OUT}/beacon', 'x')); fetch('${OUT}/fetch').catch(() => { tries.fetch = 'no' }); new Image().src = '${OUT}/b.png'; tries.commands = String(typeof window.__TAURI_INTERNALS__); document.body.dataset.tries = JSON.stringify(tries)
setTimeout(() => document.body.dataset.fetch = tries.fetch, 500)</script></body></html>`,
  'more.html': '<!doctype html><title>More</title><p>The other page</p>', 'style.css': 'body { font: 16px sans-serif; color: rgb(10, 80, 90); background: #fdfbf5; margin: 32px }', 'dot.svg': '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="5" fill="#1d6b78"/></svg>',
  'hints.html': `<!doctype html><html><head><link rel=preconnect href="${OUT}"><link rel="pre&#99;onnect stylesheet" href="${OUT}/b.css"><link rel="dns-prefetch prefetch preload" as=image href="${OUT}/c.png"><base href="${OUT}/"><meta http-equiv=refresh content="0;url=${OUT}/gone"></head><body><p id=t>Reaches out</p><iframe src="${OUT}/frame"></iframe><iframe srcdoc="<link rel=preconnect href='${OUT}'>"></iframe><object data="${OUT}/o"></object><embed src="${OUT}/e"><video src="${OUT}/v.mp4" poster="${OUT}/p.png"></video><svg><image href="${OUT}/i.png"/><foreignObject><link xmlns="http://www.w3.org/1999/xhtml" rel="preconnect" href="${OUT}"/></foreignObject></svg><noscript><link rel=preconnect href="${OUT}"><p id=no>Without scripts</p></noscript><template><link rel=preconnect href="${OUT}"></template></body></html>`,
  // A link of a drawing that only gets its address while it's drawn, one that leads down this page the same way, and one without any.
  'drawing.html': `<!doctype html><title>Drawing</title><body style="margin:0"><svg width="400" height="300" style="display:block"><a><set attributeName="href" to="trap.svg"/><rect width="400" height="100" fill="teal"/></a><a><set attributeName="href" to="#low"/><rect y="100" width="400" height="100" fill="tan"/></a><a><rect y="200" width="400" height="100" fill="navy"/></a></svg><div style="height:3000px"></div><p id="low">Low</p>`,
  'trap.svg': `<svg xmlns="http://www.w3.org/2000/svg"><foreignObject width="9" height="9"><link xmlns="http://www.w3.org/1999/xhtml" rel="preconnect" href="${OUT}"/></foreignObject></svg>`,
  'trapped.html': `<!doctype html><p>Stays</p><script>setTimeout(() => { location = 'trap.svg' }, 200)</script>`,
  'floods.html': `<!doctype html><p>Floods</p><script>setTimeout(() => setInterval(() => { for (let i = 0; i < 5000; i++) parent.postMessage({ savrion: 'page', held: 'net' }, '*') }, 1), 300)</script>`,
  'mutes.html': `<!doctype html><p>Mutes</p><script>const up = parent; window.parent = { postMessage() {} }; setInterval(() => { for (const m of [{ held: 'script' }, { here: true }, { here: -1 }]) up.postMessage({ savrion: 'page', ...m }, '*') }, 200)</script>`,
  get 'again.html'() { return `<!doctype html><p>Tide table${version}</p>` },
  'goes.html': `<!doctype html><p>Goes</p><script>setTimeout(() => { location = '${OUT}/go' }, 200)</script>`, 'plain.html': '<h1>Only words</h1>', 'empty.html': '', 'leaves.html': `<!doctype html><meta http-equiv=refresh content="0;url=${OUT}/gone"><p>Bye`, 'hangs.html': '<!doctype html><p>Hangs</p><script>setTimeout(() => { for (;;); }, 50)</script>',
}
const wav = () => { const n = 8000 * 6, b = Buffer.alloc(44 + n); b.write('RIFF', 0); b.writeUInt32LE(36 + n, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(8000, 24); b.writeUInt32LE(8000, 28); b.writeUInt16LE(1, 32); b.writeUInt16LE(8, 34); b.write('data', 36); b.writeUInt32LE(n, 40); for (let i = 0; i < n; i++) b[44 + i] = 128 + 60 * Math.sin(i / 4); return b }
const docs = join(import.meta.dirname, '../../crates/documents/tests/files'), KINDS = { mp4: 'video/mp4', wav: 'audio/wav', mp3: 'audio/mpeg' }
const FILES = { 'Offer.pdf': () => readFileSync(join(docs, 'offer.pdf')), 'Locked.pdf': () => readFileSync(join(docs, 'locked.pdf')), 'Long.pdf': () => makePdf(40, version), 'Broken.pdf': () => Buffer.from('%PDF-1.7\nnothing that makes sense'), 'Clip.mp4': () => readFileSync(join(import.meta.dirname, 'files/clip.mp4')), 'Sea.wav': wav, 'Bad.mp3': () => Buffer.from('this is not sound at all, only words') }
const says = { 'Empty.pdf': 'This file is empty.', 'Not.pdf': 'This isn\'t a PDF, whatever its name says.' }
const { answer: here, ranges } = fromHere({ pages: PAGES, files: FILES, kinds: KINDS, says })
// With `refuses` the frame of a PDF can't start a worker. The frame can have a process of its own, so only its own script reaches it.
let refuses = false
const answer = (q, a, url) => {
  if (!refuses || url.pathname !== '/pdf/frame.js') return here(q, a, url)
  a.writeHead(200, { 'content-type': 'text/javascript', 'cache-control': 'no-store' }).end(`window.Worker = class { constructor() { throw new DOMException('refused', 'SecurityError') } };\n${readFileSync(join(process.env.SAVRION_DEMO ?? join(import.meta.dirname, '../node_modules/.demo'), 'pdf/frame.js'), 'utf8')}`)
  return true
}

await withEdge(async (p) => {
  const send = (type, x, y, o) => p.cdp('Input.dispatchMouseEvent', { type, x, y, ...o })
  const there = (s, what = s) => until(p, `document.querySelector(${JSON.stringify(s)})`, what), not = (s) => until(p, `!document.querySelector(${JSON.stringify(s)})`, `no ${s}`)
  const text = (s) => p.run((s) => document.querySelector(s)?.innerText.trim() ?? '', s), sees = (t, s = '.fp') => until(p, `(document.querySelector(${JSON.stringify(s)})?.innerText ?? '').includes(${JSON.stringify(t)})`, `${t} in ${s}`)
  const click = async (s) => { await there(s); const [x, y] = await p.run((s) => { const e = document.querySelector(s); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2] }, s); await send('mouseMoved', x, y, { button: 'none' }); await send('mousePressed', x, y, { button: 'left', clickCount: 1 }); await send('mouseReleased', x, y, { button: 'left', clickCount: 1 }); await wait(60) }
  /// The first button above a page. The buttons rest for 0.6 seconds when they come.
  const yes = async () => { await there('.see-l .b'); await wait(700); await click('.see-l .b') }
  const shot = async (n) => { if (SHOTS) { await wait(250); writeFileSync(join(SHOTS, n + '.png'), await p.shot()) } }
  const task = async (t) => { await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith(${JSON.stringify(t)}))`, t); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t); await wait(200) }
  /// Opens a file from the folders, by its name.
  const file = async (name) => { await p.run((n) => { const i = document.querySelector('.ft-f input'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, n); i.dispatchEvent(new Event('input', { bubbles: true })) }, name); await until(p, `document.querySelector('.tr .tr-n')?.innerText.startsWith(${JSON.stringify(name)})`, name); await click('.tr .tr-n'); await until(p, `document.querySelector('.fp')?.dataset.path.endsWith(${JSON.stringify(name)})`, `${name} open`) }
  const files = async (q = '', w = 1440, h = 900) => { const t = Date.now(); await p.size(1440, 900); await p.open('?full&still' + q); await task('Fix double'); late(t, 'the load')
    await until(p, () => { const r = document.querySelector('.review:not(.leaving)'); if (!r) return !!document.querySelector('.chat .box textarea'); [...r.querySelectorAll('.b')].find((b) => b.innerText.trim() === 'Chat')?.click() }, 'the chat'); await wait(150); if (w < 1000) { await p.size(w, h); await wait(300) } if (w > 1000) await click('[data-tab=files]'); else await p.key('p', { ctrl: true }); await there('.ft-f input') }
  /// Its pictures are loaded and it stood in one place for ten frames. While they load, a chat still moves up and down.
  const stands = async (s) => { for (let k = 0; k < 100; k++) if (await p.run(`(async () => { const e = document.querySelector(${JSON.stringify(s)}), at = () => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height].join() }, was = at(); for (let i = 0; i < 10; i++) { await new Promise((f) => requestAnimationFrame(f)); if (at() !== was) return false } return e.isConnected && [...document.querySelectorAll(${JSON.stringify(s)} + ' img')].every((x) => x.complete && x.naturalWidth) })()`)) return; throw new Error(`${s} never stood still`) }
  const part = async (name, f) => { if (only && only !== name) return; try { await f() } catch (e) { if (SHOTS) writeFileSync(join(SHOTS, `fail-${name}.png`), await p.shot()); throw e } assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }
  const pct = (s) => p.run((s) => parseInt(document.querySelector(s + ' .fp-z > span:not(.see-n)').innerText), s)

  await part('zoom', async () => {
    // The large picture from a chat.
    await p.size(1200, 800); await p.open('?full&still&pictures'); await task('A picture for the start'); await there('.pic-t img'); await stands('.pic-t'); await click('.pic-t'); await there('.pic .fp-z')
    await until(p, `document.querySelector('.pic-s img').offsetWidth > 100 && !document.querySelector('.pic-s.big')`, 'it fits'); const fit = await pct('.pic'), head = await text('.pic header > span'); assert.ok(fit > 0 && fit <= 100, `${fit}`)
    await p.key('+'); await until(p, `parseInt(document.querySelector('.pic .fp-z span').innerText) > ${fit}`, 'larger with a key'); await click('.pic [aria-label^=Larger]'); await click('.pic [aria-label^=Larger]'); await there('.pic-s.big'); assert.ok(Math.abs(await pct('.pic') - fit * 1.728) < 4)
    // What is under the pointer stays there, with the wheel and with a drag.
    const r = await p.run(() => { const b = document.querySelector('.pic-s').getBoundingClientRect(); return [b.left + b.width * 0.3, b.top + b.height * 0.6] })
    const under = () => p.run((x, y) => { const i = document.querySelector('.pic-s img').getBoundingClientRect(); return [(x - i.left) / i.width, (y - i.top) / i.height] }, ...r), a = await under()
    await send('mouseWheel', ...r, { deltaX: 0, deltaY: -240, modifiers: 2 }); await wait(150); const b = await under(); assert.ok(Math.abs(a[0] - b[0]) < 0.01 && Math.abs(a[1] - b[1]) < 0.01, `${a} ${b}`)
    const at = () => p.run(() => { const s = document.querySelector('.pic-s'); return [s.scrollLeft, s.scrollTop] }), was = await at()
    await send('mousePressed', ...r, { button: 'left', clickCount: 1 }); await send('mouseMoved', r[0] - 60, r[1], { button: 'left', buttons: 1 }); await send('mouseReleased', r[0] - 60, r[1], { button: 'left', clickCount: 1 }); await wait(80); assert.ok(Math.abs((await at())[0] - was[0] - 60) < 2, 'it moves along')
    // The arrows move over it, and only go to another picture once it fits again.
    const x = (await at())[0]; await p.key('ArrowLeft'); await wait(80); assert.ok((await at())[0] < x); assert.equal(await text('.pic header > span'), head); await shot('zoom-dark')
    await p.key('0'); await not('.pic-s.big'); assert.equal(await pct('.pic'), fit); await p.key('ArrowRight'); await until(p, `document.querySelector('.pic header > span').innerText.trim() !== ${JSON.stringify(head)}`, 'the next one'); await p.key('Escape'); await not('.pic')
    // Beside the chat it's the same zoom.
    await files(); await file('start-night.png'); await there('.fp .fp-z'); await until(p, `document.querySelector('.fp-pic img').offsetWidth > 100`, 'the picture'); const w = await pct('.fp'); await click('.fp .fp-z [aria-label^=Larger]'); await until(p, `parseInt(document.querySelector('.fp .fp-z span').innerText) > ${w}`, 'larger'); assert.equal(await p.run(`!!document.querySelector('.fp [aria-label="Open in its own program"]')`), true)
    await click('.fp [aria-label="Open in its own program"]'); assert.deepEqual(await p.run(`(({ path, own }) => [path, own])(window.edited.at(-1))`), ['docs/start-night.png', true])
  })

  const names = [...Object.keys(FILES), ...Object.keys(says), ...Object.keys(PAGES).filter((x) => x.endsWith('.html')), 'Old.avi', 'Budget.xlsx', 'Letter.docx', 'Talk.pptx', 'Broken.docx', 'Orders.csv'].join(','), kinds = (more = '', w, h) => files(`&seefiles=${names}${more}`, w, h)
  const spot = (s) => p.run((s) => { const r = document.querySelector(s).getBoundingClientRect(); return [r.left, r.top, r.width, r.height] }, s), own = async (path) => { await p.run(`window.edited = []`); await click('.fp .see-a .b'); assert.deepEqual(await p.run(`window.edited.map(({ path, own }) => [path, own])`), [[path, true]], 'its own program is one press away') }
  // A frame that isn't there yet has no words. One that hangs is told as that.
  const none = (e) => { if (e.hung) throw e; return '' }
  const inPdf = (js) => p.frame('pdf/frame.html', js), drawn = () => until(p, `document.querySelector('.fp .see-f')?.style.visibility !== 'hidden' && document.querySelector('.fp .fp-z')`, 'the PDF')

  await part('pdf', async () => {
    await kinds(); await file('Offer.pdf'); await drawn(); assert.match(await text('.fp footer small'), /^\d+ pages?/)
    await till(() => inPdf(`[...document.querySelectorAll('canvas')].some((c) => c.width > 200)`), 'a page is drawn')
    assert.deepEqual(await inPdf(`(() => { let up; try { up = parent.document.title } catch (e) { up = e.name } return [origin, up, typeof window.__TAURI_INTERNALS__] })()`), ['null', 'SecurityError', 'undefined'], 'the frame has no place of its own and can’t reach the app'); await shot('pdf-dark')
    // Pages, size, and a place to type a page.
    await file('Long.pdf'); await until(p, `document.querySelector('.fp .see-n')?.innerText.includes('of 40')`, '40 pages'); await click('.fp [aria-label="Next page"]'); await until(p, `document.querySelector('.fp .see-n input').value === '2'`, 'the next page')
    await click('.fp .see-n input'); await p.type('30'); await p.key('Enter'); await until(p, `document.querySelector('.fp .see-n input').value === '30'`, 'page 30'); assert.ok(await inPdf(`document.querySelectorAll('canvas').length`) < 14, 'only what is near is drawn')
    const was = await pct('.fp'); await click('.fp .fp-z [aria-label^=Larger]'); await until(p, `parseInt(document.querySelector('.fp .fp-z > span:not(.see-n)').innerText) !== ${was}`, 'larger'); await click('.fp .fp-z [title^="As wide"]')
    // Finding goes over all pages.
    await click('.fp [aria-label^="Find in this PDF, "]'); await there('.see-q input'); await p.type('page 37'); await until(p, `/1 of 1/.test(document.querySelector('.see-q small').innerText)`, 'found'); await until(p, `document.querySelector('.fp .see-n input').value === '37'`, 'and shown'); await shot('pdf-find-dark'); await p.key('Escape'); await not('.see-q')
    // A link asks with the whole address, and the script in this PDF never ran.
    await inPdf(`[...document.querySelectorAll('.annotationLayer a')].find((a) => a.href.startsWith('https://example.org')).click()`); await there('.dialog'); assert.match(await text('.dialog'), /example\.org/); await p.key('Escape'); await not('.dialog'); assert.equal(await p.run(`(window.opened ?? []).length`), 0)
    // Keys of the app work while you read.
    await inPdf(`dispatchEvent(new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', ctrlKey: true }))`); await until(p, `document.querySelector('.palette, [role=dialog] input, .pal')`, 'Ctrl K'); await p.key('Escape'); await wait(150)
    // A password, wrong and right.
    await file('Locked.pdf'); await sees('has a password'); await until(p, `document.activeElement?.type === 'password'`, 'the password box has the keyboard'); await p.type('nope'); await p.key('Enter'); await sees('isn’t the password'); await shot('pdf-password-dark'); await p.type('geheim 12'); await p.key('Enter'); await drawn(); assert.ok(!(await p.run(`JSON.stringify({ ...localStorage })`)).includes('geheim'))
    for (const [f, t] of [['Broken.pdf', 'damaged'], ['Empty.pdf', 'is empty'], ['Not.pdf', 'isn\'t a PDF']]) { await file(f); await sees(t); await own('files/' + f) }
  })

  await part('pdf-password', async () => {
    // In a chat, what you type without a text box goes to your message. A password never may, at no moment.
    const T = 'geheim 12', now = () => p.run(`({ message: document.querySelector('.chat .box textarea').value, search: document.querySelector('.ft-f input').value, box: document.querySelector('.see-p input')?.value ?? null, at: document.activeElement?.closest('.see-p') ? 'password' : document.activeElement?.closest('.box') ? 'message' : document.activeElement?.tagName })`)
    const clean = async (what, more) => { const n = await now(); assert.deepEqual(n, { ...n, ...more }, what); assert.equal(n.message, more.message ?? '', `${what}: not in the message`); assert.equal(n.search, 'Locked.pdf', `${what}: not in the search field`); assert.ok(!(await p.run(`JSON.stringify({ ...localStorage })`)).includes('geheim'), `${what}: kept nowhere`) }
    // A key or a paste as a person gives it, at a moment that no person can aim for: the key first, and then the text where the keyboard is by then.
    const ready = async () => { await kinds(); await p.run((T) => {
      window.gives = (paste) => { document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: paste ? 'v' : T[0], ctrlKey: !!paste, bubbles: true, cancelable: true })); document.execCommand('insertText', false, T) }
      // As soon as the box is there, before anything is drawn.
      window.atOnce = (paste) => { const o = new MutationObserver(() => { if (document.querySelector('.see-p input')) { o.disconnect(); gives(paste) } }); o.observe(document.body, { childList: true, subtree: true }) }
      window.sent = 0; const post = MessagePort.prototype.postMessage; MessagePort.prototype.postMessage = function (m, ...x) { if (m?.do === 'password') window.sent++; return post.call(this, m, ...x) }
    }, T) }
    const held = () => till(() => p.held(), 'the frame is asked for')
    for (const paste of [false, true]) {
      const how = paste ? 'pasted' : 'typed'
      await ready(); await p.run((x) => atOnce(x), paste); await file('Locked.pdf'); await sees('has a password'); await clean(`${how} when the box appears`, { box: T, at: 'password' })
      // Wrong, and typed again before the answer is there. It stays, and opens the PDF after that.
      await p.run(() => document.querySelector('.see-p input').select()); await p.type('nope')
      await p.run((x) => document.addEventListener('submit', () => setTimeout(() => gives(x)), { once: true }), paste); await p.key('Enter'); await sees('isn’t the password'); await clean(`${how} while it is checked`, { box: T, at: 'password' })
      // Twice is once, also with the button.
      const n = await p.run('sent'); await p.run(() => { const b = document.querySelector('.see-p .b'); b.click(); b.click() }); await drawn(); assert.equal(await p.run('sent'), n + 1, 'sent once')
      // What was still being typed doesn't go to the message either.
      await p.key('g'); await wait(100); await clean(`${how} after it opened`, { box: null })
    }
    // The file is written again while you type.
    await ready(); await file('Locked.pdf'); await sees('has a password'); await p.key('g'); p.slow(/pdf.frame\.html/); await p.run(() => savrionDemo.touch('Fix double', 'files/Locked.pdf')); await held()
    for (const k of 'eheim') await p.key(k); await clean('a new version', { box: 'geheim', at: 'password' }); p.slow(); await wait(800); await clean('a new version, read', { box: 'geheim', at: 'password' })
    // Somebody who writes a message when the box appears keeps the keyboard.
    await ready(); p.slow(/pdf.frame\.html/); await file('Locked.pdf'); await held(); await click('.chat .box textarea'); for (const k of 'Hel') await p.key(k); p.slow(); await sees('has a password'); await wait(200); for (const k of 'lo') await p.key(k); await clean('a message goes on', { message: 'Hello', box: '', at: 'message' })
    // Only that the message has the keyboard isn't writing.
    await ready(); p.slow(/pdf.frame\.html/); await file('Locked.pdf'); await held(); await click('.chat .box textarea'); p.slow(); await sees('has a password'); await clean('nobody wrote', { box: '', at: 'password' })
  })

  await part('pdf-no-worker', async () => {
    // A browser that lets a frame without an origin start no worker. It says so at once, not after 25 seconds.
    refuses = true
    try { await kinds(); await file('Offer.pdf'); await until(p, `document.querySelector('.fp').innerText.includes('can’t be shown here')`, 'that it can’t be shown', 8000); await own('files/Offer.pdf') } finally { refuses = false }
  })

  await part('pdf-again', async () => {
    await kinds(); await file('Long.pdf'); await until(p, `document.querySelector('.fp .see-n')?.innerText.includes('of 40')`, '40 pages')
    await click('.fp .see-n input'); await p.type('30'); await p.key('Enter'); await until(p, `document.querySelector('.fp .see-n input').value === '30'`, 'page 30'); await click('.fp .fp-z [aria-label^=Larger]'); await wait(200)
    const place = () => inPdf(`(() => { const c = document.querySelector('#c'), e = document.querySelector('.page[data-page-number="30"]'); return e ? [c.scrollTop - e.offsetTop, e.offsetHeight].map(Math.round) : null })()`)
    await inPdf(`document.querySelector('#c').scrollTop += 150`); await wait(300); const was = await place(), large = await pct('.fp')
    // Its folder is closed and its size stays the same.
    const write = (v, f = 'Long.pdf') => { version = v; return p.run((f) => savrionDemo.touch('Fix double', 'files/' + f), f) }
    // An agent writes the file again: every version arrives, in the place where you were.
    const arrives = async (v) => { let got; await till(async () => { got = await inPdf(`document.querySelector('.page[data-page-number="30"] .textLayer')?.innerText ?? ''`).catch(none); return got.includes(`harbour${v}`) }, () => `version${v} is shown: ${JSON.stringify(got.slice(0, 80))}`); await drawn(); await wait(150); const now = await place(); assert.ok(now && Math.abs(now[0] - was[0]) < 6 && Math.abs(now[1] - was[1]) < 3, `version${v} in its place: ${was} to ${now}`); assert.equal(await pct('.fp'), large); assert.equal(await p.run(`document.querySelector('.fp .see-n input').value`), '30') }
    for (const v of [' one', ' two', ' three', ' four', ' five']) { await write(v); await arrives(v) }
    // Faster than it can be drawn: the last one stays.
    for (const v of [' six', ' seven', ' eight', ' nine']) { await write(v); await wait(40) } await arrives(' nine')
    // A web page too, and it isn't read again when nothing wrote it.
    version = ' first'; await file('again.html'); const page = async (v) => { let got; await till(async () => { got = await p.frame('/page/', 'document.body.innerText').catch(none); return got.includes(v) }, () => `${v} is shown: ${got}`) }
    await page('table first'); await write(' second', 'again.html'); await page('table second'); const src = await p.run(`document.querySelector('.fp .see-f').src`); await write(' third', 'Long.pdf'); await wait(500); assert.equal(await p.run(`document.querySelector('.fp .see-f').src`), src)
    // Another file begins at its own start.
    await file('Offer.pdf'); await drawn(); await until(p, `!document.querySelector('.fp .see-n') || document.querySelector('.fp .see-n input').value === '1'`, 'its first page')
  })

  await part('page-links', async () => {
    const look = (js) => p.frame('/page/', js), press = async (y, o = {}) => { const [l, t] = await spot('.fp .see-f'), b = { button: 'left', clickCount: 1, ...o }; await send('mouseMoved', l + 60, t + y, { button: 'none' }); await send('mousePressed', l + 60, t + y, b); await send('mouseReleased', l + 60, t + y, b) }
    const opened = async () => { knocks.length = 0; await kinds(); await file('drawing.html'); await until(p, `document.querySelector('.fp .see-f') && !document.querySelector('.fp .see-over')`, 'the drawing'); await wait(300); assert.equal(await look(`document.querySelector('a').href.animVal`), 'trap.svg', 'the link has its address by now') }
    const still = async (what) => { await wait(1500); assert.equal(knocks.length, 0, `${what}: nobody hears of it`); await assert.rejects(p.frame('trap.svg', '1'), /no frame/, `${what}: the drawing isn’t a page`) }
    await opened(); await press(250); await still('a link without an address'); assert.equal(await look(`document.title`), 'Drawing', 'and the page stays')
    await press(150); await still('a link down this page'); assert.ok(await look('scrollY > 2000'), 'it goes there')
    await opened(); await press(50); await still('a link that gets its address later'); assert.equal(await p.run(`document.querySelector('.fp')?.dataset.path`), 'files/trap.svg', 'it opens like any file')
    await opened(); await press(50, { button: 'middle' }); await still('the middle button')
    // Also when a script sends the frame there.
    knocks.length = 0; await file('trapped.html'); await yes(); await still('a script that goes to it'); assert.equal(await look(`document.body.innerText.trim()`), 'Stays')
  })

  await part('page-busy', async () => {
    const answers = async () => { let most = 0; for (let i = 0; i < 20; i++) { const t = Date.now(); await p.run('1'); most = Math.max(most, Date.now() - t); await wait(50) } return most }
    await kinds(); await file('floods.html'); await yes(); await sees('sent too much at once'); assert.ok(await answers() < 1000, 'the window answers')
    await click('.fp .see-a .b'); await sees('Scripts are off'); await wait(500); await not('.see-over')
  })

  await part('page-mute', async () => {
    // It sends all kinds of things, but never the answer to what it was asked.
    await kinds(); await file('mutes.html'); await yes(); await sees('stopped answering')
  })

  await part('page', async () => {
    const look = (js) => p.frame('/page/', js), comes = (js, what) => till(() => look(js), what)
    // With everything off not even a connection goes out, whatever the page tries.
    await kinds(); await file('hints.html'); await until(p, `!document.querySelector('.fp .see-over')`, 'the page'); await wait(3500); assert.equal(await look(`document.querySelector('#t').textContent + '|' + document.querySelector('#no').textContent`), 'Reaches out|Without scripts'); assert.equal(knocks.length, 0, 'nobody hears that it was opened')
    await file('leaves.html'); await until(p, `!document.querySelector('.fp .see-over')`, 'the page'); await wait(1500); assert.equal(await look(`document.body.innerText.trim()`), 'Bye'); assert.equal(knocks.length, 0, 'nor where it wanted to go')
    await file('report.html'); await there('.see-l'); await sees('Scripts and the internet are off'); await comes(`document.querySelector('#near')?.naturalWidth > 0 && getComputedStyle(document.body).color === 'rgb(10, 80, 90)'`, 'its own style and picture')
    assert.equal(await look(`document.querySelector('#o').textContent`), 'The page as it is, café.'); assert.equal(await look(`document.compatMode`), 'CSS1Compat'); assert.equal(await look('innerHeight'), await p.run(`document.querySelector('.see-f').offsetHeight`), 'it fills its place'); assert.equal(await look(`document.title`), 'Report', 'no script of it ran'); await shot('page-dark')
    // Links: a place in the page, another file, and a site.
    await look(`document.querySelector('#low').click()`); await wait(200); assert.ok(await look(`scrollY > 500`)); await look(`document.querySelector('#out').click()`); await there('.dialog'); assert.match(await text('.dialog'), /example\.org/); await p.key('Escape'); await not('.dialog')
    await look(`document.querySelector('#more').click()`); await until(p, `document.querySelector('.fp')?.dataset.path === 'files/more.html'`, 'the other file'); await not('.see-l'); assert.equal(knocks.length, 0, 'nothing went out')
    // The text itself, and back.
    await file('report.html'); await click('.fp [aria-label="Show the text itself"]'); await there('.fp .dl'); await click('.fp [aria-label="Show as a page"]'); await there('.see-l')
    // Scripts, when you say so. They still can't reach the app or the internet.
    // The page tells about its scripts and about the internet apart. Until both came, a button can still move to another place.
    await sees('Scripts and the internet are off'); await yes(); await until(p, `!document.querySelector('.see-l')?.innerText.includes('Scripts')`, 'only the internet is left'); await wait(1200); assert.equal(await look(`document.querySelector('#o').textContent`), 'It ran')
    const tries = JSON.parse(await look(`document.body.dataset.tries`)); assert.equal(tries.parent, 'SecurityError'); assert.equal(tries.top, 'SecurityError'); assert.equal(tries.store, 'did', 'it forgets, but it doesn’t break'); assert.equal(tries.window, 'null'); assert.equal(tries.commands, 'undefined'); assert.equal(await look(`document.body.dataset.fetch`), 'no'); assert.equal(await look(`fetch('style.css').then(() => 'read', () => 'no')`), 'no', 'nor can it read other files'); assert.equal(knocks.length, 0, `went out: ${JSON.stringify(tries)}`); assert.equal(await p.run(`document.title.includes('ran')`), false)
    // With scripts it always asks, because a page can press its own links.
    await look(`document.querySelector('#out').click()`); await there('.dialog'); await p.key('Escape'); await not('.dialog')
    await sees('wants something from the internet', '.see-l'); await yes(); await not('.see-l'); await till(() => knocks.length, 'now it may')
    // Another file begins without any of it.
    await file('plain.html'); await until(p, `!document.querySelector('.see-over')`, 'the plain one'); await not('.see-l'); assert.equal(await look(`document.querySelector('h1').textContent`), 'Only words'); await file('report.html'); await sees('Scripts and the internet are off')
    await file('goes.html'); await yes(); await sees('wanted to go to another address'); await file('empty.html'); await sees('is empty'); await own('files/empty.html')
    // A page that never ends is closed, and the window goes on.
    await file('hangs.html'); await yes(); await wait(1500); const t = Date.now(); await p.run('1'); assert.ok(Date.now() - t < 1000, 'the window still answers'); await sees('stopped answering'); await click('.fp .see-a .b'); await sees('Scripts are off'); await file('Offer.pdf'); await drawn()
    // Where a frame has no program of its own, scripts are for the browser.
    await kinds('&webkit'); await file('report.html'); await there('.see-l'); assert.equal(await text('.see-l .b'), 'Open in your browser')
  })

  // The line above a page: both buttons come at once, rest for 0.6 seconds, and work with the keyboard.
  await part('page-steady', async () => {
    await kinds()
    await p.run(() => { window.bars = []; const see = () => { const t = document.querySelector('.see-l > span')?.innerText.split(' for this page')[0] ?? ''; if (t !== window.bars.at(-1)) window.bars.push(t); if (t && window.early) { window.early = false; document.querySelector('.see-l .b').click() } }; see(); new MutationObserver(see).observe(document.body, { subtree: true, childList: true, characterData: true }) })
    const both = 'Scripts and the internet are off', net = 'This page wants something from the internet. That’s off.', bars = () => p.run('window.bars'), only = () => p.run('window.bars.splice(0, window.bars.length - 1)')
    await p.run('window.early = true'); await file('report.html'); await sees(both); await wait(1200); assert.deepEqual(await bars(), ['', both], 'both at once, and a press right when they come does nothing')
    await p.run(`document.querySelector('.see-l .b').focus()`); await p.key('Enter'); await sees(net); assert.deepEqual(await bars(), ['', both, '', net], 'after a yes the line goes first')
    // News that comes later: the line goes, and comes back with both and with the keyboard where it was.
    await file('trapped.html'); await sees('Scripts are off'); await wait(800); await only(); await p.run(`document.querySelector('.see-l .b').focus()`); await p.frame('/page/', `parent.postMessage({ savrion: 'page', held: 'net' }, '*')`)
    await sees(both); assert.deepEqual(await bars(), ['Scripts are off', '', both], 'the old line went first'); assert.equal(await p.run('document.activeElement.innerText.trim()'), 'Run scripts')
    // Not when you are somewhere else by then.
    await file('report.html'); await sees(both); await file('trapped.html'); await sees('Scripts are off'); await wait(800); await only(); await p.run(`document.querySelector('.see-l .b').focus()`); await p.frame('/page/', `parent.postMessage({ savrion: 'page', held: 'net' }, '*')`)
    await until(p, `!document.querySelector('.see-l')`, 'the line goes'); await p.run(`document.querySelector('.box textarea').focus()`); await sees(both); await wait(200); assert.ok(await p.run(`document.activeElement.matches('.box textarea')`), 'the keyboard stays in the message box')
  })

  await part('play', async () => {
    await kinds(); await file('Clip.mp4'); await until(p, `document.querySelector('.mp video')?.readyState >= 1 && document.querySelector('.mp-t').innerText.includes('0:08')`, 'the film'); if (process.platform === 'linux') assert.equal(ranges.length, 0, 'the whole film at once: WebKit on Linux can’t play from our address'); else assert.ok(ranges.length > 0, 'in parts'); assert.ok(await p.run(`document.querySelector('.mp video').paused`), 'nothing plays by itself')
    await p.run(`document.querySelector('.mp video').muted = true`); await p.run(`document.querySelector('.mp').focus()`); await p.key('ArrowRight'); await until(p, `document.querySelector('.mp video').currentTime >= 4.9`, '5 seconds on'); await shot('film-dark'); await click('.mp-c [aria-label^=Play]'); await until(p, `!document.querySelector('.mp video').paused`, 'it plays'); await click('.mp-c [aria-label^=Pause]'); await until(p, `document.querySelector('.mp video').paused`, 'and stops')
    await click('.mp-f'); assert.equal(await p.run(`document.querySelector('.mp video').playbackRate`), 1.25)
    await file('Sea.wav'); await until(p, `document.querySelector('.mp-t')?.innerText.includes('0:06')`, 'the sound'); assert.ok(await p.run(`document.querySelector('.mp video').hidden`)); await shot('sound-dark')
    await file('Bad.mp3'); await sees('can’t be played here'); await own('files/Bad.mp3'); await file('Old.avi'); await sees('can’t play this kind'); await own('files/Old.avi')
  })

  await part('documents', async () => {
    await kinds(); await file('Letter.docx'); await there('.do-t .do-h'); assert.equal(await text('.do-t .do-h'), 'Swimming lessons'); assert.equal(await p.run(`document.querySelectorAll('.do-t td').length`), 4); assert.equal(await p.run(`document.querySelectorAll('.do-t a').length`), 1, 'only a real address is a link'); await shot('word-dark'); await click('.do-t a'); await there('.dialog'); await p.key('Escape'); await not('.dialog'); assert.match(await text('.fp footer small'), /^Text only/)
    await file('Budget.xlsx'); await there('.do-x'); await shot('sheet-dark'); await p.run(`document.querySelector('.do-g').focus()`); await p.key('ArrowDown'); await p.key('ArrowRight'); await p.key('ArrowRight'); await until(p, `document.querySelector('.do-b b')?.innerText === 'C2'`, 'the cell'); assert.match(await text('.do-b'), /=B2\*2/); await p.key('End', { ctrl: true }); await until(p, `document.querySelector('.do-b b').innerText === 'F20000'`, 'the last one'); assert.ok(await p.run(`document.querySelectorAll('.do-x').length`) < 700, 'only what is in view'); await sees('first part')
    await p.run(`document.querySelectorAll('.do-n button')[1].click()`); await until(p, `document.querySelector('.do-x')?.innerText === 'Second'`, 'the other sheet')
    await file('Talk.pptx'); await until(p, `document.querySelectorAll('.do-s').length === 3`, 'the slides'); await sees('hidden in the show'); await shot('slides-dark'); await file('Broken.docx'); await sees('damaged'); await own('files/Broken.docx'); await file('Orders.csv'); await there('.do-x'); await click('.fp [aria-label="Show the text itself"]'); await not('.do-g')
  })

  await part('fewer-sheets', async () => {
    // The agent writes the workbook again with fewer sheets while the last one is open: the last that is left shows, and the chat stays.
    const all = DOCUMENTS['Budget.xlsx'], { sheets } = all.document, tabs = () => p.run(`[...document.querySelectorAll('.do-n button')].map((b) => [b.innerText, b.ariaSelected])`)
    const write = (list) => { DOCUMENTS['Budget.xlsx'] = { ...all, document: { ...all.document, sheets: list } }; return p.run(`savrionDemo.touch('Fix double', 'files/Budget.xlsx')`) }, one = (name) => ({ name, rows: 1, cols: 1, cells: [{ row: 1, col: 1, shown: `In ${name}` }] })
    try {
      DOCUMENTS['Budget.xlsx'] = { ...all, document: { ...all.document, sheets: ['A', 'B', 'C'].map(one) } }
      await kinds(); await file('Budget.xlsx'); await there('.do-n button'); await p.run(`document.querySelectorAll('.do-n button')[2].click()`); await until(p, `document.querySelector('.do-x')?.innerText === 'In C'`, 'the third sheet')
      await write(['A', 'B'].map(one)); await until(p, `document.querySelector('.do-x')?.innerText === 'In B' || !document.querySelector('.fp')`, 'the last one that is left'); assert.deepEqual(await tabs(), [['A', 'false'], ['B', 'true']]); assert.equal(await p.run(`!!document.querySelector('.chat .box textarea')`), true, 'the chat is still there')
      await write([one('A')]); await until(p, `document.querySelector('.do-x')?.innerText === 'In A'`, 'the only one'); assert.deepEqual(await tabs(), [])
    } finally { DOCUMENTS['Budget.xlsx'] = { ...all, document: { ...all.document, sheets } } }
  })

  await part('looks', async () => {
    for (const [theme, w, h] of [['light', 1440, 900], ['dark', 900, 640], ['light', 640, 720]]) {
      await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' })
      for (const [f, s] of [['Long.pdf', '.fp-z'], ['report.html', '.see-l'], ['Clip.mp4', '.mp-c'], ['Letter.docx', '.do-t'], ['Budget.xlsx', '.do-x'], ['Talk.pptx', '.do-s'], ['Broken.pdf', '.see-a']]) {
        await kinds('', w, h); await file(f); await there('.fp ' + s); await wait(500); await shot(`look-${f.split('.')[0].toLowerCase()}-${theme}-${w}`)
        const out = await p.run(() => { const b = document.querySelector('.fp').getBoundingClientRect(); return [...document.querySelectorAll('.fp header .b, .fp footer .b, .fp-z .b, .mp-c .b, .see-l .b, .see-a .b')].filter((e) => e.offsetWidth).filter((e) => { const r = e.getBoundingClientRect(); return r.left < b.left - 1 || r.right > b.right + 1 }).map((e) => e.ariaLabel ?? e.innerText) })
        assert.deepEqual(out, [], `${f} at ${w}: buttons outside`)
      }
    }
  })
}, { more: answer })
away.close()
console.log('Files beside the chat are right')
