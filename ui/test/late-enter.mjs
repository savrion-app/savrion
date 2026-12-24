// Enter that has to wait, for the file of the first message or for an attachment: what you type meanwhile is never lost, and nothing goes twice.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const all = 'First wordsSecond words'
await withEdge(async (p) => {
  const letters = async (t) => { for (const c of t) { await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: c, text: c }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: c }); await wait(30) } }
  for (const [what, where] of [['the file', 'new'], ['an attachment', 'new'], ['an attachment', 'chat']]) for (const ms of [200, 400]) for (const rate of [1, 8]) {
    const name = `${where === 'new' ? 'New task' : 'A chat'}, ${what} ${ms} ms late${rate > 1 ? ', a slow computer' : ''}`
    await p.size(1200, 800); if (what === 'the file') p.slow(/follow-start/)
    await p.open('?full&still'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen')
    if (where === 'chat') {
      await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Fix double')).click())
      await until(p, `document.querySelector('.chat .box textarea, .review .bar')`, 'the task')
      await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText.startsWith('Chat'))?.click())
      await until(p, `document.querySelector('.dock .box textarea')`, 'the box'); await p.run(() => document.querySelector('.dock .box textarea').focus())
    } else await until(p, () => document.activeElement?.matches('.start:not(.leaving) textarea'), 'the box')
    await p.run(() => {
      const enqueue = window.queueMicrotask.bind(window), held = []; let hold = true; window.sentNow = []; window.boxThen = []
      window.queueMicrotask = (fn) => { if (hold && window.sentNow.length && String(fn).includes('structuredClone')) held.push(fn); else enqueue(fn) }
      window.heard = (r) => {
        if (r.cmd !== 'task.start' && r.cmd !== 'task.send') return
        window.sentNow.push({ text: r.args.text, files: r.args.files?.length ?? 0 })
        // As soon as this work is done, before the browser can take another letter: is the next box there, empty and with the keyboard?
        enqueue(() => { const e = document.activeElement; window.boxThen.push(`${e.closest('.box.waits') ? 'next box' : e.closest('.dock .box') ? 'box of the chat' : e.closest('.start') ? 'start' : e.tagName}: ${e.value}`) })
      }
      window.answer = () => { hold = false; for (const f of held.splice(0)) enqueue(f) }
    })
    await p.type('First words')
    if (what === 'an attachment') {
      await p.run(() => {
        const read = FileReader.prototype.readAsDataURL
        FileReader.prototype.readAsDataURL = function (file) { if (file.name !== 'late.txt') return read.call(this, file); FileReader.prototype.readAsDataURL = read; window.finishPaste = () => read.call(this, file) }
        const data = new DataTransfer(); data.items.add(new File(['sample'], 'late.txt', { type: 'text/plain' }))
        document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
      })
      await until(p, () => window.finishPaste, 'the attachment on its way')
    }
    await p.cdp('Emulation.setCPUThrottlingRate', { rate })
    await p.key('Enter'); setTimeout(() => { if (what === 'the file') p.slow(); else void p.run(() => window.finishPaste()) }, ms)
    await letters('Second words')
    await until(p, () => window.sentNow.length, `${name}: the first message goes`, 60_000)
    assert.deepEqual(await p.run(() => window.boxThen), [where === 'new' ? 'next box: ' : 'box of the chat: '], `${name}: the next letter goes in the next message`)
    await p.run(() => window.answer()); await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 })
    // Some of the next words may have gone along. The others stand in the box, and together they are whole.
    const rest = all.slice((await p.run(() => window.sentNow[0].text)).length)
    await until(p, `!document.querySelector('.box.waits') && document.querySelector('.dock .box textarea')?.value.trim() === ${JSON.stringify(rest.trim())}`, `${name}: “${rest}” in the box`, 60_000)
    if (rest.trim()) { await p.run(() => document.querySelector('.dock .box textarea').focus()); await p.key('Enter'); await until(p, () => window.sentNow.length > 1, `${name}: the second message goes`, 60_000) }
    // The box saves a moment after the last change. A draft that belongs nowhere never goes away, so this waits long.
    await until(p, () => !Object.entries(localStorage).some(([k, v]) => /^draft:(new|t\d+|interrupted)$/.test(k) && /First|econd|words/.test(v)), `${name}: no draft stays behind`, 60_000)
    const sent = await p.run(() => window.sentNow)
    assert.equal(sent.map((x) => x.text).join('').replaceAll(' ', ''), all.replaceAll(' ', ''), `${name}: every letter goes, once`)
    assert.deepEqual(sent.map((x) => x.files), [what === 'an attachment' ? 1 : 0, 0].slice(0, sent.length), `${name}: the attachment goes once, with the first message`)
    console.log(`${name}: whole (${sent.map((x) => x.text).join(' | ')})`)
  }
})
