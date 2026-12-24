// Scratch: why does the card of the microphone not come after a press?
import { until, wait, withEdge } from './edge.mjs'
await withEdge(async (p) => {
  const mic = '.box-r .b[aria-label^="Speak your message"]'
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{ window.log = []; const t = () => Math.round(performance.now()) + ' ', nm = (e) => e && e.nodeType === 1 ? e.tagName.toLowerCase() + '.' + String(e.className?.baseVal ?? e.className).slice(0, 30) + (e.ariaLabel ? '[' + e.ariaLabel.slice(0, 20) + ']' : '') : String(e?.nodeName)
    for (const k of ['mousedown', 'mouseup', 'click', 'blur', 'resize', 'focusin']) addEventListener(k, (e) => { const m = document.querySelector('.box-r .b[aria-label^="Speak"]')?.getBoundingClientRect(); log.push(t() + k + ' ' + nm(e.target) + (e.clientX != null ? ' at ' + e.clientX + ',' + e.clientY + ' mic ' + (m ? [m.x, m.y].map(Math.round) : 'none') : '')) }, true)
    new MutationObserver((all) => { for (const r of all) { for (const [w, l] of [['+', r.addedNodes], ['-', r.removedNodes]]) for (const e of l) if (e.nodeType === 1 && (e.matches('.dct-c, .dock, .chat, .box, .mic, .box-r') || e.querySelector('.dct-c, .box-r .mic'))) log.push(t() + w + ' ' + nm(e)) } }).observe(document, { childList: true, subtree: true }) }` })
  for (const [rate, rounds] of [[1, 40], [4, 30], [8, 30]]) {
    let none = 0, shown = 0
    for (let n = 0; n < rounds; n++) try {
      const q = '?full&still&dct=slow'
      await p.size(1440, 900); await p.open(q); await p.run(() => { localStorage.clear(); Storage.prototype.setItem = () => {} }); await p.open(q); await p.cdp('Emulation.setCPUThrottlingRate', { rate })
      await until(p, `document.querySelector('.nav.task, .show-side')`, 'the window'); await wait(300); await p.run(() => { if (!document.querySelector('.nav.task')) document.querySelector('.show-side').click() })
      await until(p, `document.querySelector('.nav.task')`, 'the tasks'); await p.run(() => { log.length = 0; [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Upgrade to Vite 8')).click() })
      await until(p, `document.querySelector('.dock .box textarea')`, 'the chat'); await p.run(() => document.querySelector('.box textarea').focus()); await until(p, `document.querySelector('${mic}')`, 'the microphone')
      const [x, y] = await p.run((s) => { const r = document.querySelector(s).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] }, mic)
      for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
      await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await wait(1800)
      const r = await p.run(() => ({ card: !!document.querySelector('.dct-c:not(.leaving)'), log: log.join('\n   ') })); p.errors.length = 0
      if (!r.card) { none++; if (shown++ < 3) console.log(`NO CARD ${rate}x round ${n}\n   ${r.log.slice(0, 3500)}`) } else if (n === 0) console.log(`good round ${rate}x\n   ${r.log.slice(0, 2500)}`)
    } catch (e) { console.log(`BROKE ${rate}x ${n}: ${e.message}`); await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }) }
    console.log(`SUM mic ${rate}x: no card in ${none} of ${rounds}`)
  }
})
