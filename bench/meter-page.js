// Runs in the page of Savrion before its own first script, put there by meter.m or meter.c. `METER` stands above it (speed.mjs).
// It says when things happened, in milliseconds of the clock of the computer, so nothing has to connect first.
(() => {
  if (window !== window.top) return
  const now = () => performance.timeOrigin + performance.now(), tell = (o) => webkit.messageHandlers.savrionMeter.postMessage(JSON.stringify(o)), wrong = []
  addEventListener('error', (e) => wrong.push(String(e.message))); addEventListener('unhandledrejection', (e) => wrong.push(String(e.reason)))
  tell({ page: performance.timeOrigin, script: now() })
  // One thing of our page switched off, to see what it costs (`ours` in speed.mjs). There before the first picture.
  if (METER.css) { const off = new CSSStyleSheet(); off.replaceSync(METER.css); document.adoptedStyleSheets = [...document.adoptedStyleSheets, off] }
  if (METER.quiet) { window.requestIdleCallback = () => 0; window.cancelIdleCallback = () => {} }
  let painted = false
  const paint = (l) => { for (const e of l) if (e.name === 'first-contentful-paint' && !painted) { painted = true; tell({ paint: performance.timeOrigin + e.startTime }) } }
  try { new PerformanceObserver((l) => paint(l.getEntries())).observe({ type: 'paint', buffered: true }) } catch { /* asked for below */ }
  const drawn = (f) => requestAnimationFrame(() => { const c = new MessageChannel(); c.port1.onmessage = f; c.port2.postMessage(0) })
  const box = () => { const e = document.querySelector('.start textarea'); return e && document.activeElement === e && e.checkVisibility() ? e : null }
  const facts = () => ({ wide: innerWidth, high: innerHeight, scale: devicePixelRatio, focus: document.hasFocus(), seen: document.visibilityState, rem: parseFloat(getComputedStyle(document.documentElement).fontSize), files: performance.getEntriesByType('resource').length, elements: document.querySelectorAll('*').length, canvases: [...document.querySelectorAll('canvas')].map((c) => `${c.className} ${c.width}x${c.height}`), wrong })
  const end = () => { paint(performance.getEntriesByType('paint')); tell({ done: now(), facts: facts() })
    // As Quit does: the engine ends too. The window is ended from outside.
    if (METER.stop) window.__TAURI_INTERNALS__.invoke('send', { m: JSON.stringify({ id: 987654, cmd: 'engine.stop', args: {} }) })
  }
  const look = () => {
    const e = box(); if (!e) return void setTimeout(look, 2)
    const had = e.value; tell({ box: now(), had }); if (!METER.type) return void setTimeout(end, 500)
    document.execCommand('insertText', false, 'a')
    const seen = () => {
      if (box()?.value !== had + 'a') return drawn(seen)
      tell({ typed: now() })
      // Gone again, or the next start would begin with a draft.
      setTimeout(() => { const b = box(); b?.select(); document.execCommand('delete'); setTimeout(end, 1500) }, 300)
    }
    drawn(seen)
  }
  // At rest: whether it had the focus while it was measured.
  if (!METER.type) for (const e of ['focus', 'blur']) addEventListener(e, () => tell({ focus: e === 'focus' }))
  // The windows of the zero line have no start screen.
  if (METER.plain) addEventListener('load', () => setTimeout(end, 500)); else look()
})()
