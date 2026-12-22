// Right after the start the page is free for your typing: the glass and the icon are drawn beside it, in a worker, and still come.
// Counted, not timed: how often the page itself reads the pixels of a canvas. That took 0.2 to 0.7 seconds in every start of 0.1.1.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const { identifier } = await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `window.reads = []; window.workers = 0
    for (const C of [CanvasRenderingContext2D, OffscreenCanvasRenderingContext2D]) { const f = C.prototype.getImageData; C.prototype.getImageData = function (...a) { window.reads.push(a.slice(2).join('x')); return f.apply(this, a) } }
    window.Worker = class extends Worker { constructor(...a) { super(...a); window.workers++ } }` })
  const start = async () => { await p.size(1440, 900); await p.open('?full'); await until(p, `document.querySelector('.start textarea')`, 'the box'); await until(p, `document.documentElement.dataset.glass !== undefined && document.querySelector('canvas.behind')?.width > 0`, 'the glass'); await wait(3500) }
  /// The background as numbers, a few hundred points of it.
  const back = () => p.run(`(() => { const c = document.querySelector('canvas.behind'), x = new OffscreenCanvas(32, 20).getContext('2d'); x.drawImage(c, 0, 0, 32, 20); return [...x.getImageData(0, 0, 32, 20).data] })()`)
  await start()
  assert.deepEqual(await p.run('window.reads'), [], 'the page reads no canvas by itself at the start')
  assert.ok(await p.run('window.workers') >= 1, 'a worker drew it'); const beside = await back()
  assert.ok(new Set(beside).size > 8, 'there is a picture in it')

  // Without workers, with one that is refused, and with one that breaks: the page draws it itself, and it looks the same.
  let last = identifier
  for (const [what, source] of [['no workers', 'delete window.Worker'], ['a worker is refused', `window.Worker = class { constructor() { throw new DOMException('no', 'SecurityError') } }`],
    ['a worker breaks', `window.Worker = class { postMessage() { setTimeout(() => this.onerror({ preventDefault() {} })) } terminate() {} }`]]) {
    await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier: last })
    last = (await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source })).identifier
    await start(); const here = await back(), off = Math.max(...here.map((v, i) => Math.abs(v - beside[i])))
    assert.ok(off <= 2, `${what}: the picture differs by ${off}`)
  }
  assert.deepEqual(p.errors, [])
  console.log('the start leaves the page free, and the glass is the same')
})
