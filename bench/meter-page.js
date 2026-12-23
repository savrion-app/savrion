// Runs in the page of Savrion before its own first script, put there by meter.m or meter.c. `METER` stands above it (speed.mjs).
// It says when things happened, in milliseconds of the clock of the computer, so nothing has to connect first.
(() => {
  if (window !== window.top) return
  // The empty page that can come before that of Savrion. The windows of the zero line have such an address themselves.
  if (!METER.plain && location.protocol === 'about:') return
  const now = () => performance.timeOrigin + performance.now(), tell = (o) => webkit.messageHandlers.savrionMeter.postMessage(JSON.stringify(o)), wrong = []
  addEventListener('error', (e) => wrong.push(String(e.message))); addEventListener('unhandledrejection', (e) => wrong.push(String(e.reason)))
  tell({ page: performance.timeOrigin, script: now() })
  // One thing of our page switched off, to see what it costs (`ours` in speed.mjs). There before the first picture.
  if (METER.css) { const off = new CSSStyleSheet(); off.replaceSync(METER.css); document.adoptedStyleSheets = [...document.adoptedStyleSheets, off] }
  if (METER.still) addEventListener('load', STILL)
  if (METER.quiet) { window.requestIdleCallback = () => 0; window.cancelIdleCallback = () => {} }
  // `asks` in speed.mjs: who asks for a frame, sets a timer or changes the page while the window rests. The first lines of who called are kept.
  const count = {}, asked = (kind) => { const who = String(new Error().stack).split('\n').slice(2, 5).map((l) => l.replace(/https?:\/\/[^/]*|tauri:\/\/[^/]*/g, '')).join(' < '), k = `${kind} ${who}`; count[k] = (count[k] ?? 0) + 1 }
  if (METER.count) {
    for (const name of ['requestAnimationFrame', 'requestIdleCallback', 'setTimeout', 'setInterval', 'queueMicrotask', 'fetch']) { const own = window[name]; if (own) window[name] = function (...a) { asked(name); return own.apply(window, a) } }
    const every = window.setInterval; window.setInterval = (f, ms, ...a) => every(typeof f === 'function' ? (...b) => { count[`interval of ${ms} ms fires`] = (count[`interval of ${ms} ms fires`] ?? 0) + 1; return f(...b) } : f, ms, ...a)
    const port = MessagePort.prototype.postMessage; MessagePort.prototype.postMessage = function (...a) { asked('postMessage'); return port.apply(this, a) }
    const move = Element.prototype.animate; Element.prototype.animate = function (...a) { asked('animate'); return move.apply(this, a) }
    for (const e of ['animationstart', 'animationiteration', 'transitionrun', 'focusin', 'focusout', 'scroll', 'resize', 'visibilitychange']) addEventListener(e, (x) => { const k = `event ${e} ${x.target?.className ?? ''} ${x.animationName ?? x.propertyName ?? ''}`; count[k] = (count[k] ?? 0) + 1 }, true)
  }
  const rests = () => {
    if (METER.blur) setTimeout(() => document.activeElement?.blur(), 2000)
    if (!METER.count) return
    setTimeout(() => {
      const changes = new MutationObserver((l) => { for (const m of l) { const k = `change ${m.type} ${m.attributeName ?? ''} ${m.target.nodeName} ${m.target.className ?? ''}`; count[k] = (count[k] ?? 0) + 1 } })
      changes.observe(document, { subtree: true, childList: true, characterData: true, attributes: true }); for (const k in count) delete count[k]
      setTimeout(() => { const had = { ...count }, active = document.activeElement
        tell({ asks: { count: had, active: active?.nodeName, focus: document.hasFocus(), animations: document.getAnimations().map((a) => `${a.animationName ?? a.constructor.name} ${a.playState} ${a.effect?.target?.className ?? ''}`) } })
      }, METER.count.secs * 1000)
    }, METER.count.from * 1000)
  }
  let painted = false
  const paint = (l) => { for (const e of l) if (e.name === 'first-contentful-paint' && !painted) { painted = true; tell({ paint: performance.timeOrigin + e.startTime }) } }
  try { new PerformanceObserver((l) => paint(l.getEntries())).observe({ type: 'paint', buffered: true }) } catch { /* asked for below */ }
  // `send`: when the list of agents is there, so that a message can go. The button in the box names the model then. The page first shows the
  // list of the last time and forgets it when the engine answers, so the last moment that a name came counts.
  let named = 0, name = ''
  const model = () => /^Model: (.*)\. Setting: /.exec(document.querySelector('[aria-label^="Model: "]')?.ariaLabel ?? '')?.[1].trim() ?? ''
  const watch = () => { const m = model(); if (m && !name) named = now(); if (m !== name) tell({ ['model_' + r(now())]: m }); name = m; setTimeout(watch, 4) }
  const r = Math.round
  if (METER.send) watch()
  const agentsThere = (then) => { const began = now(), wait = () => { if (name && now() - named > 2500 || now() - began > 12_000) { tell({ agents: name ? named : null, model: name }); then() } else setTimeout(wait, 50) }; wait() }
  const drawn = (f) => requestAnimationFrame(() => { const c = new MessageChannel(); c.port1.onmessage = f; c.port2.postMessage(0) })
  const box = () => { const e = document.querySelector('.start textarea'); return e && document.activeElement === e && e.checkVisibility() ? e : null }
  // `rem` is measured: WebView2 names 6 for the font of the page, its smallest one, while 1rem is 1 pixel all the same.
  const facts = () => ({ wide: innerWidth, high: innerHeight, scale: devicePixelRatio, focus: document.hasFocus(), seen: document.visibilityState, rem: (() => { const e = document.createElement('i'); e.style.cssText = 'position:absolute;visibility:hidden;width:100rem'; document.body.append(e); const w = e.getBoundingClientRect().width; e.remove(); return w / 100 })(), files: performance.getEntriesByType('resource').length, elements: document.querySelectorAll('*').length, canvases: [...document.querySelectorAll('canvas')].map((c) => `${c.className} ${c.width}x${c.height}`), wrong })
  const end = () => { paint(performance.getEntriesByType('paint')); tell({ done: now(), facts: facts() }); rests()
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
      const away = () => setTimeout(() => { const b = box(); b?.select(); document.execCommand('delete'); setTimeout(end, 1500) }, 300)
      if (METER.send) agentsThere(away); else away()
    }
    drawn(seen)
  }
  // At rest: whether it had the focus while it was measured.
  if (!METER.type) for (const e of ['focus', 'blur']) addEventListener(e, () => tell({ focus: e === 'focus' }))
  // The windows of the zero line have no start screen.
  if (METER.plain) addEventListener('load', () => setTimeout(end, 500)); else look()
})()
