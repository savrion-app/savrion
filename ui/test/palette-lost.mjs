// Scratch: does Search lose what was just typed, and who writes over it?
import { until, wait, withEdge } from './edge.mjs'
const query = 'zxqfreshpalette7341'
await withEdge(async (p) => {
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{ Error.stackTraceLimit = 200; window.log = []; const d = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value'); Object.defineProperty(HTMLInputElement.prototype, 'value', { ...d, set(v) { const was = d.get.call(this); if (v !== was) log.push(Math.round(performance.now()) + ' SET “' + v + '” over “' + was + '” ' + new Error().stack.split('\\n').slice(2, 200).filter((l) => !/recursivelyTraverse|commitMutationEffectsOnFiber/.test(l)).slice(0, 14).map((l) => l.trim().replace(/^at /, '').replace(/\\(?http.*\\/assets\\//, '(')).join(' < ')); d.set.call(this, v) } });
    addEventListener('input', (e) => { log.push(Math.round(performance.now()) + ' input “' + e.target.value + '”'); if (window.between) window.between(e) }, true) }` })
  const round = async (how, rate, n) => {
    await p.size(1440, 900); await p.open('?full&still&accounts&copies'); await until(p, () => document.querySelector('.start [aria-label^="Model:"]')?.innerText.includes('Opus 5.5'), 'new task')
    await p.run(() => document.querySelector('.start textarea').focus()); await p.type('Preserve this private draft'); await until(p, () => localStorage['draft:new']?.includes('Preserve'), 'draft')
    if (how === 'held') p.slow(/settings.*\.js/)
    if (how === 'forced') await p.run(() => { window.between = (e) => { window.between = null; e.target.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true })) } })
    await p.cdp('Emulation.setCPUThrottlingRate', { rate })
    await p.key('k', { ctrl: true }); await until(p, () => document.activeElement?.matches('.find-h input'), 'search')
    let held = 0
    if (how === 'held') { held = p.held(); setTimeout(() => p.slow(), n * 7 % 90) }
    if (how === 'keys') for (const c of query) { await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: c, text: c }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: c }); await wait(20) }
    else { if (how === 'held') await wait(n * 11 % 90); await p.type(query) }
    await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await wait(1200); p.slow()
    const r = await p.run(() => ({ box: document.querySelector('.find-h input')?.value, none: !!document.querySelector('.find-n') && !!document.querySelector('.hit.two'), log: log.join('\n   ') })); p.errors.length = 0
    return { ...r, held }
  }
  for (const [how, rate, rounds] of [['forced', 1, 3], ['at once', 1, 40], ['at once', 8, 40], ['held', 1, 40], ['held', 8, 40], ['keys', 8, 30]]) {
    let lost = 0, other = 0, held = 0, shown = 0
    for (let n = 0; n < rounds; n++) try { const r = await round(how, rate, n); held += r.held > 0; if (r.box !== query) { lost++; if (shown++ < 2) console.log(`LOST ${how} ${rate}x ${n}: “${r.box}”\n   ${r.log.slice(0, 2500)}`) } else if (!r.none) { other++; console.log(`NO RESULT ${how} ${rate}x ${n}, the words are there`) } } catch (e) { console.log(`BROKE ${how} ${rate}x ${n}: ${e.message}`); p.slow(); await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }) }
    console.log(`SUM palette ${how} ${rate}x: words lost in ${lost} of ${rounds}, no result ${other}${how === 'held' ? `, file held in ${held}` : ''}`)
  }
})
