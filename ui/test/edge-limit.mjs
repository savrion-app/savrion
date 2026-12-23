// A browser that hangs ends a test with an error that names the request, and never holds up its whole job. Run with `node test/edge-limit.mjs`.
// It brings its own pages, so it needs no build.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

const pages = {
  '/still.html': '<!doctype html><p>Still here</p>',
  '/frame.html': '<!doctype html><iframe src="/inside.html"></iframe>',
  '/inside.html': '<!doctype html><p>Inside</p>',
  // With `apart` this frame gets a program of its own, as the frames of files and web pages in the app.
  '/apart.html': '<!doctype html><iframe sandbox="allow-scripts" src="/inside.html"></iframe>',
  // Its picture never comes, so this page never says that it has loaded.
  '/endless.html': '<!doctype html><img src="/never.png">',
}
/// One browser each: after a request without an answer it isn't used again.
const more = (q, a, { pathname }) => { if (pathname === '/never.png') return true; if (!pages[pathname]) return false; a.writeHead(200, { 'content-type': 'text/html' }).end(pages[pathname]); return true }
async function hangs(name, page, use, says, apart = false) {
  const how = { more, apart }
  let from
  await assert.rejects(withEdge(async (p) => {
    await p.open(page)
    assert.equal(await p.run(() => new Promise((r) => setTimeout(() => r('slow'), 700))), 'slow', 'what is only slow gets its answer')
    // From here on a second is enough.
    how.limit = 1000; from = Date.now()
    await use(p)
  }, how), (e) => { assert.match(e.message, says, name); return true })
  assert.ok(Date.now() - from < 20_000, `${name}: it ended by itself`); console.log(`ok  ${name}`)
}

await hangs('a request', 'still.html', (p) => p.run('new Promise(() => { /* the tide */ })'), /^Edge gave no answer in 1 s to Runtime\.evaluate new Promise\(\(\) => \{ \/\* the tide \*\/ \}\)$/)
await hangs('a page that keeps computing', 'still.html', async (p) => { await p.run('void setTimeout(() => { for (;;); }, 50)'); await until(p, 'window.harbour', 'the harbour') }, /^Edge gave no answer in 1 s to Runtime\.evaluate .*window\.harbour.*It waited for: the harbour$/)
await hangs('a page that never loads', 'still.html', (p) => p.open('endless.html', true), /^Edge gave no answer in 1 s to the page to load: http:\/\/127\.0\.0\.1:\d+\/endless\.html$/)
await hangs('something in a frame', 'frame.html', async (p) => {
  assert.equal(await p.frame('/inside.html', 'document.body.innerText.trim()'), 'Inside')
  await p.frame('/inside.html', 'new Promise(() => {})')
}, /^Edge gave no answer in 1 s to Runtime\.evaluate in the frame \/inside\.html: new Promise/)
// The same for a frame with a program of its own: it's still there, so nothing else is asked instead.
const program = async (p) => { assert.equal(await p.frame('/inside.html', 'document.body.innerText.trim()'), 'Inside'); assert.ok((await p.cdp('Target.getTargets')).targetInfos.some((t) => t.type === 'iframe' && t.url.endsWith('/inside.html')), 'a program of its own') }
await hangs('something in a frame with its own program', 'apart.html', async (p) => { await program(p); await p.frame('/inside.html', 'new Promise(() => {})') }, /^Edge gave no answer in 1 s to Runtime\.evaluate in the frame \/inside\.html: new Promise/, true)
await hangs('a frame that keeps computing', 'apart.html', async (p) => { await program(p); await p.frame('/inside.html', 'void setTimeout(() => { for (;;); }, 50)'); for (let i = 0; i < 40; i++) { await p.frame('/inside.html', '1').catch((e) => { if (e.hung) throw e }); await new Promise((r) => setTimeout(r, 50)) } }, /^Edge gave no answer in 1 s to \S+ in the frame \/inside\.html: /, true)
// The app writes a file again and puts a new frame in the place of the old one, just after something was asked in the old one.
const how = { more, apart: true }
await withEdge(async (p) => {
  await p.open('apart.html'); await program(p); how.limit = 10_000 // The new frame has to start first, which takes a moment on a busy computer.
  await p.run(() => void setTimeout(() => { const old = document.querySelector('iframe'), fresh = old.cloneNode(); fresh.src = '/inside.html?new'; old.replaceWith(fresh) }, 300))
  assert.equal(await p.frame('/inside.html', `location.search || new Promise(() => {})`), '?new', 'the new frame answers')
  // One that goes away for good is an ordinary error, and the page still answers.
  await p.run(() => void setTimeout(() => document.querySelector('iframe').remove(), 300))
  await assert.rejects(p.frame('/inside.html', 'new Promise(() => {})'), (e) => !e.hung && /no frame at \/inside\.html/.test(e.message)); assert.equal(await p.run('1 + 1'), 2)
}, how)
console.log('ok  a frame that is replaced')
// Tests that ask again and again don't wait for every time: only the first one takes its second.
await hangs('asking again', 'still.html', async (p) => {
  await assert.rejects(p.run('new Promise(() => {})'), /no answer/)
  const t = Date.now(); for (let i = 0; i < 100; i++) await assert.rejects(p.run('1'), /no answer/); assert.ok(Date.now() - t < 900, 'the rest fails at once')
  await p.shot()
}, /no answer in 1 s to Runtime\.evaluate/)
console.log('A browser that hangs ends the test')
