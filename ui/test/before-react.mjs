// While you type in Search with New task behind it, the mouse moves over the results. Every letter stays. The examples under the box listen to
// typing too, and must not have anything drawn before React has heard of the letter.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const words = 'dark mode for the settings'
await withEdge(async (p) => {
  const letters = async (t) => { for (const c of t) { await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: c, text: c }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: c }); await wait(15) } }
  await p.size(1200, 800); await p.open('?full&still'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen')
  await until(p, () => document.activeElement?.matches('.start:not(.leaving) textarea') && document.querySelector('.start .fr-ex:not(.away) button'), 'New task with its examples')
  // Once there was a letter in the message box, and it's empty again. Before that, asking the examples changes nothing, so nothing is drawn.
  await letters('x'); await until(p, () => !document.querySelector('.start .fr-ex'), 'the examples are away'); await p.key('Backspace'); await until(p, () => document.querySelector('.start .fr-ex:not(.away) button'), 'they are back')
  await p.key('k', { ctrl: true }); await until(p, () => document.activeElement?.matches('.find-h input') && document.querySelectorAll('.hit').length > 1, 'Search')
  // Right before a letter goes in, the mouse comes over another result. That is drawn a moment later.
  await p.run(() => { window.moved = 0; addEventListener('beforeinput', () => { const h = document.querySelector('.hit:not(.on)'); if (h) { window.moved++; h.dispatchEvent(new PointerEvent('pointermove', { bubbles: true })) } }, true) })
  await letters(words); await wait(300)
  assert.equal(await p.run(() => document.querySelector('.find-h input').value), words, 'every letter is in Search')
  assert.ok(await p.run(() => window.moved) >= 3, `the mouse moved in between: ${await p.run(() => window.moved)}`)
  console.log('Search keeps every letter')

  // The examples still go while you write a message, and come back when the box is empty.
  await p.key('Escape'); await until(p, () => !document.querySelector('.find-h'), 'Search closed'); await p.run(() => document.querySelector('.start textarea').focus())
  await letters('Fix'); await until(p, () => !document.querySelector('.fr-ex:not(.away)'), 'the examples go'); assert.equal(await p.run(() => document.activeElement.value), 'Fix')
  for (let i = 0; i < 3; i++) await p.key('Backspace'); await until(p, () => document.querySelector('.fr-ex:not(.away) button'), 'the examples are back')
  assert.deepEqual(p.errors, []); console.log('the examples go and come as before')
})
