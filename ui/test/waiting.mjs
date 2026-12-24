// A message that waits stands at the end of the chat as a bubble of yours, and becomes the sent one in place when its turn comes.
// Writes down on every frame how many bubbles with those words there are, where they stand and what they look like.
// node test/waiting.mjs [part]    LOG=1 shows the numbers, SLOW=4 is a processor that many times slower.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { till, until, wait, withEdge } from './edge.mjs'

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
  if (process.env.SLOW) await p.cdp('Emulation.setCPUThrottlingRate', { rate: +process.env.SLOW })
  const open = async (t, q, w = 1366, keep = false) => { await p.size(1366, 820); await p.open(q, keep); await until(p, `document.querySelector('.nav.task') && document.documentElement.dataset.parts !== undefined`, 'the tasks'); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t); await until(p, `document.querySelector('.row[data-i]') || [...document.querySelectorAll('.review .bar .b')].some((b) => /^Chat/.test(b.innerText))`, 'the task'); await wait(100); await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => /^Chat/.test(b.innerText))?.click()); await until(p, `document.querySelector('.row[data-i]')`, 'the chat'); if (w !== 1366) await p.size(w, 820); await wait(500) }
  const send = async (t, mod) => { await p.run(() => document.querySelector('.box textarea').focus()); await p.type(t); await wait(40); await p.key('Enter', mod) }
  const film = async (f, more = 700) => { await p.run(watch, WORDS); await f(); await wait(more); const all = await p.run('window.cut()'); if (process.env.LOG) { let was; for (const x of all) { const k = str([x.all, x.view]); if (k !== was) console.log(`  ${x.t - all[0].t}: ${k}`); was = k } } return all }
  const waits = () => p.run(() => [...document.querySelectorAll('.waits')].map((q) => q.querySelector('.bubble')?.innerText.trim() ?? q.querySelector('textarea').value))
  const box = () => p.run(() => document.querySelector('.box textarea').value)
  // Off for a moment, until the engine has the message.
  const cancel = async (n = 0) => { await until(p, `(() => { const b = document.querySelectorAll('.waits [aria-label=Cancel]')[${n}]; return b && !b.disabled && b.ariaDisabled !== 'true' })()`, 'a Cancel that works'); await p.run((n) => document.querySelectorAll('.waits [aria-label=Cancel]')[n].click(), n) }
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
    await p.type('Something else'); await cancel(0); await until(p, () => [...document.querySelectorAll('.toast .b')].some((x) => x.innerText.startsWith('Undo')), 'Undo')
    // The words at the bottom come with the answer of the engine, the chat follows with the next frame.
    await until(p, () => document.querySelectorAll('.waits').length === 1, 'gone'); assert.deepEqual(await waits(), [b]); assert.equal(await box(), 'Something else')
    await p.run(() => [...document.querySelectorAll('.toast .b')].find((x) => x.innerText.startsWith('Undo')).click()); await until(p, () => document.querySelectorAll('.waits').length === 2, 'back'); await wait(500); assert.deepEqual(await waits(), [a, b]); assert.equal(await box(), 'Something else')
  })
  const put = async (title, ...texts) => { await p.run(() => document.querySelector('.q-more[aria-expanded=true]')?.click()); await p.run((t, l) => { window.asked = []; window.heard = (r) => { if (/^(task\.(send|answer|unqueue|continue)|queue\.)/.test(r.cmd)) window.asked.push(r) }; savrionDemo.wait(t, ...l) }, title, texts); await until(p, `document.querySelectorAll('.waits').length === ${Math.min(texts.length, texts.length > 4 ? 3 : 9)}`, 'they wait') }
  const toasts = () => p.run(() => [...document.querySelectorAll('.toast')].map((x) => x.querySelector('span[dir]').innerText)), undo = () => p.run(() => [...document.querySelectorAll('.toast .b')].find((x) => x.innerText.startsWith('Undo')).click()), left = (n) => until(p, `document.querySelectorAll('.waits').length === ${n}`, n + ' wait'), clear = async () => { await p.run(() => { const e = document.querySelector('.box textarea'); e.focus(); e.select() }); await p.key('Backspace'); await wait(60) }
  await test('several cancelled together have one Undo, which brings all of them back in their order', async () => {
    await open(T, '?full&still'); await put(T, 'A', 'B', 'C', 'D')
    await cancel(0); await left(3); assert.equal(await box(), 'A'); await cancel(1); await left(2); assert.deepEqual(await toasts(), ['2 messages cancelled']); await cancel(0); await left(1); assert.deepEqual(await toasts(), ['3 messages cancelled']); assert.deepEqual(await waits(), ['D'])
    await undo(); await left(4); await wait(300); assert.deepEqual(await waits(), ['A', 'B', 'C', 'D']); assert.equal(await box(), '', 'A isn’t there twice')
    // What you changed since then stays in the box, and is not a message as well.
    await cancel(0); await left(3); await p.type(' and more'); await cancel(0); await left(2); assert.deepEqual(await toasts(), ['Message cancelled']); await undo(); await left(3); assert.deepEqual(await waits(), ['B', 'C', 'D']); assert.equal(await box(), 'A and more')
  })
  await test('cancelled words are still there with the arrow up when the Undo is gone', async () => {
    await open(T, '?full&still'); await put(T, 'A', 'B', 'C'); await p.run(() => document.querySelector('.box textarea').focus()); await p.type('My own'); await cancel(0); await left(2); await cancel(0); await left(1); assert.deepEqual(await toasts(), ['2 messages cancelled'])
    await p.run(() => document.querySelector('.toast [aria-label=Close]').click()); await until(p, () => !document.querySelector('.toast'), 'no toast'); await clear()
    await p.key('ArrowUp'); assert.equal(await box(), 'B'); await p.key('ArrowUp'); assert.equal(await box(), 'A'); await p.key('ArrowDown'); assert.equal(await box(), 'B')
    // Also in a new window.
    await clear(); await wait(500); await open(T, '?full&still&keep', 1366, true); await p.run(() => document.querySelector('.box textarea').focus())
    // The demo writes its own messages again when it opens, so those can stand before or between them.
    const l = []; for (let i = 0; i < 6; i++) { await p.key('ArrowUp'); l.push(await box()) } assert.ok(l.includes('B') && l.indexOf('A') > l.indexOf('B'), str(l))
  })
  await test('with folded messages one lands where you let it go', async () => {
    await open(T, '?full&still')
    const all = async () => { if (await p.run(() => document.querySelector('.q-more')?.getAttribute('aria-expanded') === 'false')) { await p.run(() => document.querySelector('.q-more').click()); await wait(200) } return (await waits()).join('') }
    const drop = async (n, to, below) => {
      await p.run(() => { if (document.querySelector('.q-more[aria-expanded=true]')) document.querySelector('.q-more').click() }); await wait(200)
      const spot = (n) => p.run((n) => { const r = document.querySelectorAll('.waits .bubble')[n].getBoundingClientRect(); return [r.x + r.width / 2, r.y, r.bottom] }, n), [hx, hy] = await spot(n), mouse = (type, x, y, buttons = 1) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' && !buttons ? 'none' : 'left', buttons, clickCount: 1 })
      await mouse('mouseMoved', hx, hy + 8, 0); await wait(250); const [x, y] = await p.run((n) => { const r = document.querySelectorAll('.waits')[n].querySelector('.grab').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] }, n), [, a, b] = await spot(to)
      await mouse('mousePressed', x, y); await mouse('mouseMoved', x, y + (to > n ? 6 : -6)); await mouse('mouseMoved', x, below ? b + 6 : a - 6); await wait(80); const during = (await waits()).join(''); await mouse('mouseReleased', x, below ? b + 6 : a - 6, 0); await wait(350); return [during, (await waits()).join('')]
    }
    await put(T, 'A', 'B', 'C', 'D', 'E', 'F'); assert.equal((await waits()).join(''), 'ABF')
    assert.deepEqual(await drop(0, 2, true), ['BFA', 'BCA'], 'below the newest it is the last'); assert.equal(await all(), 'BCDEFA')
    await put(T, 'A', 'B', 'C', 'D', 'E', 'F'); assert.deepEqual(await drop(0, 1, true), ['BAF', 'BAF'], 'below the second it is the second'); assert.equal(await all(), 'BACDEF')
    await put(T, 'A', 'B', 'C', 'D', 'E', 'F'); assert.deepEqual(await drop(2, 0, false), ['FAB', 'FAE'], 'above the first it is the first'); assert.equal(await all(), 'FABCDE')
    await put(T, 'A', 'B', 'C', 'D', 'E', 'F'); await drop(2, 2, true); assert.equal(await all(), 'ABCDEF', 'in its own place nothing changes')
  })
  await test('one that you drag above the first is the first, also while the others still slide', async () => {
    await open(T, '?full&still'); await put(T, 'A', 'B', 'C', 'D', 'E', 'F'); await p.settled(); const mouse = (type, x, y, buttons = 1) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: buttons ? 'left' : 'none', buttons, clickCount: 1 })
    const order = async () => (await waits()).join(''), [hx, hy, top] = await p.run(() => { const [a, b] = [...document.querySelectorAll('.waits .bubble')].map((x) => x.getBoundingClientRect()); return [b.x + b.width / 2, b.y + 8, a.y] })
    await mouse('mouseMoved', hx, hy, 0); await wait(250); const [x, y] = await p.run(() => { const r = document.querySelectorAll('.waits')[1].querySelector('.grab').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })
    // The first one makes room in a moment. Every row that slides stops at the start of its way, however slow this computer is.
    await p.run(() => { const was = Element.prototype.animate, slid = window.slid = []; Element.prototype.animate = function (...a) { const r = was.apply(this, a); if (this.matches('.row')) { r.pause(); slid.push(r) } return r }; window.unslide = () => { Element.prototype.animate = was; for (const a of slid) a.play() } })
    await mouse('mousePressed', x, y); await mouse('mouseMoved', x, top - 5); assert.equal(await order(), 'BAF')
    // There it stands above the mouse, and you move on.
    const stopped = await p.run(() => window.slid.length), mid = await p.run(() => { const r = document.querySelectorAll('.waits')[1].getBoundingClientRect(); return r.y + r.height / 2 })
    assert.ok(stopped > 0 && mid < top - 6, `it slides from above the mouse: ${str([stopped, mid, top])}`); await mouse('mouseMoved', x, top - 6); assert.equal(await order(), 'BAF', 'still the first')
    await p.run(() => window.unslide()); await mouse('mouseReleased', x, top - 6, 0); await wait(350)
    await p.run(() => { if (document.querySelector('.q-more')?.getAttribute('aria-expanded') === 'false') document.querySelector('.q-more').click() }); await until(p, () => document.querySelectorAll('.waits').length === 6, 'all of them'); assert.equal(await order(), 'BACDEF')
  })
  await test('Esc while you drag one only ends the drag, also when you hold it down, and without a drag it stops the agent', async () => {
    const esc = (type, more = {}) => p.cdp('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27, ...more }), held = async () => { await esc('keyDown'); for (let i = 0; i < 9; i++) { await wait(100); await esc('keyDown', { autoRepeat: true }) } await esc('keyUp') }
    const mouse = (type, x, y, buttons = 1) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: buttons ? 'left' : 'none', buttons, clickCount: 1 }), order = async () => (await waits()).join(''), state = (t = T) => p.run((t) => savrionDemo.state(t), t)
    await open(T, '?full&still'); await put(T, 'A', 'B', 'C', 'D', 'E', 'F'); await p.settled(); assert.equal(await state(), 'working')
    const [hx, hy, top] = await p.run(() => { const l = [...document.querySelectorAll('.waits .bubble')].map((x) => x.getBoundingClientRect()); return [l[2].x + l[2].width / 2, l[2].y + 8, l[0].y] }); await mouse('mouseMoved', hx, hy, 0); await wait(250)
    const [x, y] = await p.run(() => { const r = document.querySelectorAll('.waits')[2].querySelector('.grab').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })
    await mouse('mousePressed', x, y); await mouse('mouseMoved', x, y - 6); await mouse('mouseMoved', x, top - 6); assert.equal(await order(), 'FAB'); await held(); assert.equal(await order(), 'ABF', 'back where it stood')
    await mouse('mouseMoved', x, top - 8); await mouse('mouseReleased', x, top - 8, 0); await wait(350); assert.equal(await order(), 'ABF', 'letting go does nothing any more'); assert.deepEqual(await p.run(() => [window.asked.map((r) => r.cmd), !!document.querySelector('.lift')]), [[], false]); assert.equal(await state(), 'working', 'the agent works on')
    // A chat that you drag out of the sidebar.
    const [cx, cy] = await p.run(() => { const r = [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Rewrite the hosting guide')).getBoundingClientRect(); return [r.x + 40, r.y + r.height / 2] })
    await mouse('mouseMoved', cx, cy, 0); await mouse('mousePressed', cx, cy); let far = 12; await till(async () => { await mouse('mouseMoved', cx + far, cy + far++ % 2); return p.run(() => !!document.querySelector('.dc-held')) }, 'the chat is held'); await p.run(() => document.querySelector('.box textarea').focus()); await held(); assert.equal(await p.run(() => !document.querySelector('.dc-held')), true, 'the drag ended'); assert.equal(await state(), 'working', 'the agent works on after the chat too'); await mouse('mouseReleased', cx + far, cy, 0)
    await p.run(() => document.querySelector('.box textarea').focus()); await p.key('Escape'); await until(p, `savrionDemo.state(${str(T)}) === 'stopped'`, 'stopped')
  })
  await test('a message you cancel is never the answer to the question that is open', async () => {
    const Q = 'Try the migration'; await open(Q, '?full&still'); await put(Q, 'Then update the docs'); assert.equal(await p.run(() => document.querySelector('.waits .q-when').innerText.trim()), 'After the question')
    await cancel(0); await left(0); assert.equal(await box(), 'Then update the docs'); assert.match(await p.run(() => document.querySelector('.box-n')?.innerText ?? ''), /Enter sends it after/)
    await p.key('Enter'); await left(1); assert.deepEqual(await waits(), ['Then update the docs']); assert.deepEqual(await p.run(() => window.asked.map((r) => r.cmd)), ['task.unqueue', 'task.send'])
    // The same with the arrow up, after you wrote something else.
    await p.type('No'); await cancel(0); await left(0); await clear(); await p.key('ArrowUp'); assert.equal(await box(), 'Then update the docs'); await p.key('Enter'); await left(1); assert.ok(!(await p.run(() => window.asked.some((r) => r.cmd === 'task.answer'))), 'no answer')
    // Words you write yourself still are.
    await p.type('No, not on this database'); await p.key('Enter'); await until(p, () => window.asked.some((r) => r.cmd === 'task.answer'), 'the answer')
  })
  await test('Undo in a stopped task puts it back as it stood, and starts nothing', async () => {
    const R = 'Rewrite the hosting guide'
    for (const lost of [false, true]) {
      await open(R, '?full&still' + (lost ? '&nobackup' : '')); await put(R, 'A', 'B', 'C'); await p.run(() => document.querySelector('.box textarea').focus()); await p.type('My own'); await cancel(0); await left(2); await undo(); await wait(500)
      assert.deepEqual(await p.run(() => window.asked.map((r) => r.cmd)), ['task.unqueue', 'queue.back']); assert.equal(await p.run((t) => savrionDemo.state(t), R), 'stopped')
      if (lost) { assert.deepEqual(await waits(), ['B', 'C']); assert.equal(await box(), 'My own\nA') } else { assert.deepEqual(await waits(), ['A', 'B', 'C']); assert.equal(await box(), 'My own'); assert.equal(await p.run(() => document.querySelector('.waits .q-when').innerText.trim()), 'Waits') }
      await clear(); await wait(500)
    }
  })
  await test('what stays drawn far away leaves its own empty space, once', async () => {
    await open(T, '?full&still'); await put(T, 'A'); for (let i = 0; i < 40; i++) { await p.run((t) => savrionDemo.said(t, 'Here is what I found.\n\n' + 'One more line about it.\n\n'.repeat(12)), T); await wait(20) }
    await p.run(() => document.querySelector('.waits [data-pen]').click()); await until(p, () => document.activeElement?.matches('.waits textarea'), 'the editor'); await p.type(' please')
    const to = async (part) => { const [x, y, d] = await p.run((part) => { const b = document.querySelector('[data-chat]'), r = b.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2, (b.scrollHeight - b.clientHeight) * part - b.scrollTop] }, part); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY: d }); await wait(350) }
    await to(0); await p.run(() => { const r = document.querySelector('.row[data-i]'); getSelection().selectAllChildren(r) }); await wait(100)
    for (const part of [.3, .5, .6, .4]) {
      await to(part); const l = await p.run(() => [...document.querySelector('.rows').children].map((x) => ({ gap: !x.dataset.i, h: x.getBoundingClientRect().height }))), size = await p.run(() => document.querySelector('.size').getBoundingClientRect().height)
      assert.equal(l.filter((x) => x.gap).length, 2, 'two empty spaces at ' + part); assert.ok(Math.abs(l.reduce((n, x) => n + x.h, 0) - size) < 60, `together as high as the chat at ${part}: ${l.reduce((n, x) => n + x.h, 0)} and ${size}`)
    }
  })
  await test('going to another chat while you change one says that it still waits', async () => {
    await open(T, '?full&still'); await put(T, 'A'); await p.run(() => document.querySelector('.waits [data-pen]').click()); await until(p, () => document.activeElement?.matches('.waits textarea'), 'the editor'); await p.type(' please')
    await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Rewrite the hosting guide')).click()); await until(p, () => document.querySelector('.toast'), 'the words'); assert.deepEqual(await toasts(), ['Your unsaved changes are in the box'])
    // Once the agent has it, it says that.
    await open(T, '?full&still'); await clear(); await put(T, 'A'); await p.run(() => document.querySelector('.waits [data-pen]').click()); await until(p, () => document.activeElement?.matches('.waits textarea'), 'the editor'); await p.type(' please'); await reads(0)
    await until(p, () => document.querySelector('.toast'), 'the words'); assert.match((await toasts())[0], /^The agent already has the old message/); await clear(); await wait(500)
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
    await until(p, () => document.querySelector('.q-more')?.innerText.includes('7 more waiting'), 'folded'); await until(p, () => [...document.querySelectorAll('.waits')].filter((q) => !q.closest('.leaving')).length === 3, 'three stay')
    await p.run(() => document.querySelector('.q-more').click()); await until(p, () => document.querySelectorAll('.waits').length === 10, 'all ten')
    await p.run(() => document.querySelector('.q-more').click()); await until(p, () => document.querySelectorAll('.waits').length === 3, 'folded again')
  })
  await test('words you are changing are kept when you scroll away', async () => {
    await open('Upgrade to Vite 8', '?full&still'); await p.run(() => document.querySelector('.waits [data-pen]').click()); await until(p, () => document.activeElement?.matches('.waits textarea'), 'the editor'); await p.type(' please')
    await p.run(() => { document.querySelector('[data-chat]').scrollTop = 0 }); await wait(400); assert.match((await waits())[0], / please$/); assert.equal(await box(), '')
  })
})
assert.deepEqual(failed, []); console.log('Waiting messages stand in the chat')
