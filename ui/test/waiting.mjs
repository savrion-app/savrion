// A message that waits stands at the end of the chat as a bubble of yours, and becomes the sent one in place when its turn comes.
// Writes down on every frame how many bubbles with those words there are, where they stand and what they look like.
// node test/waiting.mjs [part]    LOG=1 shows the numbers.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify
const WORDS = 'Keep the old config next to the new one, so that I can compare the two when something breaks'
/// Runs in the page. Every bubble with the words, as the last one before each frame is drawn: where it ends and begins from the bottom
/// of the view, its size, whether it still waits, how well it is seen, and the same element or not.
const watch = (words) => {
  window.film = []; let on = true; const ids = new Map()
  window.cut = () => { on = false; return window.film }
  const look = () => {
    if (!on) return
    const last = new ResizeObserver(() => {
      last.disconnect()
      const b = document.querySelector('[data-chat]'), v = b.getBoundingClientRect()
      const all = [...b.querySelectorAll('.bubble')].filter((x) => x.innerText.trim() === words).map((x) => { const r = x.getBoundingClientRect(); if (!ids.has(x)) ids.set(x, ids.size); return { y: Math.round(r.y - v.y), x: Math.round(r.x), w: Math.round(r.width), h: Math.round(r.height), waits: !!x.closest('.waits'), id: ids.get(x), o: +getComputedStyle(x).opacity } })
      if (on) window.film.push({ t: Math.round(performance.now()), all, view: Math.round(v.height), gap: Math.round(b.scrollHeight - b.scrollTop - b.clientHeight) })
    })
    last.observe(document.querySelector('[data-chat]')); requestAnimationFrame(look)
  }
  requestAnimationFrame(look)
}
const failed = []
await withEdge(async (p) => {
  const open = async (t, q, w = 1366) => { await p.size(1366, 820); await p.open(q); await until(p, `document.querySelector('.nav.task') && document.documentElement.dataset.parts !== undefined`, 'the tasks'); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t); await until(p, `document.querySelector('.row[data-i]') || [...document.querySelectorAll('.review .bar .b')].some((b) => /^Chat/.test(b.innerText))`, 'the task'); await wait(100); await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => /^Chat/.test(b.innerText))?.click()); await until(p, `document.querySelector('.row[data-i]')`, 'the chat'); if (w !== 1366) await p.size(w, 820); await wait(500) }
  const send = async (t, mod) => { await p.run(() => document.querySelector('.box textarea').focus()); await p.type(t); await wait(40); await p.key('Enter', mod) }
  const film = async (f, more = 700) => { await p.run(watch, WORDS); await f(); await wait(more); const all = await p.run('window.cut()'); if (process.env.LOG) { let was; for (const x of all) { const k = str([x.all, x.view]); if (k !== was) console.log(`  ${x.t - all[0].t}: ${k}`); was = k } } return all }
  const waits = () => p.run(() => [...document.querySelectorAll('.waits')].map((q) => q.querySelector('.bubble')?.innerText.trim() ?? q.querySelector('textarea').value))
  const box = () => p.run(() => document.querySelector('.box textarea').value)
  const cancel = (n = 0) => p.run((n) => document.querySelectorAll('.waits [aria-label=Cancel]')[n].click(), n)
  const test = async (name, f) => { if (only && !name.includes(only)) return; p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log('FAIL ' + name + '\n     ' + String(e?.message ?? e).split('\n').slice(0, 12).join('\n     ')) } }
  /// One bubble from the first frame on, the same element, never see-through, and it goes to its place without turning back.
  const steady = (all, why) => {
    const f = all.filter((x) => x.all.length)
    assert.ok(f.length > 5, 'frames'); assert.ok(all.slice(all.indexOf(f[0])).every((x) => x.all.length === 1), why + ': always one')
    assert.equal(new Set(f.map((x) => x.all[0].id)).size, 1, why + ': the same bubble')
    assert.equal(new Set(f.map((x) => `${x.all[0].w} ${x.all[0].h}`)).size, 1, why + ': the same size')
    let dir = 0; for (let i = 1; i < f.length; i++) { const d = f[i].all[0].y - f[i - 1].all[0].y; if (Math.abs(d) < 3) continue; assert.ok(!dir || Math.sign(d) === dir, `${why}: turns back at ${f[i].t - f[0].t} ms, ${str(f.slice(Math.max(0, i - 3), i + 2).map((x) => x.all[0].y))}`); dir = Math.sign(d) }
  }

  const T = 'Upgrade to Vite 8', reads = (apart, end = false) => p.run(`savrionDemo.reads(${str(T)}, ${apart}, ${end})`), none = async () => { while ((await waits()).length) { const n = (await waits()).length; await cancel(0); await until(p, `document.querySelectorAll('.waits').length === ${n - 1}`, 'cancelled'); await p.run(() => document.querySelector('.box textarea').select()); await p.key('Backspace'); await wait(100) } }
  for (const w of [1366, 760]) for (const [how, apart, end] of [['after a step', 0], ['after a step, told in two parts', 40], ['when the turn is done', 30, true]]) await test(`Enter puts it at the end at once, and it is sent in place ${how}, ${w} wide`, async () => {
    await open(T, '?full&still', w); await none(); await wait(400)
    const came = await film(() => send(WORDS))
    // It settles from almost its place; the first frame of that is where it comes in.
    assert.ok(came.find((x) => x.all.length).all[0].waits, 'it waits from the first frame'); assert.deepEqual(await waits(), [WORDS]); assert.ok(came.at(-1).gap < 2, 'the chat follows it')
    assert.equal(new Set(came.flatMap((x) => x.all.map((y) => y.id))).size, 1, 'the same bubble when it has its place in the queue'); assert.ok(came.every((x) => x.all.length < 2), 'never two')
    const y = came.filter((x) => x.all.length).map((x) => x.all[0].y); assert.ok(Math.max(...y) - Math.min(...y) <= 8, 'it comes in where it stays ' + str([...new Set(y)]))
    const went = await film(async () => { await wait(150); await reads(apart, end) }, 500)
    assert.ok(went[0].all[0].waits && !went.at(-1).all[0].waits, 'sent'); steady(went, 'sent')
    // Up to the first words of the agent it stands still: only its colour changes.
    const turn = went.findIndex((x) => !x.all[0].waits), near = went.filter((x) => x.t <= went[turn].t + 250).map((x) => x.all[0].y)
    assert.ok(Math.max(...near) - Math.min(...near) <= 3, 'in place ' + str([...new Set(near)]))
  })
  await test('of two that wait the first is sent, and the other stays where it is', async () => {
    await open(T, '?full&still'); await none(); await send(WORDS); await send('And after that the docs', { alt: true }); await until(p, () => document.querySelectorAll('.waits').length === 2, 'both')
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.waits .q-when')].map((x) => x.innerText.trim())), ['After this step', 'When it’s done']); await wait(400)
    const at = () => p.run(() => [...document.querySelectorAll('.r-me .bubble')].at(-1).getBoundingClientRect().bottom), was = await at()
    const went = await film(() => reads(20), 400); steady(went, 'the first'); assert.deepEqual(await waits(), ['And after that the docs']); assert.ok(Math.abs(await at() - was) < 2, 'the other stays')
    await reads(0); await wait(300); assert.deepEqual(await p.run(() => [...document.querySelectorAll('.r-me .bubble')].map((x) => x.innerText.trim()).slice(-2)), [WORDS, 'And after that the docs']); assert.deepEqual(await waits(), [])
  })
  // Not the boxes but the letters on the screen: the message and the words beside it become small letters, and the middle of what is drawn counts.
  for (const theme of ['dark', 'light']) for (const size of [1, 2]) await test(`what stands beside it is in the middle of the bubble, ${theme}, text ${size * 100}%`, async () => {
    await p.media({ 'prefers-color-scheme': theme }); await open(T, '?full&still', 1366); await none(); await send('Short'); await send('A much longer message, so that the bubble is a lot wider than that'); await send('Two\nlines'); await p.run((n) => { document.documentElement.style.fontSize = n + 'px'; document.activeElement.blur(); dispatchEvent(new Event('resize')) }, size); await wait(700)
    await p.run(() => { for (const q of document.querySelectorAll('.waits')) { const w = document.createTreeWalker(q.querySelector('.bubble'), NodeFilter.SHOW_TEXT); for (let n; (n = w.nextNode());) n.data = n.data.trim() === 'Two\nlines' ? 'xxxx\nxxxx' : 'xxxx'; [...q.querySelector('.q-when').childNodes].find((n) => n.nodeType === 3).data = 'xxxx' } })
    // The chat takes its new heights first.
    const top = () => p.run(() => [...document.querySelectorAll('.waits')].map((q) => q.getBoundingClientRect().y).join()); for (let was, now = await top(), n = 0; n < 4; was = now) { await wait(120); now = await top(); n = now === was ? n + 1 : 0 }
    const spots = await p.run(() => {
      const mid = (e) => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height] }
      const text = (e) => { const r = document.createRange(); r.selectNodeContents(e); const l = [...r.getClientRects()].filter((x) => x.width), t = Math.min(...l.map((x) => x.y)), d = Math.max(...l.map((x) => x.bottom)); return [l.at(-1).x, t, l.at(-1).width, d - t] }
      return [...document.querySelectorAll('.waits')].map((q) => { const w = q.querySelector('.q-when'), l = [...w.childNodes].find((n) => n.nodeType === 3), r = document.createRange(); r.selectNode(l); const o = r.getBoundingClientRect(), x = q.querySelector('[aria-label=Cancel]').getBoundingClientRect(); return { message: text(q.querySelector('.bubble')), words: [o.x, o.y, o.width, o.height], clock: mid(w.querySelector('svg')), x: mid(q.querySelector('[aria-label=Cancel] svg')), gap: q.querySelector('.bubble').getBoundingClientRect().x - x.right, wide: x.width } })
    })
    const pic = await p.shot(), png = pic.toString('base64'); if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/mid-${theme}-${size}.png`, pic)
    const seen = await p.run(async (png, spots) => {
      const i = new Image(); i.src = 'data:image/png;base64,' + png; await i.decode(); const c = new OffscreenCanvas(i.width, i.height).getContext('2d'); c.drawImage(i, 0, 0)
      // How far each point is from the colour around it, and the middle of all that.
      const mid = ([x, y, w, h]) => { const X = Math.floor(x) - 1, Y = Math.floor(y) - 1, W = Math.ceil(w) + 2, H = Math.ceil(h) + 2, d = c.getImageData(X, Y, W, H).data, l = (n) => d[n * 4] + d[n * 4 + 1] + d[n * 4 + 2], bg = l(0); let s = 0, t = 0; for (let n = 0; n < W * H; n++) { const v = Math.abs(l(n) - bg); if (v > 60) { s += v; t += v * (Math.floor(n / W) + .5) } } return Y + t / s }
      if (Math.min(...spots.flatMap((q) => [q.message[2], q.words[2], q.clock[2], q.x[2]])) < 3) throw new Error('nothing to measure ' + JSON.stringify(spots))
      return spots.map((q) => ({ message: mid(q.message), words: mid(q.words), clock: mid(q.clock), x: mid(q.x) }))
    }, png, spots)
    const off = seen.map((q) => ['words', 'clock', 'x'].map((k) => +(q[k] - q.message).toFixed(2))); console.log(`     off the middle (words, clock, x): ${str(off)}, from the bubble ${str(spots.map((q) => +q.gap.toFixed(1)))}, x ${spots[0].wide} px`)
    if (process.env.LOG) console.log(str(spots) + '\n' + str(seen))
    for (const [n, l] of off.entries()) for (const v of l) assert.ok(!Number.isNaN(v) && Math.abs(v) <= .5, `${str(l)} at message ${n + 1}`)
    assert.ok(Math.max(...spots.map((q) => q.gap)) - Math.min(...spots.map((q) => q.gap)) < .1, 'as far from every bubble'); assert.ok(spots[0].wide >= 24, 'easy to hit')
    await p.media({ 'prefers-color-scheme': 'dark' })
  })
  await test('Cancel puts the words back in an empty box, and has Undo when you write something else', async () => {
    await open('Upgrade to Vite 8', '?full&still'); const [a, b] = await waits(); assert.ok(a && b)
    await cancel(0); await until(p, () => document.querySelectorAll('.waits').length === 1, 'gone'); assert.equal(await box(), a); assert.deepEqual(await waits(), [b]); assert.ok(await p.run(() => document.activeElement === document.querySelector('.box textarea')))
    await send(''); await until(p, () => document.querySelectorAll('.waits').length === 2, 'sent again'); assert.deepEqual(await waits(), [a, b])
    await p.type('Something else'); await cancel(0); await until(p, () => [...document.querySelectorAll('.toast .b')].some((x) => x.innerText.startsWith('Undo')), 'Undo'); assert.deepEqual(await waits(), [b]); assert.equal(await box(), 'Something else')
    await p.run(() => [...document.querySelectorAll('.toast .b')].find((x) => x.innerText.startsWith('Undo')).click()); await until(p, () => document.querySelectorAll('.waits').length === 2, 'back'); await wait(500); assert.deepEqual(await waits(), [a, b]); assert.equal(await box(), 'Something else')
  })
  await test('Edit, Send now and Move are under the mouse', async () => {
    await open('Rewrite the hosting guide', '?full&still'); const [x, y] = await p.run(() => { const r = document.querySelector('.waits .bubble').getBoundingClientRect(); return [r.x + 10, r.y + 10] }); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y }); await wait(250)
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.waits')[0].querySelectorAll('.b')].map((b) => { const r = b.getBoundingClientRect(); return b.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)) })), [true, true, true, true])
  })
  await test('scrolled up, one line says how many wait and brings you there', async () => {
    await open('Upgrade to Vite 8', '?full&still'); assert.equal(await p.run(() => document.querySelector('.latest')), null)
    const [x, y] = await p.run(() => { const r = document.querySelector('[data-chat]').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })
    for (let i = 0; i < 4; i++) { await p.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY: -120 }); await wait(60) }
    await until(p, () => document.querySelector('.latest')?.innerText.trim() === '2 waiting', 'the line'); await p.run(() => document.querySelector('.latest').click())
    await until(p, () => !document.querySelector('.latest') && [...document.querySelectorAll('.waits')].at(-1)?.getBoundingClientRect().bottom <= document.querySelector('[data-chat]').getBoundingClientRect().bottom, 'there')
  })
  await test('ten that wait leave room for the agent, and the newest always shows', async () => {
    await open('Upgrade to Vite 8', '?full&still'); for (let i = 1; i < 9; i++) { await send('Message number ' + i); await until(p, `[...document.querySelectorAll('.waits')].some((q) => q.innerText.includes('Message number ${i}'))`, 'number ' + i); await wait(60) }
    await until(p, () => document.querySelector('.q-more')?.innerText.includes('7 more waiting'), 'folded'); assert.equal((await waits()).length, 3)
    await p.run(() => document.querySelector('.q-more').click()); await until(p, () => document.querySelectorAll('.waits').length === 10, 'all ten')
    await p.run(() => document.querySelector('.q-more').click()); await until(p, () => document.querySelectorAll('.waits').length === 3, 'folded again')
  })
  await test('words you are changing are kept when you scroll away', async () => {
    await open('Upgrade to Vite 8', '?full&still'); await p.run(() => document.querySelector('.waits [data-pen]').click()); await until(p, () => document.activeElement?.matches('.waits textarea'), 'the editor'); await p.type(' please')
    await p.run(() => { document.querySelector('[data-chat]').scrollTop = 0 }); await wait(400); assert.match((await waits())[0], / please$/); assert.equal(await box(), '')
  })
})
assert.deepEqual(failed, []); console.log('Waiting messages stand in the chat')
