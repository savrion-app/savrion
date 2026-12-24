// Does a window that somebody can see get no frame for seconds when the computer is full? The real window and the hidden test browser,
// at the same time and under the same load: node bench/still/still.mjs <programs> <out>. Only a try-out, never to merge.
import { spawn } from 'node:child_process'
import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs'
import { cpus } from 'node:os'
import { join } from 'node:path'
import { helpers, shop, sleep, str } from '../../ui/test/e2e/lib.mjs'
import { withEdge } from '../../ui/test/edge.mjs'
import { withWindow } from '../../ui/test/window/kit.mjs'

const out = process.argv[3], SECONDS = +(process.env.SECONDS ?? 60); mkdirSync(out, { recursive: true })
const log = (x) => { console.log(x); appendFileSync(join(out, 'still.txt'), x + '\n') }
// Something always moves, so both have a reason to draw. The longest time without a frame, and without a timer.
const watch = `(() => { const s = window.still = { frame: [], timer: [], frames: 0, vis: {} }; let f = performance.now(), t = f; if (window.watching) return 1; window.watching = true
  const go = () => { const n = performance.now(), s = window.still; s.frames++; if (n - f > 100) s.frame.push(Math.round(n - f)); f = n; requestAnimationFrame(go) }; requestAnimationFrame(go)
  setInterval(() => { const n = performance.now(), s = window.still; s.vis[document.visibilityState] = (s.vis[document.visibilityState] ?? 0) + 1; if (n - t > 120) s.timer.push(Math.round(n - t)); t = n }, 20)
  const d = document.createElement('div'); d.style.cssText = 'position:fixed;right:4px;bottom:4px;width:6px;height:6px;background:#888;z-index:9999'; d.animate([{ transform: 'none' }, { transform: 'translateX(-60px)' }], { duration: 900, iterations: Infinity }); document.body.append(d); return 1 })()`
const sum = (x) => { const m = (l) => ({ over100: l.length, over500: l.filter((v) => v > 500).length, over1000: l.filter((v) => v > 1000).length, longest: Math.max(0, ...l) }); return { frames: x.frames, no_frame: m(x.frame), no_timer: m(x.timer), seen: x.vis } }
const burn = (n) => Array.from({ length: n }, () => spawn(process.execPath, ['-e', 'const b = []; for (let i = 0; ; i++) { b[i % 60] = new Array(250000).fill(i) }'], { stdio: 'ignore', windowsHide: true }))
const disk = (n) => Array.from({ length: n }, (_, i) => spawn(process.execPath, ['-e', `const f = require('fs'), b = Buffer.alloc(32e6, 1); for (;;) { f.writeFileSync(${str(join(out, 'fill'))} + ${i}, b); f.readFileSync(${str(join(out, 'fill'))} + ${i}) }`], { stdio: 'ignore', windowsHide: true }))

await withWindow(() => '<!doctype html>', async (w) => {
  const t = helpers(w); await t.engine('away.set', { waits: true }); await t.folder(shop(join(w.top, 'shop')), 'shop')
  await withEdge(async (p) => {
    await p.size(1366, 800); await p.media({ 'prefers-reduced-motion': 'no-preference' }); await p.open('?full'); await sleep(3000)
    const cores = cpus().length; log(`cores ${cores}`)
    for (const [name, n, d] of [['quiet', 0, 0], ['as many programs as cores', cores, 0], ['4 times as many, and the disk', 4 * cores, 4], ['16 times as many, and the disk', 16 * cores, 8], ['quiet again', 0, 0]]) {
      const load = [...burn(n), ...disk(d)]; await sleep(4000); await t.run(watch); await p.run(watch); const s0 = Date.now()
      while (Date.now() - s0 < SECONDS * 1000) { await sleep(1000) }
      const real = sum(await t.run('window.still')), hidden = sum(await p.run('window.still')); for (const x of load) x.kill()
      log(str({ name, real_window: real, test_browser: hidden })); try { if (name === 'quiet') writeFileSync(join(out, 'real.png'), Buffer.from((await t.main.send('Page.captureScreenshot', { format: 'png' })).result.data, 'base64')) } catch { /* only a picture */ }
      await sleep(5000)
    }
  })
}, { SAVRION_POS: undefined }, undefined, { programs: process.argv[2] })
