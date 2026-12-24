// Scratch: a page with nothing but React. Does a box lose letters when something else is drawn at the same time?
import { mkdirSync, writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'
import { build } from 'vite'
await build({ configFile: false, logLevel: 'warn', define: { 'process.env.NODE_ENV': '"production"' }, build: { outDir: 'node_modules/.demo/assets', emptyOutDir: false, minify: false, lib: { entry: 'test/plain.jsx', formats: ['iife'], name: 'x', fileName: () => 'plain.js' } } })
writeFileSync('node_modules/.demo/plain.html', '<!doctype html><meta charset=utf-8><div id=root></div><script src="/assets/plain.js"></script>'); writeFileSync('node_modules/.demo/assets/late.js', 'export default 1')
await withEdge(async (p) => {
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{ window.log = []; const d = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value'); Object.defineProperty(HTMLInputElement.prototype, 'value', { ...d, set(v) { const was = d.get.call(this); if (v !== was && was) { window.wrote = (window.wrote ?? 0) + 1 } d.set.call(this, v) } }) }` })
  const ways = {
    'nothing else': () => {},
    'a timer draws every ms': () => { window.t = setInterval(() => window.bump(), 1) },
    'a timer changes a store every ms': () => { window.t = setInterval(() => window.store(), 1) },
    'a promise draws, from a timer': () => { window.t = setInterval(() => void Promise.resolve().then(() => window.bump()), 1) },
    'fetches draw when they come': () => { let on = true; window.t = { stop: () => { on = false } }; for (let i = 0; i < 6; i++) void (async () => { while (on) { await fetch('/assets/late.js?' + Math.random()).then((r) => r.text()); window.bump() } })() },
    'imports draw when they come': () => { let on = true; window.t = { stop: () => { on = false } }; for (let i = 0; i < 6; i++) void (async () => { while (on) { await import('/assets/late.js?' + Math.random()); window.bump() } })() },
    'drawn from a listener on the window': () => { window.l = () => window.bump(); addEventListener('input', window.l, true) },
    'drawn in a promise of keydown': () => { window.k = () => void Promise.resolve().then(() => Promise.resolve()).then(() => window.bump()); addEventListener('keydown', window.k, true) },
  }
  for (const rate of [1, 8]) for (const [name, start] of Object.entries(ways)) {
    await p.open('plain.html'); await until(p, () => document.querySelector('input') && window.bump, 'the page'); await p.run(() => document.querySelector('input').focus()); await p.run(start); await p.cdp('Emulation.setCPUThrottlingRate', { rate })
    const all = 400; let lost = 0
    for (let i = 0; i < all; i++) { const c = 'abcdefghij'[i % 10]; await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: c, text: c }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: c }) }
    await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await p.run(() => { if (window.t?.stop) window.t.stop(); else clearInterval(window.t); removeEventListener('input', window.l, true); removeEventListener('keydown', window.k, true) }); await wait(400)
    const r = await p.run(() => ({ box: document.querySelector('input').value.length, heard: window.heard.length, wrote: window.wrote ?? 0 })); lost = all - r.box
    console.log(`SUM plain ${rate}x, ${name}: ${lost} of ${all} letters lost, React wrote over the box ${r.wrote} times, it knows ${r.heard}`)
    p.errors.length = 0
  }
})
