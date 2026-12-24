// Scratch: who writes the older text over a letter that was just typed?
import { until, wait, withEdge } from './edge.mjs'
const label = process.env.LABEL, rounds = +(process.argv[2] ?? 30), want = 'First wordsSecond words'.replace(/\s/g, '')
await withEdge(async (p) => {
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{ Error.stackTraceLimit = 200; window.log = []; const d = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value'); Object.defineProperty(HTMLTextAreaElement.prototype, 'value', { ...d, set(v) { const was = d.get.call(this); if (v !== was) log.push(Math.round(performance.now()) + ' SET “' + String(v).slice(-7) + '” over “' + was.slice(-7) + '” ' + (was.length > String(v).length ? new Error().stack.split('\\n').slice(2, 200).filter((l) => !/recursivelyTraverse|commitMutationEffectsOnFiber/.test(l)).map((l) => l.trim().replace(/^at /, '').replace(/\\(?http.*\\/assets\\//, '(')).join(' < ') : '')); d.set.call(this, v) } }) }` })
  for (const rate of (process.env.RATES ?? '8').split(' ').map(Number)) { let lost = 0, shown = 0
    for (let n = 0; n < rounds; n++) {
      await p.size(1200, 800); await p.open('?full&still'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen'); await until(p, () => document.activeElement?.matches('.start:not(.leaving) textarea'), 'the box'); await p.type('First words')
      await p.run(() => {
        const read = FileReader.prototype.readAsDataURL
        FileReader.prototype.readAsDataURL = function (file) { if (file.name !== 'late.txt') return read.call(this, file); FileReader.prototype.readAsDataURL = read; window.finishPaste = () => read.call(this, file) }
        const data = new DataTransfer(); data.items.add(new File(['sample'], 'late.txt', { type: 'text/plain' }))
        document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
      }); await until(p, () => window.finishPaste, 'the attachment on its way')
      await p.run(() => { log.length = 0; for (const k of ['keydown', 'input']) addEventListener(k, (e) => log.push(`${Math.round(performance.now())} ${k === 'input' ? '=' + e.target.value?.slice(-7) : 'K' + e.key}`), true) })
      await p.cdp('Emulation.setCPUThrottlingRate', { rate })
      setTimeout(() => void p.run(() => { log.push(Math.round(performance.now()) + ' FILE'); window.finishPaste() }), 60 + (n * 23) % 300)
      for (const c of 'Second words') { await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: c, text: c }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: c }); await wait(process.env.FAST ? 12 : 30) }
      await wait(1200); await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await wait(500)
      const r = await p.run(() => ({ box: document.activeElement.value ?? '', log: log.join('\n   ') })); if (r.box.replace(/\s/g, '') !== want) { lost++; if (shown++ < 3) console.log(`LOST ${label} ${rate}x round ${n}: “${r.box}”\n   ${r.log}`) }
      p.errors.length = 0
    }
    console.log(`SUM ${label} ${rate}x: a letter lost in ${lost} of ${rounds}`)
  }
})
