// The box is drawn again between the moment a letter stands in it and the moment Savrion hears of that letter, as when a file was just read on a
// slow computer. The letter stays. Here every fourth letter gets such a drawing, by a button of the box that is pressed at exactly that moment.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const words = 'Every order gets one key'
await withEdge(async (p) => {
  const letters = async (t) => { for (const c of t) { await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: c, text: c }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: c }); await wait(15) } }
  const box = () => p.run(() => document.activeElement.value)
  for (const where of ['New task', 'a chat']) {
    await p.size(1200, 800); await p.open('?full&still'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen')
    if (where === 'a chat') {
      await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Fix double')).click()); await until(p, `document.querySelector('.review .bar .b, .dock .box textarea')`, 'the task')
      await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText.startsWith('Chat'))?.click()); await until(p, `document.querySelector('.dock .box textarea')`, 'the box'); await p.settled(); await p.run(() => document.querySelector('.dock .box textarea').focus())
    } else await until(p, () => document.activeElement?.matches('.start:not(.leaving) textarea'), 'the box')
    await p.run(() => {
      window.drawn = 0; let n = 0; const el = document.activeElement
      window.between = (e) => { if (e.target === el && ++n % 4 === 2) { window.drawn++; el.closest('.box').querySelector('[aria-label^="Model:"]').click() } }
      addEventListener('input', window.between, true)
    })
    await letters(words); await wait(200)
    assert.ok(await p.run(() => window.drawn) >= 5, `${where}: drawn in between`); assert.equal(await box(), words, `${where}: every letter is still there`)
    // Savrion knows them too: they are in the saved draft, and the box can still be emptied.
    await until(p, () => Object.values(localStorage).includes(JSON.stringify('Every order gets one key')), `${where}: the draft has every letter`)
    await p.run(() => removeEventListener('input', window.between, true)); await p.key('Escape'); await p.run(() => document.querySelector('.start:not(.leaving) .box textarea, .dock .box textarea').focus())
    await p.run(() => document.activeElement.select()); await p.key('Backspace'); await until(p, () => document.activeElement.value === '', `${where}: the box can be emptied`); await wait(500); assert.equal(await box(), '', where)
    console.log(`${where}: every letter stays`)
  }
  // A quote pasted in front of your words, or in an empty box, becomes a card. It leaves the box, and it is in the draft once, also after the next letter.
  for (const own of ['My words', '']) {
    await p.size(1200, 800); await p.open('?full&still'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen'); await until(p, () => document.activeElement?.matches('.start:not(.leaving) textarea'), 'the box')
    if (own) await p.type(own)
    await p.run(() => document.activeElement.setSelectionRange(0, 0)); await p.type('> Why twice?\n\n'); await until(p, () => document.querySelector('.start:not(.leaving) .box').innerText.includes('Why twice?'), 'the card')
    assert.equal(await box(), own, `“${own}”: the quote left the box`)
    await p.run(() => { const e = document.activeElement; e.setSelectionRange(e.value.length, e.value.length) }); await letters('x'); await until(p, () => JSON.parse(localStorage['draft:new'] ?? '""').endsWith('x'), 'the draft')
    assert.equal(await p.run(() => JSON.parse(localStorage['draft:new']).split('Why twice?').length - 1), 1, `“${own}”: the quote is there once`); assert.equal(await box(), own + 'x')
    console.log(`a quote before “${own}”: once`)
  }
})
