// Scratch: a person who types in the first seconds after start. Nothing is held back and nothing is timed by us.
import { until, wait, withEdge } from './edge.mjs'
const rounds = +(process.env.ROUNDS ?? 100), message = 'Fix the total in the cart, please', query = 'dark mode settings'
await withEdge(async (p) => {
  // Every time React puts an older text over a newer one while you type.
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{ window.asks = []; const qm = window.queueMicrotask; window.queueMicrotask = function (f) { asks.push(performance.now()); return qm.call(window, f) } }` })
  // People don't type evenly: 60 to 180 ms between two keys.
  const type = async (t, seed) => { let i = seed; for (const c of t) { await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: c, text: c }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: c }); await wait(60 + (i = (i * 73 + 41) % 121)) } }
  for (const [where, rate] of [['New task', 1], ['Search', 1], ['New task', 4], ['Search', 4]]) {
    let lost = 0, keys = 0; const at = []
    for (let n = 0; n < (rate === 1 ? rounds : rounds / 2); n++) {
      await p.size(1200, 800); await p.cdp('Emulation.setCPUThrottlingRate', { rate }); await p.open('?full'); await until(p, () => document.activeElement?.matches('.start:not(.leaving) textarea'), 'the box')
      const want = where === 'Search' ? query : message
      if (where === 'Search') { await wait(n * 97 % 2500); await p.key('k', { ctrl: true }); await until(p, () => document.activeElement?.matches('.find-h input'), 'search') }
      const began = await p.run(() => performance.now()); await type(want, n); await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await wait(250)
      const got = await p.run(() => document.activeElement.value ?? ''); keys += want.length
      if (got !== want) { lost++; if (at.length < 4) at.push(`“${got}”, typing began ${Math.round(began)} ms after start`) }
      p.errors.length = 0
    }
    console.log(`SUM natural ${where} ${rate}x: words lost in ${lost} of ${rate === 1 ? rounds : rounds / 2} starts, ${keys} keys${at.length ? ': ' + at.join('; ') : ''}`)
  }
})
