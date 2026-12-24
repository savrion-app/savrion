// Scratch: does Search lose what was just typed, and who writes over it?
import { until, wait, withEdge } from './edge.mjs'
const query = 'zxqfreshpalette7341'
await withEdge(async (p) => {
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{ Error.stackTraceLimit = 200; window.log = []; const short = (n) => new Error().stack.split('\\n').slice(3, 3 + n).map((l) => l.trim().replace(/^at /, '').replace(/\\(?http.*\\/assets\\//, '(')).join(' < ');
      const qm = window.queueMicrotask; window.queueMicrotask = function (f) { log.push(performance.now().toFixed(1) + ' ASKS during ' + (window.event ? window.event.type : 'nothing') + ' ' + short(16)); return qm.call(window, f) };
      for (const k of ['keydown', 'beforeinput', 'input']) for (const c of [true, false]) addEventListener(k, () => log.push(performance.now().toFixed(1) + ' ' + k + (c ? ' first' : ' last')), c); const d = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value'); Object.defineProperty(HTMLInputElement.prototype, 'value', { ...d, set(v) { const was = d.get.call(this); if (v !== was) log.push(Math.round(performance.now()) + ' SET “' + v + '” over “' + was + '” ' + new Error().stack.split('\\n').slice(2, 200).filter((l) => !/recursivelyTraverse|commitMutationEffectsOnFiber/.test(l)).slice(0, 14).map((l) => l.trim().replace(/^at /, '').replace(/\\(?http.*\\/assets\\//, '(')).join(' < ')); d.set.call(this, v) } });
    addEventListener('input', (e) => { log.push(Math.round(performance.now()) + ' input “' + e.target.value + '”'); if (window.between) window.between(e) }, true) }` })
  const round = async (how, rate, n) => {
    await p.size(1440, 900); await p.open('?full&still&accounts&copies'); await until(p, () => document.querySelector('.start [aria-label^="Model:"]')?.innerText.includes('Opus 5.5'), 'new task')
    await p.run(() => document.querySelector('.start textarea').focus()); await p.type('Preserve this private draft'); await until(p, () => localStorage['draft:new']?.includes('Preserve'), 'draft')
    if (how === 'held') p.slow(/settings.*\.js/)
    if (how === 'forced') await p.run(() => { window.between = (e) => { window.between = null; e.target.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true })) } })
    await p.cdp('Emulation.setCPUThrottlingRate', { rate })
    await p.key('k', { ctrl: true }); await until(p, () => document.activeElement?.matches('.find-h input'), 'search')
    let held = 0
    if (how === 'held') { held = p.held(); { const at = performance.now() + 11 + (n * 61 % 80) / 10; void (async () => { while (performance.now() < at) await new Promise((f) => setImmediate(f)); p.slow() })() } }
    if (how === 'keys') for (const c of query) { await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: c, text: c }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: c }); await wait(20) }
    else { if (how === 'held') await wait(20); await p.type(query) }
    await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await wait(450); p.slow()
    const r = await p.run(() => ({ box: document.querySelector('.find-h input')?.value, none: !!document.querySelector('.find-n') && !!document.querySelector('.hit.two'), log: (() => { const i = log.findIndex((l) => l.includes(' SET ') && l.includes('updateInput')); return (i < 0 ? log.slice(-14) : log.slice(Math.max(0, i - 12), i + 5)).join('\n   ') })() })); p.errors.length = 0
    return { ...r, held }
  }
  for (const [how, rate, rounds] of [['held', 1, 240], ['keys', 8, 60]]) {
    const hits = []; let lost = 0, other = 0, held = 0, shown = 0
    for (let n = 0; n < rounds; n++) try { const r = await round(how, rate, n); held += r.held > 0; if (n < 2 && how === 'held') console.log(`WHOLE ${how} ${n}\n   ${r.log.slice(0, 9000)}`); if (r.box !== query) { lost++; hits.push(11 + (n * 61 % 80) / 10); if (shown++ < 4) console.log(`LOST ${how} ${rate}x ${n}: “${r.box}”\n   ${r.log.slice(0, 9000)}`) } else if (!r.none) { other++; console.log(`NO RESULT ${how} ${rate}x ${n}, the words are there`) } } catch (e) { console.log(`BROKE ${how} ${rate}x ${n}: ${e.message}`); p.slow(); await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }) }
    console.log('SUM lost with the file at ms: ' + hits.join(' ')); console.log(`SUM palette ${how} ${rate}x: words lost in ${lost} of ${rounds}, no result ${other}${how === 'held' ? `, file held in ${held}` : ''}`)
  }
})
