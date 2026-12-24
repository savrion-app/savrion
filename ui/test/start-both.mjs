// Scratch: how fast is the start, old against new, on one machine and in turns. Four builds stand beside each other in one folder.
import { until, wait, withEdge } from './edge.mjs'
const rounds = +(process.env.ROUNDS ?? 30), rates = (process.env.RATES ?? '1 4').split(' ').map(Number), all = {}
const mid = (l, q = 0.5) => { const s = l.filter((x) => x != null).sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.floor(s.length * q))] : null }
await withEdge(async (p) => {
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{ const at = window.at = { long: 0 };
    new PerformanceObserver((l) => { for (const e of l.getEntries()) if (at.box == null || e.startTime < at.box) at.long += e.duration }).observe({ type: 'longtask', buffered: true });
    addEventListener('input', (e) => { if (at.letter == null && e.target.matches?.('.start textarea')) requestAnimationFrame(() => { at.letter = performance.now() }) }, true);
    const look = () => { if (at.side == null && document.querySelector('.nav')) at.side = performance.now(); if (document.querySelector('.start:not(.leaving) textarea') === document.activeElement && document.activeElement) at.box = performance.now(); else requestAnimationFrame(look) }; requestAnimationFrame(look) }` })
  // A key every 15 ms from the moment of opening, as somebody who can't wait.
  const start = async (where, keep, rate) => {
    if (keep) { await p.cdp('Page.navigate', { url: 'about:blank' }); await wait(120) }
    await p.cdp('Emulation.setCPUThrottlingRate', { rate }); let on = true
    const keys = (async () => { while (on) { await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'a', text: 'a' }).catch(() => {}); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: 'a' }).catch(() => {}); await wait(15) } })()
    await p.open(where, keep); for (let i = 0; i < 200 && !(await p.run(() => window.at.letter != null)); i++) await wait(25)
    on = false; await keys; await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await wait(150)
    const r = await p.run(() => { const { box, letter, side, long } = window.at, l = performance.getEntriesByType('resource').filter((e) => e.responseEnd <= (box ?? 1e9)); return { first: performance.getEntriesByName('first-contentful-paint')[0]?.startTime ?? null, side, box, letter, long, files: l.length, kB: l.reduce((s, e) => s + e.decodedBodySize, 0) / 1024, names: l.map((e) => e.name.replace(/.*\//, '').replace(/-[\w-]{8}\./, '.') + ' ' + Math.round(e.decodedBodySize / 1024)) } })
    p.errors.length = 0; return r
  }
  const note = (key, r) => { (all[key] ??= []).push(r) }
  await p.size(1200, 800)
  for (const rate of rates) for (let n = 0; n < rounds; n++) for (const v of n % 2 ? ['new', 'old'] : ['old', 'new']) {
    note(`${rate}x first start, demo|${v}`, await start(`${v}-demo/index.html?full`, false, rate))
    await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen'); await wait(600)
    note(`${rate}x next start, real page|${v}`, await start(`${v}/index.html`, true, rate))
    note(`${rate}x next start, demo|${v}`, await start(`${v}-demo/index.html?full`, true, rate))
  }
  for (const k of [...new Set(Object.keys(all).map((k) => k.split('|')[0]))]) {
    console.log(`SUM ${k}`)
    for (const m of ['first', 'side', 'box', 'letter', 'long', 'files', 'kB']) {
      const o = all[k + '|old'].map((r) => r[m]), w = all[k + '|new'].map((r) => r[m]), d = o.map((x, i) => (x != null && w[i] != null ? w[i] - x : null)), f = (l) => `${Math.round(mid(l))} (${Math.round(mid(l, 0.1))}-${Math.round(mid(l, 0.9))})`
      console.log(`SUM   ${m}: old ${f(o)}, new ${f(w)}, new slower by ${f(d)} in ${d.filter((x) => x > 0).length} of ${d.filter((x) => x != null).length} pairs`)
    }
    for (const v of ['old', 'new']) console.log(`FILES ${k} ${v}: ${all[`${k}|${v}`].at(-1).names.join(', ')}`)
  }
})
