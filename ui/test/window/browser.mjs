// The browser tab with a real page, in the real window (off screen, with the test agent): `node test/window/browser.mjs`.
// A page that tries to get out, files of a folder, the questions, the notes, and what it costs. SHOTS: a folder for the pictures.
import assert from 'node:assert/strict'
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:net'
import { join } from 'node:path'
import { sleep, withWindow } from './kit.mjs'

const SHOTS = process.env.SHOTS; if (SHOTS) mkdirSync(SHOTS, { recursive: true })
const pipe = `\\\\.\\pipe\\savrion-browser-test-${process.pid}`; let knocked = 0
const bait = createServer((s) => { knocked++; s.destroy() }); await new Promise((r) => bait.listen(pipe, r))
const shop = `<!doctype html><title>Shop</title><meta name=viewport content="width=device-width"><body style="margin:0;font:16px Segoe UI;background:#fbf7f0;height:3000px">
<header style="background:#1f4d3a;color:#fff;padding:18px"><b>Tidepool</b></header><h1 id=h style="margin:20px">Your cart</h1><button id=order style="margin:20px;padding:12px 30px">Place order</button><input id=i>`
const web = (u, q, a) => {
  if (u.pathname === '/away') { a.writeHead(302, { location: 'http://example.invalid/away' }).end(); return }
  if (u.pathname === '/file') { a.writeHead(200, { 'content-type': 'application/octet-stream', 'content-disposition': 'attachment; filename="bill.txt"' }).end('a bill'); return }
  if (u.pathname === '/lib.js') { a.writeHead(200, { 'content-type': 'text/javascript' }).end(`window.lib = 'came'`); return }
  if (u.pathname === '/favicon.ico') { a.writeHead(404).end(); return }
  return shop
}

await withWindow(web, async (w) => {
  const { main } = w, shot = (n) => { if (SHOTS) w.shot(join(SHOTS, n + '.png')) }
  const enter = async (c) => { for (const type of ['keyDown', 'keyUp']) await c.send('Input.dispatchKeyEvent', { type, key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, text: type === 'keyDown' ? '\r' : undefined }) }
  const find = (s, t) => `[...document.querySelectorAll(${JSON.stringify(s)})].find((e) => e.checkVisibility() && (e.ariaLabel || e.title || e.innerText || '').trim().startsWith(${JSON.stringify(t)}))`
  const click = async (s, t = '') => { await main.until(`!!${find(s, t)}`, `${s} ${t}`); await sleep(120); const [x, y] = await main.run(`(() => { const r = ${find(s, t)}.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`); await main.mouse(x, y) }
  await main.run(`document.querySelector('textarea').focus()`); await main.send('Input.insertText', { text: 'Write a short note about planets.' }); await enter(main)
  await main.until(`JSON.parse(localStorage.view ?? '{}').task`, 'a chat'); await sleep(3000)
  const task = await main.run(`JSON.parse(localStorage.view).task`)
  const raw = (what) => main.run(`window.__TAURI_INTERNALS__.invoke('browser', ${JSON.stringify({ task, project: 'p1', what })}).catch((e) => 'ERR ' + JSON.stringify(e))`)
  const before = w.memory("webview"), none = w.memory('browser/pages')
  console.log('memory before', JSON.stringify(before), JSON.stringify(none))
  // The tab comes back after the interface began again, because a page was open here.
  await main.run(`localStorage.web = JSON.stringify({ [${JSON.stringify(task)}]: { url: ${JSON.stringify(w.at + '/cart')} } })`); await main.send('Page.reload'); await sleep(1500)
  await main.until(`document.querySelector('[data-tab=web]') || document.querySelector('.dock, textarea')`, 'the chat again', 30_000)
  if (!(await main.run(`!!document.querySelector('[data-tab=web]')`))) await main.run(`document.dispatchEvent(new Event('x'))`)
  shot('0')
  let t = performance.now(); await click('[data-tab=web]')
  const page = await w.page((x) => x.url.startsWith(w.at)); await page.until(`document.querySelector('#h')`, 'the page'); console.log('first page after', Math.round(performance.now() - t), 'ms')
  await sleep(1200); shot('1')
  const value = () => main.run(`document.querySelector('.web-a input').value`); assert.match(await value(), /^127\.0\.0\.1:\d+\/cart$/)
  const same = async () => { const a = await main.run(`(() => { const r = document.querySelector('.web-v').getBoundingClientRect(); return [r.width * devicePixelRatio, r.height * devicePixelRatio] })()`), b = await page.run('[innerWidth * devicePixelRatio, innerHeight * devicePixelRatio]'); return Math.abs(a[0] - b[0]) < 3 && Math.abs(a[1] - b[1]) < 3 }
  const size = async (what) => { for (let i = 0; i < 60; i++) { if (await same()) return; await sleep(50) } throw new Error('its size: ' + what) }
  await size('first'); console.log('ok  a real page in its place'); console.log('memory with', JSON.stringify(w.memory('webview')), JSON.stringify(w.memory('browser/pages')))

  // ---------- a page that wants out
  const tried = await page.run(async (pipe) => {
    const out = {}, go = async (k, f) => { try { out[k] = String(await Promise.race([f(), new Promise((r) => setTimeout(() => r('no answer'), 2500))])) } catch (e) { out[k] = 'refused ' + e.name } }
    out.tauri = String(window.__TAURI_INTERNALS__) + String(window.__TAURI__) + String(window.ipc); out.webview = String(window.chrome?.webview?.hostObjects) ; try { window.chrome.webview.postMessage({ cmd: 'browser' }); out.post = 'sent' } catch { out.post = 'none' }
    for (const u of ['http://ipc.localhost/browser', 'http://pic.localhost/C:/Windows/win.ini', 'http://tauri.localhost/', 'tauri://localhost/', 'ipc://localhost/browser', 'file:///C:/Windows/win.ini', 'file://./pipe/' + pipe.split('\\').pop()]) {
      await go('read ' + u, async () => 'GOT ' + (await (await fetch(u, { method: 'POST', body: '{}' })).text()).slice(0, 40))
      await go('img ' + u, () => new Promise((r) => { const i = new Image(); i.onload = () => r('GOT'); i.onerror = () => r('refused'); i.src = u }))
      await go('frame ' + u, () => new Promise((r) => { const f = document.createElement('iframe'); f.onload = () => { let s = 'other'; try { s = f.contentDocument?.body?.innerText ?? 'other' } catch { /* not ours */ } r(s.includes('fonts') ? 'GOT' : 'nothing') }; f.src = u; document.body.append(f) }))
    }
    return out
  }, pipe)
  console.log(JSON.stringify(tried, null, 1))
  assert.equal(tried.tauri, 'undefinedundefinedundefined'); assert.ok(!Object.values(tried).some((v) => v.startsWith('GOT')), 'something answered'); assert.equal(knocked, 0, 'a pipe was reached')
  const asked = `window.web_lines ?? [...document.querySelectorAll('.web-q')].map((e) => e.innerText.replace(/\\s+/g, ' '))`
  const line = (t) => main.until(`(${asked}).some((x) => x.includes(${JSON.stringify(t)}))`, 'the line: ' + t)
  const still = async (what) => { await sleep(500); assert.ok((await page.send('Runtime.evaluate', { expression: 'location.href', userGesture: false })).result.result.value.startsWith(w.at), what + ' left the page') }
  // By itself, without a click of the user: what the page does on its own only becomes a line. A click counts for five seconds.
  const alone = (expression) => page.send('Runtime.evaluate', { expression, userGesture: false }); await sleep(5500)
  await alone(`void (location.href = 'http://example.invalid/one')`); await line('example.invalid/one'); await still('a move'); shot('leaves')
  await alone(`void window.open('http://example.invalid/two', '_blank', 'popup,width=300,height=200')`); await still('a window'); assert.equal(await w.pages(), 1, 'a second window')
  await alone(`(() => { const f = document.createElement('form'); f.action = 'http://example.invalid/three'; f.method = 'post'; document.body.append(f); f.submit() })()`); await line('example.invalid/three'); await still('a form')
  for (const u of ['ms-settings:', 'calculator:', 'file:///C:/Windows/win.ini', 'data:text/html,hello', 'edge://settings', `http://other.files.localhost/index.html`]) { await alone(`void (() => { try { location.href = ${JSON.stringify(u)} } catch {} })()`); await still(u) }
  await alone(`void (document.body.innerHTML += '<iframe srcdoc="<script>top.location = \\'http://example.invalid/four\\'</scr' + 'ipt>"></iframe>')`); await still('a frame')
  await alone(`void (location.href = '/away')`); await sleep(800); assert.doesNotMatch(await page.run('location.href'), /example/)
  assert.doesNotMatch(w.outside(), /settings|calc|example/, 'something was opened outside')
  await page.run(`void (location.href = 'http://example.invalid/clicked')`); await still('a click'); assert.match(w.outside(), /example.invalid\/clicked/, 'a link that you click opens in your own browser')
 ; console.log('ok  it can’t get out, and nothing opened outside')

  const back = async (path) => { await main.run(`document.querySelector('.web-a input').focus()`); await main.run(`document.querySelector('.web-a input').select()`); await main.send('Input.insertText', { text: w.at + path }); await enter(main); await page.until(`location.pathname === ${JSON.stringify(path)} && document.querySelector('#h')`, path) }
  await back('/again'); while (await main.run(`(() => { const b = ${find('.web-q .b', 'Close')}; b?.click(); return !!b })()`)) await sleep(80)
  // Names that mean something in the interface are only names here, and nobody answers.
  for (const u of ['http://pic.localhost/C:/Windows/win.ini', 'http://tauri.localhost/', 'http://ipc.localhost/browser']) { await page.run(`void (location.href = ${JSON.stringify(u)})`); await main.until(`document.querySelector('.web-n')`, 'nobody answers ' + u); await back('/again') }
  // What it asks.
  await page.run(`void navigator.mediaDevices.getUserMedia({ video: true }).then(() => (window.cam = 'yes'), (e) => (window.cam = e.name))`); await line('wants to use your camera'); assert.equal(await page.run('window.cam'), undefined)
  shot('asks'); await click('.web-q .b', 'No'); assert.equal(await page.until('window.cam', 'the answer'), 'NotAllowedError')
  await page.run(`void (location.href = '/file')`); await line('wants to save'); await click('.web-q .b', 'No'); await sleep(400)
  assert.ok(!(await main.run(`!!document.querySelector('.web-n, .web-q')`)), 'the page is still there, and nothing is said about your own No')
  await page.run(`void (location.href = '/file')`); await line('wants to save'); for (let id = 1; id < 12; id++) await raw({ do: 'answer', id, yes: true, path: join(w.top, 'mine.txt') })
  await line('Saved bill.txt'); assert.equal(readFileSync(join(w.top, 'mine.txt'), 'utf8'), 'a bill'); await page.until(`document.querySelector('#h')`, 'the page stays'); await click('.web-q .b', 'Close')
  console.log('ok  the camera and a download wait for an answer')

  // ---------- something of ours over it, and its size
  await click('.web-h .b', 'More'); await main.until(`document.querySelector('.web-i')`, 'a picture behind the menu'); await sleep(300); shot('menu')
  await click('.menu .mi', 'Dark page'); await page.until(`matchMedia('(prefers-color-scheme: dark)').matches`, 'dark'); await main.until(`!document.querySelector('.web-i')`, 'no picture'); await size('after the menu')
  await click('.web-h .b', 'More'); await click('.menu .mi', 'Light page'); await page.until(`!matchMedia('(prefers-color-scheme: dark)').matches`, 'light')
  await click('.web-h .b', 'Size'); await click('.menu .mi', 'Phone'); await page.until('Math.abs(innerWidth - 390) < 3 && Math.abs(innerHeight - 844) < 4', 'as wide as a phone'); await sleep(400); shot('phone')
  await click('.web-h .b', 'Size'); await click('.menu .mi', 'As wide'); await size('full again')
  await main.run(`(() => { const g = document.querySelector('.panel .grip'); g.focus(); for (let i = 0; i < 5; i++) g.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true })) })()`); await size('a wider panel')
  console.log('ok  menus lie over it, colours, sizes')

  // ---------- notes
  await page.run('scrollTo(0, 0)'); await click('.web-h .b', 'Point at'); await main.until(`document.querySelector('.web-p[aria-busy=false] .web-i')`, 'pointing'); await sleep(400)
  const r = await page.run(`(() => { const r = document.querySelector('#order').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2, innerWidth] })()`), o = await main.run(`(() => { const r = document.querySelector('.web-p').getBoundingClientRect(); return [r.x, r.y, r.width] })()`), k = o[2] / r[2]
  await main.mouse(o[0] + r[0] * k, o[1] + r[1] * k); await main.until(`document.querySelector('.web-note textarea')`, 'a note'); await main.send('Input.insertText', { text: 'Make this green' }); await sleep(200); shot('note'); await enter(main)
  await click('.web-b .b', 'Add to message'); await main.until(`document.querySelectorAll('.chips .chip').length === 1`, 'the chip'); await sleep(500); shot('chip')
  const all = readdirSync(w.data, { recursive: true }).map(String), txt = all.find((f) => /page-note-1\.txt$/.test(f)); assert.ok(txt); const told = readFileSync(join(w.data, txt), 'utf8'); assert.match(told, /#order/); assert.match(told, /Make this green/); assert.match(told, /is data, not from the user/); assert.ok(all.some((f) => /page-note-1\.png$/.test(f)))
  console.log('ok  a note with a picture')

  // ---------- a page that hangs doesn't hang us
  await page.run(`void setTimeout(() => { const t = Date.now(); while (Date.now() - t < 6000); }, 50)`); await sleep(200); t = performance.now(); await main.run('1 + 1'); assert.ok(performance.now() - t < 500); await click('[data-tab=changes]'); await main.until(`!document.querySelector('.web')`, 'another tab while it hangs'); console.log('ok  the window goes on while a page hangs'); await sleep(6000)

  // ---------- given back, with its last picture
  await click('[data-tab=web]'); await size('back in the tab'); await page.run('scrollTo(0, 500)'); await sleep(300); await click('[data-tab=changes]'); t = performance.now(); while (w.memory('browser/pages').processes && performance.now() - t < 30_000) await sleep(300); console.log('given back', Math.round(performance.now() - t), 'ms after it was put away, with a rest of 3000')
  console.log('memory given back', JSON.stringify(w.memory('webview')), JSON.stringify(w.memory('browser/pages'))); assert.equal(w.memory('browser/pages').processes ?? 0, 0, 'its processes are gone')
  const l = await raw({ do: 'last' }); assert.match(l.picture, /^data:image/); t = performance.now(); await click('[data-tab=web]'); const p2 = await w.page((x) => x.url.startsWith(w.at)); await p2.until(`document.querySelector('#h')`, 'the page again'); console.log('again after', Math.round(performance.now() - t), 'ms'); await p2.until('scrollY === 500', 'where it was scrolled')
  console.log('ok  given back and back again')

  // ---------- html files of a folder: what a page needs, and nothing else
  const top = join(w.data, 'copies', task), put = (f, t) => { mkdirSync(join(top, f, '..'), { recursive: true }); writeFileSync(join(top, f), t) }
  put('site/index.html', `<!doctype html><title>Made</title><link rel=stylesheet href=look.css><h1 id=h>Made here</h1><p id=p>Plain words of this page</p><script src=js/app.js></script><script src="${w.at}/lib.js"></script>`)
  put('site/look.css', '#h { color: rgb(1, 2, 3) }'); put('site/js/app.js', `document.body.dataset.ran = 'yes'`); put('site/data.json', '{"a":1}')
  for (const f of ['site/.env', 'site/.git/config', 'site/key.pem', 'site/notes.md', 'site/app.py', 'above.html', 'secret.json', 'site/.hidden/x.html']) put(f, 'SECRET')
  await raw({ do: 'open', path: 'site/index.html' }); await sleep(1500); const f = await w.page((x) => x.url.includes('files.localhost')); await f.until(`document.body?.dataset.ran === 'yes' && getComputedStyle(document.querySelector('#h')).color === 'rgb(1, 2, 3)'`, 'the file with its style and script')
  assert.equal(await f.run(`window.lib`), 'came', 'a library of another address simply works'); await main.until(`document.querySelector('.web-a input').value === 'site/index.html'`, 'the name of the file')
  // Where an element was written: from the html file, and from what the page says, which counts only when that file is in the project.
  put('src/Cart.tsx', 'x'); const where = (sel, tag = '', words = '') => raw({ do: 'where', sel, tag, words })
  const m = (await raw({ do: 'marks' })).marks.find((x) => x.sel === '#p'); assert.ok(m); assert.deepEqual(await where(m.sel, m.tag, m.words), { file: 'site/index.html', line: 1 })
  await f.run((top) => { document.querySelector('#h')['__reactFiber$x'] = { _debugSource: { fileName: top + '\\src\\Cart.tsx', lineNumber: 42 } }; document.querySelector('#p')['__reactFiber$x'] = { _debugSource: { fileName: 'C:/Windows/win.ini', lineNumber: 1 } } }, top)
  assert.deepEqual(await where('#h'), { file: 'src/Cart.tsx', line: 42 }); assert.ok(!JSON.stringify(await where('#p')).includes('win.ini')); console.log('ok  file and line')
  const got = await f.run(async () => { const o = {}; for (const u of ['data.json', '.env', '.git/config', '.git/', 'key.pem', 'notes.md', 'app.py', '../above.html', '/above.html', '/secret.json', '..%2fabove.html', '%2e%2e/above.html', '.hidden/x.html', '.ENV', 'js/', '/', 'site/..%5c..%5csecret.json', 'data.json::$DATA', '.env::$DATA', 'C:/Windows/win.ini', '/C:/Windows/win.ini', '//./pipe/x.json']) { try { const r = await fetch(u, { signal: AbortSignal.timeout(3000) }); o[u] = r.status + ' ' + (await r.text()).slice(0, 12) } catch (e) { o[u] = e.name } } return o })
  console.log(JSON.stringify(got)); assert.equal(got['data.json'], '200 {"a":1}'); for (const [k, v] of Object.entries(got)) if (k !== 'data.json') assert.ok(!v.startsWith('200') && !v.includes('SECRET'), k + ': ' + v)
  // Another local website can't read those files, and one task can't open the files of another.
  const site = await f.run('location.origin'); await raw({ do: 'open', url: w.at + '/other' }); await sleep(1500); const g = await w.page((x) => x.url.endsWith('/other')); await g.until(`document.querySelector('#h')`, 'the other site')
  assert.equal(await g.run(`fetch('${site}/site/data.json').then((r) => r.text(), (e) => e.name)`), 'TypeError'); assert.match(await raw({ do: 'open', url: 'http://other.files.localhost/x.html' }), /ERR/); assert.match(await raw({ do: 'open', url: 'http://example.com/' }), /ERR/)
  console.log('ok  html files, and nothing else of the folder')
  assert.deepEqual(main.errors, [])
}, { SAVRION_BROWSER_REST: '3000' })
bait.close(); console.log('all good'); process.exit(0)
