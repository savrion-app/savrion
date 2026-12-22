// You left a chat at its end, and a long answer came: it opens where that answer begins, not at its end. When everything new fits
// in the view it opens at its end, and a chat that you left higher up opens there. `SHOTS=<folder>` keeps pictures.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

const long = (name) => `${name} begins here.\n\n` + Array.from({ length: 40 }, (_, i) => `Part ${i + 1} of it. ` + 'The total is rounded once, after all the lines are added up. '.repeat(3)).join('\n\n') + `\n\n${name} ends here.`

await withEdge(async (p) => {
  const go = async (t) => { await p.run((t) => [...document.querySelectorAll('.side .nav.task')].find((b) => b.title.startsWith(t)).click(), t); await until(p, `document.querySelector('.title h1')?.innerText.startsWith(${JSON.stringify(t)}) && document.querySelector('[data-chat] .row')`, t); await wait(300) }
  const says = (text) => p.run((x) => window.answered('Where do we round', x), text)
  /// Where the words stand in the view, or null. And how far the view is from the end.
  const at = (words) => p.run((w) => { const b = document.querySelector('[data-chat]'), e = [...b.querySelectorAll('p')].find((x) => x.innerText.includes(w)); return e ? Math.round(e.getBoundingClientRect().top - b.getBoundingClientRect().top) : null }, words)
  const low = () => p.run(() => { const b = document.querySelector('[data-chat]'); return Math.round(b.scrollHeight - b.scrollTop - b.clientHeight) })
  const start = async () => { await p.open('?full&still'); await until(p, `document.querySelectorAll('.side .nav.task').length > 5`, 'the tasks'); await until(p, `document.documentElement.dataset.parts !== undefined`, 'every screen') }
  await p.size(1440, 900)

  for (const theme of ['dark', 'light']) {
    await p.media({ 'prefers-color-scheme': theme })
    await start(); await go('Where do we round'); assert.ok(await low() < 40, 'at the end')
    await go('Fix broken'); await says(long('First')); await go('Where do we round'); await wait(process.env.SHOTS ? 700 : 0)
    if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/news-${theme}.png`, await p.shot())
    const y = await at('First begins here'); assert.ok(y !== null && y >= 20 && y < 200, `the answer begins at the top of the view: ${y}`)
    assert.ok(await low() > 400); assert.ok(await p.run(`document.querySelector('.latest')?.innerText.includes('Latest')`), 'with the way to its end')
    console.log(`ok  ${theme}: a long answer opens where it begins, ${y} px down`)
  }

  // It stays there, also after another look elsewhere, and the way down holds the end again.
  await go('Fix broken'); await go('Where do we round'); const y = await at('First begins here'); assert.ok(y !== null && y < 200, `left there, opened there: ${y}`)
  await p.run(`document.querySelector('.latest').click()`); await wait(500); assert.ok(await low() < 40, 'at the end again')
  await go('Fix broken'); await go('Where do we round'); assert.ok(await low() < 40, 'nothing new: at the end')
  await go('Fix broken'); await says('That is all.'); await go('Where do we round'); assert.ok(await low() < 40, 'a short answer: at the end'); assert.ok(await at('That is all') !== null)
  await go('Fix broken'); await says(long('Second')); await says('And one more thing.'); await go('Where do we round')
  const two = await at('Second begins here'); assert.ok(two !== null && two >= 20 && two < 200, `the first of the new ones: ${two}`)
  console.log('ok  a short one opens at the end, and of several new ones the first one counts')

  // Read halfway: that place counts, whatever came since.
  await p.run(() => { document.querySelector('[data-chat]').scrollTop -= 1500 }); await wait(400)
  const words = await p.run(() => { const b = document.querySelector('[data-chat]').getBoundingClientRect().top; return [...document.querySelectorAll('[data-chat] p')].find((x) => x.getBoundingClientRect().top > b + 60).innerText.slice(0, 12) }), was = await at(words)
  await go('Fix broken'); await says(long('Third')); await go('Where do we round'); const now = await at(words)
  assert.ok(now !== null && Math.abs(now - was) <= 2, `the same place: ${was} then ${now}`)
  console.log('ok  a chat that you left higher up opens there')

  // Left in the middle of an answer: it opens where you stopped seeing it. What you saw folds into other rows, so the numbers can differ a little.
  await start(); await go('Where do we round')
  await p.run((t) => { window.done = window.savrionDemo.settle('Where do we round', t, 5, 0) }, Array.from({ length: 50 }, (_, i) => `Line ${i + 1} of the answer.`).join('\n\n'))
  await until(p, `[...document.querySelectorAll('[data-chat] p')].some((x) => x.innerText.startsWith('Line 6 of'))`, 'some of the answer')
  // Which line was the last one is read in the moment of leaving: the answer goes on meanwhile.
  const left = await p.run(() => { const n = +/^Line (\d+)/.exec([...document.querySelectorAll('[data-chat] p')].findLast((x) => /^Line \d/.test(x.innerText)).innerText)[1]; [...document.querySelectorAll('.side .nav.task')].find((b) => b.title.startsWith('Fix broken')).click(); return n })
  await until(p, `document.querySelector('.title h1')?.innerText.startsWith('Fix broken')`, 'another chat')
  await p.run(() => window.done); await go('Where do we round')
  const top = await p.run(() => { const b = document.querySelector('[data-chat]').getBoundingClientRect().top; return +/^Line (\d+)/.exec([...document.querySelectorAll('[data-chat] p')].find((x) => x.getBoundingClientRect().top > b && /^Line/.test(x.innerText)).innerText)[1] })
  assert.ok(Math.abs(top - left) <= 4, `it goes on around line ${left}: ${top}`); assert.ok(await low() > 200)
  console.log(`ok  left in the middle of an answer: at line ${left}, opens at line ${top}`)

  // Another text size draws the chat again, also while the agent works: nothing is new, so it stays at its end.
  await start(); await go('Upgrade to Vite 8'); await p.size(760, 600); await wait(200)
  await p.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 12.5% !important }'; document.head.append(s); dispatchEvent(new Event('resize')) })
  await wait(500); assert.ok(await low() < 40, `larger text: at the end, ${await low()} px`)
  console.log('ok  another text size leaves the chat at its end')

  // After a restart, with more said meanwhile and the last row you saw part of another one by now: what comes after your message is new.
  await p.size(1440, 420); await start(); await go('Where do we round'); await go('Upgrade to Vite 8'); await go('Where do we round'); await go('Upgrade to Vite 8')
  const kept = await p.run(() => JSON.parse(localStorage.ends)), task = await p.run(() => JSON.parse(localStorage.view).task)
  assert.ok(kept[task]?.[2], 'how a chat ended is kept, with your last message')
  await wait(2500)
  await p.run((t) => { const e = JSON.parse(localStorage.ends); addEventListener('pagehide', () => { e[t][0] = 'gone'; e[t][3] = 0; localStorage.ends = JSON.stringify(e) }) }, task)
  await p.open('?full&still&keep', true); await until(p, `document.querySelector('[data-chat] .row')`, 'the chat after a restart'); await wait(500)
  const me = await p.run(() => { const b = document.querySelector('[data-chat]').getBoundingClientRect().top, l = [...document.querySelectorAll('[data-chat] .r-me')].filter((x) => !x.querySelector('.waits, .q')).at(-1); return l ? Math.round(l.getBoundingClientRect().bottom - b) : null })
  if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/news-restart.png`, await p.shot())
  assert.ok(await low() > 100 && me !== null && Math.abs(me - 60) < 20, `right below your message: ${me}`)
  console.log('ok  after a restart, without the row you left at: below your message')
  assert.deepEqual(p.errors, [])
})
