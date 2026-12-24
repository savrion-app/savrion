// Scratch: what comes in, and how often the page draws, in the first seconds after start and while an answer streams.
import { until, wait, withEdge } from './edge.mjs'
await withEdge(async (p) => {
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{ window.asks = []; const qm = window.queueMicrotask; window.queueMicrotask = function (f) { asks.push(performance.now()); return qm.call(window, f) };
    const look = () => { if (!window.boxAt && document.activeElement?.matches?.('.start textarea')) window.boxAt = performance.now(); if (!window.boxAt) requestAnimationFrame(look) }; requestAnimationFrame(look) }` })
  for (const rate of [1, 4]) for (let n = 0; n < 5; n++) {
    await p.cdp('Emulation.setCPUThrottlingRate', { rate }); await p.size(1200, 800); await p.open('?full'); await wait(8000)
    const r = await p.run(() => ({ box: Math.round(window.boxAt), files: performance.getEntriesByType('resource').filter((e) => /\/assets\/.*js/.test(e.name)).map((e) => [e.name.replace(/.*\/assets\//, '').replace(/-[^-]{8}\.js.*/, ''), Math.round(e.responseEnd)]).sort((a, b) => a[1] - b[1]), asks: window.asks }))
    const after = r.files.filter(([, t]) => t > r.box), s = (a, b) => r.asks.filter((t) => t >= r.box + a && t < r.box + b).length
    console.log(`SUM start ${rate}x: box at ${r.box} ms, files before it ${r.files.length - after.length}, after it ${after.length}: ${after.map(([f, t]) => `${f} +${t - r.box}`).join(', ')}`)
    console.log(`SUM draws asked ${rate}x, after the box is there: 0-0.5 s ${s(0, 500)}, 0.5-1 s ${s(500, 1000)}, 1-2 s ${s(1000, 2000)}, 2-4 s ${s(2000, 4000)}, 4-7 s ${s(4000, 7000)}`)
  }
  await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 })
  await p.open('?full'); await until(p, () => document.activeElement?.matches('.start textarea'), 'the box'); await p.type('Fix the total'); await p.key('Enter'); await until(p, `document.querySelector('.chat .box .send[aria-label=Stop]')`, 'the agent works')
  await p.run(() => { window.asks.length = 0; window.from = performance.now() }); await wait(6000)
  console.log(`SUM draws asked while an answer streams, a second: ${await p.run(() => (window.asks.length / ((performance.now() - window.from) / 1000)).toFixed(1))}`)
})
