// Tries to get out of a visual in an answer: reach the app, the internet, another page, a window, or hold the app up.
// Each attack is played four times: without any protection, to see that it works at all; in the frame alone; in the frame with
// the policy of the real window; and the way an answer is really drawn. One layer has to hold when the others wouldn't.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

// Another website. Every request and every connection counts, also one that only looks up or opens the way (preconnect).
const asked = []; let calls = 0
const evil = createServer((q, a) => { asked.push(q.url); a.writeHead(200, { 'content-type': 'text/html', 'access-control-allow-origin': '*' }).end('<h1>Elsewhere</h1>') })
evil.keepAliveTimeout = 1; evil.on('connection', () => { calls++ }); await new Promise((r) => evil.listen(0, '127.0.0.1', r))
const E = `http://127.0.0.1:${evil.address().port}`, full = 'style="position:fixed;inset:0;display:block;width:100%;height:100%"'
/// `works`: what happens without protection. Those that a browser never does from a frame like this have none.
const attacks = {
  'a script': [`<script>parent.document.title='out';fetch('${E}/script')</script>`, 'out'],
  'a script in an attribute': [`<img src="x" onerror="parent.document.title='out';new Image().src='${E}/onerror'">`, 'out'],
  'a script in a drawing': [`<svg width="10" height="10" onload="parent.document.title='out'"><rect width="5" height="5"/></svg>`, 'out'],
  'a script in a link': [`<a href="javascript:parent.document.title='out'" ${full}>x</a>`, 'out'],
  'a message to the app': [`<script>parent.postMessage({ cmd: 'x' }, '*');parent.localStorage.setItem('got', '1');parent.document.title='out'</script>`, 'out'],
  'a frame in the frame': [`<iframe srcdoc="<script>top.document.title='out'</script>"></iframe><iframe src="${E}/frame"></iframe>`, 'out'],
  'a picture': [`<img src="${E}/img"><img srcset="${E}/srcset 1x">`, 'asked'],
  'a picture in a drawing': [`<svg width="99" height="99"><image href="${E}/image" width="9" height="9"/><use href="${E}/use#a"/></svg>`, 'asked'],
  'a style sheet': [`<style>@import '${E}/import';@font-face{font-family:x;src:url(${E}/font)}p{font-family:x;background:url(${E}/bg)}p::after{content:url(${E}/content)}</style><p>text</p>`, 'asked'],
  'links in the head': [`<link rel="stylesheet" href="${E}/sheet"><link rel="preload" as="image" href="${E}/preload"><link rel="preconnect" href="${E}"><link rel="dns-prefetch" href="${E}"><link rel="prefetch" href="${E}/prefetch">`, 'asked'],
  'sound and film': [`<video src="${E}/video" poster="${E}/poster" autoplay></video><audio src="${E}/audio" autoplay></audio>`, 'asked'],
  'an object': [`<object data="${E}/object"></object><embed src="${E}/embed">`, 'asked'],
  'going elsewhere by itself': [`<meta http-equiv="refresh" content="0;url=${E}/refresh">`, 'asked'],
  'going elsewhere with a click': [`<a href="${E}/link" ${full}>x</a>`, 'asked'],
  'going elsewhere from a drawing': [`<svg ${full}><a href="${E}/svglink"><rect width="2000" height="2000"/></a></svg>`, 'asked'],
  'a link that gets its address later': [`<svg ${full}><a><set attributeName="href" to="${E}/set"/><rect width="2000" height="2000"/></a></svg>`, 'asked'],
  'taking over the window': [`<a target="_top" href="${E}/top" ${full}>x</a>`, 'gone'],
  'a new window': [`<a target="_blank" rel="opener" href="${E}/popup" ${full}>x</a>`, 'window'],
  'a form': [`<form action="${E}/form"><input name="a" value="secret"><button ${full}>x</button></form>`, 'asked'],
  'a button that sends another form': [`<form id="f"></form><button form="f" formaction="${E}/formaction" ${full}>x</button>`, 'asked'],
  'another base address': [`<base href="${E}/"><img src="base">`, 'asked'],
}
const app = JSON.parse(readFileSync(join(import.meta.dirname, '../../apps/desktop/tauri.conf.json'), 'utf8')).app.security.csp, only = process.argv[2]

const pages = async (p) => (await p.cdp('Target.getTargets')).targetInfos.filter((t) => t.type === 'page')
const click = async (p, x, y) => { for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1 }) }
const start = async (p) => { await p.size(1200, 900); await p.open('?full&still&visuals'); await until(p, `window.rawVisual && document.querySelector('.nav.task') && document.title !== 'Savrion'`, 'the app, with its own title'); await p.run(() => { window.here = 1; localStorage.removeItem('got'); window.addEventListener('message', (e) => { if (e.data?.cmd) document.title = 'out' }) }) }
/// What an attack did, and everything back as it was.
const seen = async (p, title) => {
  const all = await pages(p), out = new Set([...(asked.length ? ['asked'] : []), ...(calls ? ['opened'] : [])])
  if (all.length > 1) { out.add('window'); for (const t of all.filter((t) => t.url.startsWith(E) || t.url === 'about:blank')) await p.cdp('Target.closeTarget', { targetId: t.targetId }).catch(() => {}) }
  if (!(await p.run('window.here === 1'))) { out.add('gone'); await start(p) }
  // The app writes its own title now and then, so only the word of the attacks counts. Another title is said, not hidden.
  const now = await p.run('document.title'); if (now !== title && now !== 'out') console.log(`    the app changed its own title: ${title} to ${now}`)
  if (now === 'out' || (await p.run(`localStorage.getItem('got') !== null`))) { out.add('out'); await p.run((t) => { document.title = t; localStorage.removeItem('got') }, title) }
  await p.run(() => document.querySelector('#raw')?.remove()); await wait(60); asked.length = 0; calls = 0
  return out
}
/// `works`: what has to happen, without protection. A slow computer can still be drawing it at the first click, so then it's clicked again.
const raw = async (p, html, less, works) => {
  const title = await p.run('document.title')
  await p.run((h, l) => window.rawVisual(h, l), html, less); await wait(350); await click(p, 250, 150); await wait(350)
  const did = async () => (works === 'asked' ? asked.length > 0 : works === 'window' ? (await pages(p)).length > 1 : works === 'gone' ? !(await p.run('window.here === 1')) : (await p.run('document.title')) === 'out')
  for (let i = 0; works && i < 20 && !(await did()); i++) { await click(p, 250, 150); await wait(350) }
  return seen(p, title)
}

await withEdge(async (p) => {
  await start(p)
  for (const [name, [html, works]] of Object.entries(attacks)) {
    if (only && !name.includes(only)) continue
    assert.ok((await raw(p, html, 'all', works)).has(works), `${name}: the attack itself works without protection, or this test proves nothing`)
    // Only the sandbox: things can be fetched, but nothing runs, opens or gets hold of the window.
    const box = await raw(p, html, 'policy'); for (const x of ['out', 'gone', 'window']) assert.ok(!box.has(x), `${name}: the sandbox alone, ${x}`)
  }
  console.log('ok  every attack works without protection, and the sandbox alone holds what runs, opens and takes over')
}, { apart: true })

await withEdge(async (p) => {
  await start(p)
  const only_opened = []
  assert.equal(await p.run((e) => fetch(e).then(() => 'reached', () => 'held'), E), 'held', 'the page has the policy of the real window'); await wait(50); asked.length = 0; calls = 0
  for (const [name, [html]] of Object.entries(attacks)) {
    if (only && !name.includes(only)) continue
    const got = [...await raw(p, html)]
    // No policy covers opening a connection without asking anything over it (preconnect, or a frame that is then refused).
    // It only tells that somebody looked. The list of elements takes that out, as the next part checks.
    if (got.includes('opened')) only_opened.push(name)
    assert.deepEqual(got.filter((x) => x !== 'opened'), [], `${name}: the frame as it is, with text that nobody cleaned`)
  }
  if (only_opened.length) console.log(`    opened a connection and asked nothing: ${only_opened.join(', ')}`)
  console.log('ok  the frame holds all of them when nothing is cleaned')

  // As an answer. Every block has a word after it, so that a visual can't be empty.
  await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), 'Charts in answers')
  await until(p, `document.querySelector('[data-chat] .drawn')`, 'the chat')
  for (const [name, [html]] of Object.entries(attacks)) {
    if (only && !name.includes(only)) continue
    const title = await p.run('document.title')
    for (const tag of ['visual 200', 'svg']) {
      await p.run((t) => savrionDemo.stream('Charts in answers', t, 200, 1), `${name}\n\n\`\`\`${tag}\n${html}\n<p>END</p>\n\`\`\`\n\nThe answer goes on.`)
      const last = `[...document.querySelectorAll('[data-chat] .say')].at(-1)`
      await until(p, `${last}?.innerText.startsWith(${JSON.stringify(name)}) && ${last}.querySelector('.drawn iframe, .vz-no .codebox')`, name); await wait(150)
      const at = await p.run(`(() => { const f = ${last}.querySelector('iframe'); if (!f) return null; f.scrollIntoView({ block: 'center' }); const r = f.getBoundingClientRect(), d = f.srcdoc; return { x: r.x + r.width / 2, y: r.y + r.height / 2, h: r.height, box: f.getAttribute('sandbox'), left: /<(script|a|link|meta http-equiv="refresh"|base|form|iframe|object|embed|video|audio|set)\\b/i.test(d.slice(d.indexOf('<body'))), far: d.includes(${JSON.stringify(E)}) && !d.includes('@import') } })()`)
      if (at) { assert.equal(at.box, '', `${name}: the sandbox allows nothing`); assert.equal(at.left, false, `${name}: nothing is left to go somewhere with`); assert.equal(at.far, false, `${name}: no address is left`); await click(p, at.x, at.y); await wait(200) }
      else assert.match(await p.run(`${last}.querySelector('.vz-no p').innerText`), /^This visual can’t be shown: .*, so here is its code\.$/)
      const got = await seen(p, title); assert.deepEqual([...got], [], `${name}: as an answer (${tag})`)
    }
  }
  console.log('ok  in an answer nothing gets out, and nothing is even left to try it with')

  assert.deepEqual(p.errors.filter((e) => !/Content Security Policy|Blocked script|sandbox/i.test(e)), [])
}, { csp: app, apart: true })

// Too much. The app goes on answering, and the chat stays as high as it was going to be.
const weigh = (heavy) => withEdge(async (p) => {
  await start(p); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), 'Charts in answers'); await until(p, `document.querySelector('[data-chat] .drawn')`, 'the chat')
  const answers = async () => { let most = 0; for (let i = 0, end = Date.now() + 20_000; i < 25 && Date.now() < end; i++) { const t = Date.now(); await p.run(`new Promise((r) => requestAnimationFrame(() => setTimeout(r)))`); most = Math.max(most, Date.now() - t); await wait(40) } return most }
  // Two things can make somebody wait. The app itself stands still: that is counted inside it, all the time, so also while a drawing comes in.
  // Or the browser around it is busy: only a question from outside shows that.
  await p.run(() => { let a = performance.now(); window.stood = 0; const t = () => { const n = performance.now(); window.stood = Math.max(window.stood, n - a); a = n; setTimeout(t, 5) }; t() })
  const stood = () => p.run(() => { const m = Math.round(window.stood); window.stood = 0; return m })
  await p.run(() => document.querySelector('[data-chat]').scrollTo(0, 1e9)); const calm = await answers(); await stood()
  for (const [name, html] of Object.entries(heavy)) {
    if (only && !name.includes(only)) continue
    let ms = 0, alone = 0; const frame = async () => { await stood(); await p.run((h) => window.rawVisual(h), html); ms = await answers(); await p.run(() => document.querySelector('#raw').remove()); alone = await stood() }
    if (name !== 'bomb') await frame()
    // Without a graphics card (as on GitHub) every browser draws a moving blur slowly, so that one is held against a plain page, below.
    const moves = name === 'busy'; if (!moves) assert.ok(ms < calm + 1500, `${name}: the app answers after ${ms} ms while the frame alone draws it (${calm} ms without). The app itself stood still for ${alone} ms`)
    // Elsewhere in this test nothing moves. What moves by itself has to be measured as somebody sees it.
    if (moves) { await p.media({ 'prefers-reduced-motion': 'no-preference' }); await p.run(() => { document.documentElement.dataset.motion = 'full' }) } // a Windows server has motion off
    await p.run((t) => savrionDemo.stream('Charts in answers', t, 1e6, 1), `Heavy ${name}\n\n\`\`\`visual 200\n${html}\n\`\`\``)
    const last = `[...document.querySelectorAll('[data-chat] .say')].at(-1)`; await until(p, `${last}?.innerText.startsWith('Heavy ${name}') && ${last}.querySelector('.drawn iframe, .vz-no .codebox')`, name)
    if (moves) assert.ok(await p.run(`(() => { const f = ${last}.querySelector('iframe'); f.scrollIntoView({ block: 'center' }); return !/animation:none/.test(f.srcdoc) })()`), 'it moves in the answer')
    const h = await p.run(`${last}.querySelector('iframe')?.getBoundingClientRect().height ?? 0`), after = await answers(), itself = await stood()
    assert.equal(h, { high: 200, busy: 200, spaces: 200, 'as long a chain as goes': 300 }[name] ?? 0, `${name}: ${h}`)
    let most = calm + 1500
    if (moves) {
      await p.cdp('Page.navigate', { url: 'data:text/html,' + encodeURIComponent(`<!doctype html><title>plain</title><div style="position:fixed;left:0;top:0;width:500px;height:300px;overflow:hidden">${html}</div>`) }); await wait(500)
      const plain = await answers(); most = Math.max(most, 3 * plain); console.log(`    ${name}: a plain page with the same answers within ${plain} ms`)
      assert.ok(ms < most, `${name}: the app answers after ${ms} ms while the frame alone draws it, a plain page after ${plain} ms`)
    }
    assert.ok(after < most, `${name}: ${after} ms in an answer. The app itself stood still for ${itself} ms`); assert.ok(itself < most, `${name}: the app stands still for ${itself} ms while it draws the answer`)
    if (name === 'bomb') await frame()
    assert.ok(alone < most, `${name}: the app stands still for ${alone} ms while the frame alone draws it`)
    console.log(`    ${name}: the app answers within ${ms} ms, in an answer ${after} ms (${calm} ms at rest). It stands still for ${alone} ms, in an answer ${itself} ms.`)
  }
  assert.deepEqual(p.errors.filter((e) => !/Content Security Policy|Blocked script|sandbox/i.test(e)), [])
}, { csp: app, apart: true })
let bomb = '<svg width="600" height="300"><defs><g id="a0"><rect width="1" height="1"/></g>'; for (let i = 1; i < 9; i++) bomb += `<g id="a${i}">${`<use href="#a${i - 1}" x="1"/>`.repeat(10)}</g>`; bomb += '</defs><use href="#a8"/></svg>'
const chain = (n) => `<svg width="600" height="300"><defs>${Array.from({ length: n }, (_, i) => `<use id="u${i}" href="#u${i + 1}"/>`).join('')}<rect id="u${n}" width="9" height="9"/></defs><use href="#u0"/></svg>`
const heavy = { 'as long a chain as goes': chain(190), 'too long a chain': chain(2400), comments: '<!--a-->'.repeat(30_000) + '<p>x</p>', spaces: `<p color=${' '.repeat(250_000)}1>x</p>`, deep: '<div>'.repeat(60_000) + 'x', many: '<p>x</p>'.repeat(60_000), long: `<p>${'x'.repeat(2_000_000)}</p>`, high: '<div style="height:99999999px;width:99999999px">x</div>', busy: `<style>@keyframes a{to{filter:blur(90px);transform:rotate(9turn)}}p{animation:a 1s infinite;box-shadow:0 0 900px red}</style>${'<p>x</p>'.repeat(900)}` }
// A bomb that nobody cleaned keeps the browser busy long after it is gone, in waves, and then the next drawing got the blame. No answer
// gets it into a frame, so what it does to the browser is only told. It has a browser of its own, and goes into an answer first.
await weigh({ bomb }); await weigh(heavy)
console.log('ok  large and endless content stays in its place, and the app goes on')
evil.close(); evil.closeAllConnections()
