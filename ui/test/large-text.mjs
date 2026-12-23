// Text at 200%: the model menu still shows several models, and the card of an agent that isn't signed in keeps its words
// readable with both buttons together. At the normal size both stay as they are.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const grow = async (w, h) => { await p.size(w, h); await p.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 12.5% !important }'; document.head.append(s); dispatchEvent(new Event('resize')) }); await wait(400) }
  const start = async (query, w, h, large) => {
    await p.size(w, h); await p.open(query); await until(p, `document.documentElement.dataset.parts !== undefined`, 'every screen')
    if (large) await p.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 12.5% !important }'; document.head.append(s); dispatchEvent(new Event('resize')) })
    await wait(200)
  }
  for (const [w, h, large] of [[1366, 768, true], [1280, 720, true], [1920, 1080, true], [1440, 900, false], [683, 384, false]]) {
    await start('?full&still', w, h, large)
    await p.run(`document.querySelector('.box [data-shot=pick]').click()`); await until(p, `document.querySelector('.pk-list [role=option]')`, 'the model menu'); await wait(250)
    const m = await p.run(() => { const l = document.querySelector('.pk-list'), r = document.querySelector('.menu.pk').getBoundingClientRect(); return { rows: l.clientHeight / l.querySelector('[role=option]').offsetHeight, top: r.top, bottom: r.bottom, H: innerHeight } })
    assert.ok(m.rows >= 4.5, `${w} x ${h}${large ? ', large text' : ''}: ${m.rows.toFixed(1)} rows`); assert.ok(m.top >= 7 && m.bottom <= m.H - 7, JSON.stringify(m))
    console.log(`ok  model menu, ${w} x ${h}${large ? ', text 200%' : ''}: ${m.rows.toFixed(1)} rows`)
  }
  for (const [w, h, large] of [[1024, 768, true], [800, 600, true], [1366, 768, true], [1440, 900, false], [800, 600, false]]) {
    await start('?full&still&signedout', w, h, large); await until(p, `document.querySelector('.start .first-r')`, 'the card')
    const c = await p.run(() => {
      const r = (e) => e.getBoundingClientRect(), card = r(document.querySelector('.start .first-r')), words = r(document.querySelector('.first-r > span')), b = [...document.querySelectorAll('.first-x .b')].map(r)
      return { share: words.width / card.width, apart: Math.abs(b[0].top + b[0].height / 2 - b[1].top - b[1].height / 2), under: b[0].top >= words.bottom - 1, n: b.length, box: r(document.querySelector('.box')).top - card.bottom }
    })
    assert.equal(c.n, 2); assert.ok(c.apart < 2, `the buttons stand on one line: ${JSON.stringify(c)}`); assert.ok(c.share > (c.under ? .8 : .45), `the words have room: ${JSON.stringify(c)}`); assert.ok(c.box >= 0)
    if (w === 1440) assert.ok(!c.under, 'beside the words where there is room')
    console.log(`ok  sign-in card, ${w} x ${h}${large ? ', text 200%' : ''}: buttons ${c.under ? 'under' : 'beside'} the words`)
  }
  // The question before a first task: its answers are in view at once, over nothing, and the two quiet buttons come when you scroll.
  for (const q of ['getready', 'theirs', 'newscript']) for (const [w, h] of [[620, 800], [1440, 900]]) {
    await start(`?full&copies&${q}`, 1440, 900, false); await until(p, `document.querySelector('.box textarea')`, 'the box'); await p.run(() => document.querySelector('.box textarea').focus()); await p.type('Build a page for orders'); await p.key('Enter')
    await until(p, `document.querySelector('.setup-q .answer')`, 'the question'); await grow(w, h); await until(p, `document.querySelector('.setup-q').getAnimations().length === 0`, 'the card stands still')
    const see = () => p.run(() => { const c = document.querySelector('.setup-q .card'), r = c.getBoundingClientRect(), box = document.querySelector('.dock .box').getBoundingClientRect(), ins = (e) => { const x = e.getBoundingClientRect(); return x.top >= r.top - 1 && x.bottom <= r.bottom + 1 && e.contains(document.elementFromPoint(x.left + x.width / 2, x.top + x.height / 2)) }; return { answers: [...c.querySelectorAll('.answer')].map(ins), acts: [...c.querySelectorAll('.acts .b')].map(ins), over: r.bottom > box.top + 1 || box.bottom > innerHeight + 1 } })
    const a = await see(); assert.ok(a.answers.length > 1 && a.answers.every(Boolean) && !a.over, `${q}, ${w} x ${h}: ${JSON.stringify(a)}`)
    await p.run(() => { const c = document.querySelector('.setup-q .card'); c.scrollTop = 1e6 }); await wait(100); const b = await see(); assert.ok(b.answers.every(Boolean) && b.acts.every(Boolean), `${q}, ${w} x ${h}, at the end: ${JSON.stringify(b)}`)
    console.log(`ok  the question before a task, ${q}, ${w} x ${h}, text 200%: ${a.answers.length} answers in view`)
  }
  // A line that says when an automation starts can take two lines. No letter of the second one is cut off.
  await start('?full&still&autos', 1440, 900, false); await p.run(() => [...document.querySelectorAll('.side .nav')].find((b) => b.innerText.startsWith('Automations')).click()); await until(p, `document.querySelector('.au-sub')`, 'the automations'); await grow(620, 800)
  const s = await p.run(() => [...document.querySelectorAll('.au-sub')].map((e) => { const from = e.getBoundingClientRect().left + parseFloat(getComputedStyle(e, null).marginLeft) * -1; const w = document.createTreeWalker(e, 4), out = []; let two = 0; while (w.nextNode()) { const g = document.createRange(); g.selectNodeContents(w.currentNode); const l = [...g.getClientRects()]; if (l.length > 1) two++; if (l.some((x) => x.width > 0 && x.left < from - .5)) out.push(w.currentNode.data) } return { two, out } }))
  assert.deepEqual(s.flatMap((x) => x.out), [], 'words that lose letters'); assert.ok(s.some((x) => x.two), 'one of them takes two lines'); console.log(`ok  automations, text 200%: no letter is cut off`)
  assert.deepEqual(p.errors, [])
})
