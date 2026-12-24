// Scratch: does a letter get lost while an attachment is being read? Every key is followed: keydown, beforeinput, input.
import { until, wait, withEdge } from './edge.mjs'
const label = process.env.LABEL, rounds = +(process.argv[2] ?? 30), want = 'First wordsSecond words'
await withEdge(async (p) => {
  const letters = async (t) => { for (const c of t) { await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: c, text: c }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: c }); await wait(30) } }
  for (const [what, enter, attach] of [['typing only', 0, 0], ['an attachment comes', 0, 1], ['Enter, then the attachment', 1, 1]]) {
    let lost = 0
    for (let n = 0; n < rounds; n++) {
      await p.size(1200, 800); await p.open('?full&still'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen'); await until(p, () => document.activeElement?.matches('.start:not(.leaving) textarea'), 'the box')
      await p.run(() => { window.sentNow = []; window.log = []; window.heard = (r) => { if (r.cmd === 'task.start' || r.cmd === 'task.send') sentNow.push(r.args.text) } })
      await p.type('First words')
      if (attach) {
        await p.run(() => {
          const read = FileReader.prototype.readAsDataURL
          FileReader.prototype.readAsDataURL = function (file) { if (file.name !== 'late.txt') return read.call(this, file); FileReader.prototype.readAsDataURL = read; window.finishPaste = () => read.call(this, file) }
          const data = new DataTransfer(); data.items.add(new File(['sample'], 'late.txt', { type: 'text/plain' }))
          document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
        }); await until(p, () => window.finishPaste, 'the attachment on its way')
      }
      await p.run(() => {
        const id = (e) => (e?.closest?.('.box.waits') ? 'next' : e?.closest?.('.dock .box') ? 'chat' : e?.closest?.('.start') ? 'start' : e?.tagName), t0 = performance.now(), at = () => Math.round(performance.now() - t0)
        for (const k of ['keydown', 'beforeinput', 'input', 'blur', 'focus']) addEventListener(k, (e) => log.push(`${at()} ${k[0] === 'k' ? 'K' + e.key : k === 'beforeinput' ? 'b' + e.data : k === 'input' ? '=' + e.target.value?.slice(-6) : k}@${id(e.target)}${e.isTrusted ? '' : '!'}${e.defaultPrevented ? ' stopped' : ''}`), true)
        const d = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value'); Object.defineProperty(HTMLTextAreaElement.prototype, 'value', { ...d, set(v) { if (v !== d.get.call(this)) log.push(`${at()} SET “${String(v).slice(-6)}” over “${d.get.call(this).slice(-6)}”@${id(this)}`); d.set.call(this, v) } })
      })
      await p.cdp('Emulation.setCPUThrottlingRate', { rate: 8 }); if (enter) await p.key('Enter')
      if (attach) setTimeout(() => void p.run(() => { log.push('FILE'); window.finishPaste() }), 250 + (n * 37) % 400)
      await letters('Second words'); await wait(1500); await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await wait(2500)
      const r = await p.run(() => ({ sent: sentNow.join(''), box: [...document.querySelectorAll('.box textarea')].filter((e) => !e.closest('.leaving')).map((e) => e.value).join(''), log: log.join(' | ') }))
      const all = (r.sent + r.box).replace(/\s/g, ''); if (all !== want.replace(/\s/g, '')) { lost++; console.log(`LOST ${label} ${what} round ${n}: sent “${r.sent}” box “${r.box}”\n   ${r.log}`) }
      p.errors.length = 0
    }
    console.log(`SUM ${label} ${what}: letters lost in ${lost} of ${rounds}`)
  }
})
