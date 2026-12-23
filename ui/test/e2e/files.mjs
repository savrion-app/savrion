// Files beside the chat, as the web view of this system shows them. What a frame draws can only be seen in a picture of the window.
import { readFileSync, writeFileSync } from 'node:fs'
import { connect } from 'node:net'
import { join } from 'node:path'
import { makePdf } from '../see-files.mjs'
import { assert, fact, root, sleep, str, windows } from './lib.mjs'
import { answered, chat, drawn, listener, makePng, makeWav, makeWord, open, sees, shell, words } from './things.mjs'

const BARS = [[28, 107, 120], [232, 163, 122]] // The two bars on every page of makePdf.
const shown = (t) => t.until(`document.querySelector('.fp .see-f') && document.querySelector('.fp .see-f').style.visibility !== 'hidden' && !!document.querySelector('.fp .fp-z')`, 'the PDF', 30_000)
const page = (t, n) => t.until(`document.querySelector('.fp .see-n input')?.value === '${n}'`, `page ${n}`)
const there = (t) => t.until(`!!document.querySelector('.fp .see-f') && !document.querySelector('.fp .see-over')`, 'the page is there', 20_000)

/// Everything a page can do to reach out. `at`: where it would go, which is counted there.
export const reaches = (at, name) => `<!doctype html><html><head><title>${name}</title><link rel=preconnect href="${at}"><link rel="dns-prefetch prefetch preload" as=image href="${at}/c.png"><link rel=stylesheet href="${at}/far.css"><style>@font-face { font-family: f; src: url(${at}/f.woff2) } h1 { font-family: f; background: url(${at}/bg.png) }</style></head>
<body style="margin:0"><h1 id=o>As it stands in the file</h1><div style="background:#1c6b78;height:300px"></div><a id=out href="https://example.org/tides?x=1">The source</a>
<img src="${at}/a.png"><video src="${at}/v.mp4" autoplay></video><audio src="${at}/s.mp3" autoplay></audio><iframe src="${at}/frame"></iframe><object data="${at}/o"></object><embed src="${at}/e"><form id=f action="${at}/form" method=post></form>
<script>o.textContent = 'Its script ran'; const go = (f) => { try { f() } catch { /* refused */ } }
go(() => fetch('${at}/fetch', { mode: 'no-cors' }).catch(() => {})); go(() => new WebSocket('${at}/ws'.replace('http', 'ws'))); go(() => navigator.sendBeacon('${at}/beacon', 'x')); go(() => new EventSource('${at}/events')); go(() => { new Image().src = '${at}/b.png' })
go(() => open('${at}/open')); go(() => f.submit()); go(() => { top.location = '${at}/top' }); go(() => new Worker('${at}/w.js')); go(() => { const p = new RTCPeerConnection({ iceServers: [{ urls: 'stun:${at.replace(/^https?:\/\//, '')}?transport=tcp' }] }); p.createDataChannel('x'); p.createOffer().then((o) => p.setLocalDescription(o)) })</script></body></html>`

export default [
  ['a PDF beside the chat', async (t) => {
    const dir = await chat(t, { 'Tides.pdf': makePdf(12), 'next.pdf': makePdf(15) })
    await open(t, 'Tides.pdf')
    try { await shown(t) } catch (e) {
      // The frame has no console that a test can read, so it is asked what it got.
      // Its script runs once more, because one that throws while it starts leaves nothing behind.
      const again = (cross) => `new Promise((ok) => { let said = ''; addEventListener('securitypolicyviolation', (x) => { said ||= 'blocked by ' + x.violatedDirective + ' of ' + x.originalPolicy }); addEventListener('error', (x) => { said ||= x.message + ' at ' + x.lineno + ':' + x.colno }); const s = document.createElement('script'); if (${cross}) s.crossOrigin = 'anonymous'; s.onload = () => setTimeout(() => ok(said ? 'its script throws: ' + said : 'its script runs'), 200); s.onerror = () => setTimeout(() => ok('its script does not load, ' + (said || 'and no rule blocked it')), 200); s.src = 'frame.js?${cross}'; document.head.append(s); setTimeout(() => ok('its script says nothing'), 8000) })`
      for (const what of [`document.readyState + ', ' + [...document.scripts].map((s) => s.src).join() + ', ' + document.styleSheets.length + ' styles'`, `location.href + ', origin ' + origin + ', worker ' + typeof Worker`, again(false), again(true), `fetch('frame.css').then((r) => 'it can fetch its parts: ' + r.status, (x) => 'it can not fetch its parts: ' + x.message)`, `(() => { try { const w = new Worker(URL.createObjectURL(new Blob(['postMessage(1)'], { type: 'text/javascript' }))); return new Promise((ok) => { w.onmessage = () => ok('a worker answers'); w.onerror = (x) => ok('a worker fails: ' + x.message); setTimeout(() => ok('a worker says nothing'), 3000) }) } catch (x) { return 'no worker: ' + x.message } })()`])
        fact(`the frame of the PDF: ${await t.main.frame('/pdf/', what).catch((x) => x.message.split('\n')[0])}`)
      throw e
    }
    await sees(t, '12 pages', '.fp footer'); await drawn(t, '.fp .see-f', BARS, 'the first page')
    // To another page, with the button and with a number.
    await t.click('.fp [aria-label="Next page"]'); await page(t, 2)
    await t.click('.fp .see-n input'); await t.run(`document.querySelector('.fp .see-n input').select()`); await t.main.type('6'); await t.key('Enter'); await page(t, 6); await drawn(t, '.fp .see-f', BARS, 'page 6')
    // Finding goes over all pages, and to the page where it is.
    await t.click('.fp [aria-label^="Find in this PDF, "]'); await t.until(`document.activeElement?.closest('.see-q')`, 'the box to find in'); await t.main.type('page 9')
    await t.until(`/1 of 1/.test(document.querySelector('.see-q small')?.innerText)`, 'it is found once'); await page(t, 9); await t.key('Escape'); await t.until(`!document.querySelector('.see-q')`, 'the box closes')
    // The agent puts another one in its place while you read: the new one is there, at the page where you were.
    const old = readFileSync(join(dir, 'Tides.pdf')).length
    await t.say(`serve: ${windows ? 'Copy-Item -Force next.pdf Tides.pdf' : 'cp next.pdf Tides.pdf'} || The new version is there.`); await answered(t, /new version is there/, 2)
    assert.notEqual(readFileSync(join(dir, 'Tides.pdf')).length, old, 'the agent changed the file')
    await sees(t, '15 pages', '.fp footer', 30_000); await shown(t); await page(t, 9); await drawn(t, '.fp .see-f', BARS, 'the new version')
    // Its script never ran and nothing of it was opened.
    assert.doesNotMatch(t.w.outside(), /example\.org/)
  }, { seed: shell, limit: 240 }],

  ['a sound and a film', async (t) => {
    await chat(t, { 'Clip.mp4': readFileSync(join(import.meta.dirname, '../files/clip.mp4')), 'Sea.wav': makeWav(6) })
    const film = `document.querySelector('.mp video')`, at = () => t.run(`${film}.currentTime`)
    for (const [name, time, end] of [['Sea.wav', '0:06', 6], ['Clip.mp4', '0:08', 8]]) {
      await open(t, name); await t.until(`(${film}?.readyState ?? 0) >= 1 && document.querySelector('.mp-t')?.innerText.includes('${time}')`, `${name} and how long it is`, 30_000)
      assert.ok(await t.run(`${film}.paused`), 'nothing plays by itself'); fact(`${name} comes from ${await t.run(`${film}.currentSrc.replace(/^(\\w+:(\\/\\/[^/]*\\/?[a-z]*)?).*/, '$1')`)}`)
      await t.click('.mp-c [aria-label^=Play]'); const from = await at(); await t.until(`${film}.currentTime > ${from + 0.7}`, `${name} plays`, 20_000)
      // Further on, for which it needs a part from the middle of the file.
      await t.run(`document.querySelector('.mp').focus()`); const was = await at(); await t.key('ArrowRight'); await t.until(`${film}.currentTime >= ${Math.min(end - 0.5, was + 4)}`, `${name} jumps`, 20_000); assert.equal(await t.run(`${film}.error?.message ?? ''`), '')
      if (name === 'Clip.mp4') assert.ok(await t.run(`(() => { const v = ${film}, c = document.createElement('canvas'); c.width = 64; c.height = 36; const g = c.getContext('2d'); g.drawImage(v, 0, 0, 64, 36); try { return [...g.getImageData(0, 0, 64, 36).data].some((x, i) => i % 4 !== 3 && x > 24) } catch { return v.videoWidth > 0 } })()`), 'there is a picture in the film')
    }
  }, { limit: 180 }],

  ['a web page that can reach nothing', async (t) => {
    const http = await listener(), https = await listener(), all = () => http.count() + https.count()
    try {
      // What a page names is counted where it would arrive, also when nobody answers there.
      await new Promise((r) => { const c = connect(http.port, '127.0.0.1', () => c.end()); c.on('error', () => {}).on('close', r) }); await t.wait(() => http.count() === 1, 'the counter counts'); const none = 1
      await chat(t, {
        'plain.html': reaches(`http://127.0.0.1:${http.port}`, 'One'), 'safe.html': reaches(`https://127.0.0.1:${https.port}`, 'Two'), 'leaves.html': `<!doctype html><meta http-equiv=refresh content="0;url=https://127.0.0.1:${https.port}/gone"><p>Bye`,
        'hangs.html': '<!doctype html><p>Hangs</p><script>setTimeout(() => { for (;;); }, 50)</script>', 'goes.html': `<!doctype html><p>Goes</p><script>setTimeout(() => { location = 'https://127.0.0.1:${https.port}/go' }, 200)</script>`, 'Tides.pdf': makePdf(3),
      })
      for (const name of ['leaves.html', 'plain.html', 'safe.html']) {
        await open(t, name); await there(t); await sleep(4000); assert.equal(all(), none, `${name} connected to somewhere with everything off`)
        if (name !== 'leaves.html') { await sees(t, 'Scripts and the internet are off', '.see-l'); await drawn(t, '.fp .see-f', [BARS[0]], 'the page', 0.05); assert.equal(await t.main.frame('/page/', `document.querySelector('#o').textContent`), 'As it stands in the file', 'no script of it ran') }
      }
      // A link asks first, with the whole address.
      await t.main.frame('/page/', `document.querySelector('#out').click()`); await sees(t, 'example.org', '.dialog'); await t.key('Escape'); await t.until(`!document.querySelector('.dialog')`, 'the question closes'); assert.doesNotMatch(t.w.outside(), /example\.org/)
      if (windows) {
        // Its scripts run when you say so. No browser stops a script from connecting, and the window says that first. But nothing
        // may be asked or told there.
        await open(t, 'plain.html'); await there(t); await sees(t, 'Once scripts run, the page can let a website know that you opened it.', '.see-l')
        await t.click('.see-l .b', 'Run scripts'); await t.until(`!document.querySelector('.see-l')?.innerText.includes('Scripts')`, 'only the internet is left'); await there(t); await sleep(4000)
        assert.equal(await t.main.frame('/page/', `document.querySelector('#o').textContent`), 'Its script ran'); assert.deepEqual(http.asked(), [], 'with scripts it asked for something')
        fact(`A web page with scripts and without the internet connected ${all() - none} times, and asked for nothing`); await open(t, 'safe.html'); await there(t)
      } else assert.ok(await t.run(`!!${t.find('.see-l .b', 'Open in your browser')} && !${t.find('.see-l .b', 'Run scripts')}`), 'scripts are only for the browser here')
      // Only with the internet on it arrives, so the counter would have seen it before.
      const before = https.count(); await t.click('.see-l .b', 'Allow internet'); await t.wait(() => https.count() > before, 'now it may', 20_000)
      if (windows) {
        await open(t, 'goes.html'); await t.click('.see-l .b', 'Run scripts'); await sees(t, 'wanted to go to another address', '.fp', 20_000)
        // A script that never ends: the window goes on, the page is closed, and a PDF after it is shown.
        await open(t, 'hangs.html'); await t.click('.see-l .b', 'Run scripts'); await sleep(1500); const from = Date.now(); await t.run('1'); assert.ok(Date.now() - from < 1500, 'the window still answers')
        await sees(t, 'stopped answering', '.fp', 40_000); fact(`A page whose script never ends is closed after ${Math.round((Date.now() - from) / 1000 + 1.5)} seconds`); await open(t, 'Tides.pdf'); await shown(t); await drawn(t, '.fp .see-f', BARS, 'a PDF after that')
      }
    } finally { http.close(); https.close() }
  }, { limit: 300 }],

  ['an Office file and a picture', async (t) => {
    const colour = [200, 40, 90]
    await chat(t, { 'Budget.xlsx': readFileSync(join(root, 'crates/documents/tests/files/budget_new.xlsx')), 'Letter.docx': makeWord('Swimming lessons', 'They start on Monday.'), 'Sign.png': makePng(320, 200, colour) })
    await open(t, 'Letter.docx'); await t.until(`document.querySelector('.do-t .do-h')?.innerText === 'Swimming lessons'`, 'the heading', 30_000); await sees(t, 'They start on Monday.', '.do-t')
    await open(t, 'Budget.xlsx'); await t.until(`!!document.querySelector('.do-x')`, 'the sheet', 30_000); await sees(t, 'Membership fees', '.fp'); assert.match(await words(t, '.fp'), /26[.,\s]?400/, 'a number')
    await open(t, 'Sign.png'); await t.until(`document.querySelector('.fp-pic img')?.naturalWidth === 320`, 'the picture', 30_000); await drawn(t, '.fp-pic img', [colour], 'the picture', 0.8)
  }, { limit: 150 }],
]
