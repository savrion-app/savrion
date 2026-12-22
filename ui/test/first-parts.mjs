// What the first script leaves out: the icons that the first screens don't draw, and what makes the rows of a chat. A click right after
// the start works all the same, also while those files are still on their way from a slow disk, and no icon ever has an empty place.
// Everything comes from the app's own files. SAVRION_DEMO=<folder> node test/first-parts.mjs, after npm run demo.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

/// Counts, in every frame from the first one, the icons without a drawing and the jumps of what stands on the screen.
function watch() {
  window.empties = new Set(); window.jumps = 0
  new PerformanceObserver((l) => { for (const e of l.getEntries()) window.jumps += e.value }).observe({ type: 'layout-shift', buffered: true })
  const look = () => { for (const e of document.querySelectorAll('svg.i')) if (!e.childNodes.length) window.empties.add(e.closest('[class]:not(svg)')?.outerHTML.slice(0, 160) ?? 'svg'); requestAnimationFrame(look) }
  requestAnimationFrame(look)
}
const LATE = /assets[\\/](icons-more|rows)-[\w-]*\.js$/, only = process.argv[2]

await withEdge(async (p) => {
  await p.size(1440, 900)
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `(${watch})()` })
  const outside = []; p.on('Network.requestWillBeSent', (e) => { if (/^https?:/.test(e.request.url) && !e.request.url.startsWith('http://127.0.0.1:')) outside.push(e.request.url) }); await p.cdp('Network.enable')
  const at = (s, t) => `[...document.querySelectorAll(${JSON.stringify(s)})].find((x) => (x.title || x.getAttribute('aria-label') || x.innerText).trim().startsWith(${JSON.stringify(t)}))`
  const click = async (s, t, right) => {
    await until(p, at(s, t), `${s} ${t}`)
    await p.run(`(() => { const e = ${at(s, t)}, r = e.getBoundingClientRect(); ${right ? `e.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 20, clientY: r.y + 5 }))` : 'e.click()'} })()`)
  }
  const good = async (what) => { await wait(120); assert.deepEqual(await p.run(() => [...window.empties]), [], `${what}: no icon has an empty place`); assert.deepEqual(p.errors, [], what) }
  const rows = `document.querySelectorAll('.chat .row[data-i]').length > 0`
  /// Each of these right after the start, before anything was read ahead: once at once, once while the files are held back.
  const first = {
    chat: [() => click('.nav.task', 'Upgrade to Vite 8'), rows],
    menu: [() => click('.nav.task', 'Upgrade to Vite 8', true), `document.querySelectorAll('.menu .mi svg.i').length > 3`],
    more: [() => click('.side .b', 'More for '), `document.querySelectorAll('.menu .mi svg.i').length > 2`],
    settings: [() => p.key(',', { ctrl: true }), `document.querySelector('.set-find input')`],
    search: [() => p.key('k', { ctrl: true }), `document.querySelector('[role=dialog] input')`],
    overview: [() => click('.side .nav', 'Overview'), `document.querySelector('.views')`],
    automations: [() => click('.side .nav', 'Automations'), `document.querySelector('h1')?.innerText === 'Automations'`],
    model: [() => click('.start .pick', ''), `document.querySelector('.models')`],
    plus: [() => click('.start [data-plus]', ''), `document.getElementById('pmt')`],
    shortcuts: [() => p.key('/', { ctrl: true }), `document.querySelector('[role=dialog] .kbd, [role=dialog] kbd')`],
  }
  for (const [name, [go, there]] of Object.entries(first)) {
    if (only && only !== name) continue
    for (const held of [false, true]) {
      if (held) p.slow(LATE)
      await p.open('?full&still')
      await until(p, `document.querySelector('.start .box textarea') && document.querySelectorAll('.side .nav.task').length > 5`, 'the first screen')
      await good('the first screen')
      const was = await p.run(() => window.jumps)
      await go()
      if (held) { await wait(400); await good(`${name}, on its way`); assert.ok(await p.run(`!!document.querySelector('.side') && document.querySelector('.app').innerText.trim().length > 100`), 'the window never stands empty'); p.slow() }
      await until(p, there, name); await good(name)
      console.log(`ok  ${name}${held ? ', with its files held back' : ', at once'}, jumps ${(await p.run(() => window.jumps) - was).toFixed(4)}, first screen ${was.toFixed(4)}`)
    }
  }
  // The chat you left stands there again at the next start, with its rows. The recording empties what was saved, the app doesn't.
  if (!only || only === 'again') for (const held of [false, true]) {
    await p.open('?full&still'); await click('.nav.task', 'Upgrade to Vite 8'); await until(p, rows, 'a chat')
    await until(p, `localStorage.view?.includes('"chat"') && localStorage.world?.includes(JSON.parse(localStorage.view).task)`, 'kept for the next start')
    const { identifier } = await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: 'Storage.prototype.clear = () => {}' })
    if (held) p.slow(LATE)
    await p.open('?full&still', true); if (held) { await wait(700); await good('the last chat, on its way'); p.slow() }
    await until(p, rows, 'the last chat'); await good('the last chat')
    await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier })
    console.log(`ok  the last chat after a start${held ? ', with its files held back' : ''}, jumps ${(await p.run(() => window.jumps)).toFixed(4)}`)
  }
  assert.deepEqual(outside, [], 'nothing was asked of the internet')
})
