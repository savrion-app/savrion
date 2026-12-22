(EVENT) => {
  // Hears what goes wrong in a page of WebKit, which has no console that an app can read. Unlike `page.js` this stands in the world
  // of the page itself, because only there is its console. It has nothing of ours: it passes words on. Told in the shape of
  // WebView2, so that `agent.rs` makes the same lines of it.
  const { CustomEvent, JSON, String, Object, Error } = window, send = window.dispatchEvent.bind(window), make = JSON.stringify
  const tell = (name, v) => { try { send(new CustomEvent(EVENT, { detail: make([name, v]) })) } catch { /* the page goes on */ } }
  const word = (x) => {
    try {
      if (typeof x === 'string') return x.slice(0, 1000)
      if (x instanceof Error) return String(x).slice(0, 1000)
      return x !== null && typeof x === 'object' ? Object.prototype.toString.call(x).slice(8, -1) : String(x).slice(0, 1000)
    } catch { return '?' }
  }
  const from = () => {
    // The first line is this script, the next one who called it.
    const m = /((?:https?|savrion-file):\/\/[^\s]+?):(\d+)(?::\d+)?\s*$/m.exec(String(new Error().stack).split('\n').slice(2).join('\n'))
    return m ? { callFrames: [{ url: m[1], lineNumber: m[2] - 1 }] } : undefined
  }
  const call = (type, args) => tell('Runtime.consoleAPICalled', { type, args: args.map((a) => ({ value: word(a) })), stackTrace: from() })
  for (const [name, type] of [['error', 'error'], ['warn', 'warning']]) {
    const real = console[name]
    console[name] = function (...args) { call(type, args); return real.apply(this, args) }
  }
  const assert = console.assert
  console.assert = function (ok, ...args) { if (!ok) call('assert', args.length ? args : ['Assertion failed']); return assert.call(this, ok, ...args) }
  const thrown = (what, url, line) => tell('Runtime.exceptionThrown', { exceptionDetails: { exception: { description: word(what) }, url: url ?? '', lineNumber: line > 0 ? line - 1 : undefined } })
  addEventListener('error', (e) => {
    if (e.target === window) thrown(e.error ?? e.message, e.filename, e.lineno)
    else tell('Log.entryAdded', { entry: { level: 'error', text: 'Failed to load', url: word(e.target?.currentSrc || e.target?.src || e.target?.href || '') } })
  }, true)
  addEventListener('unhandledrejection', (e) => thrown(e.reason))
}
