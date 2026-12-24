// Does the chat stay at its end? Writes down on every frame where the last row stands, while sending, streaming, folding and resizing.
// node test/follow.mjs [part]    LOG=1 shows the numbers of every part.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify
/// Runs in the page. `gap`: how far the last row ends below the view, 0 is right. Below 0 there is a hole under it.
const watch = () => {
  window.film = []; let on = true, hits = 0
  addEventListener('click', () => { hits++ }, true)
  window.cut = () => { on = false; return window.film }
  const look = () => {
    if (!on) return
    // As the last one before this frame is drawn. Earlier, the page has not put everything in its place yet.
    // A chat shorter than the view starts at the top and has nothing to follow yet: its end is where it ends.
    const last = new ResizeObserver(() => { last.disconnect(); const b = document.querySelector('[data-chat]'), r = [...(b?.querySelectorAll('.row[data-i]') ?? [])].at(-1); if (on && r) { const v = b.getBoundingClientRect(), x = r.getBoundingClientRect(); const d = Math.round(x.bottom - v.bottom); window.film.push([Math.round(performance.now()), d < 0 && b.scrollHeight <= b.clientHeight + 1 ? 0 : d, Math.round(b.scrollTop), Math.round(b.scrollHeight - b.clientHeight), Math.round(v.height), b.querySelector('.rows').offsetHeight, hits]) } }); last.observe(document.body)
    requestAnimationFrame(look)
  }
  requestAnimationFrame(look)
}
/// A glide of a moment is fine. Longer is not, and neither is going past the end and back.
function judge(film) {
  const where = []
  let far = false, since = null, longest = 0, back = 0, side = 0, at = 0, up = 0
  // A computer that stood still for a moment isn't the chat: a frame counts for 50 ms at most.
  for (let i = 1, off = 0, was = film[0]?.[0] ?? 0; i < film.length; i++) { const t = film[i][0]; off += Math.max(0, t - was - 50); was = t; film[i][0] = t - off }
  for (const [i, [t, gap]] of film.entries()) {
    // New content or another size may start a new glide. Anything else that moves it away is a jump.
    const was = film[i - 1], more = was && Math.abs(gap) - Math.abs(was[1]) > 3, why = more && (was[3] !== film[i][3] || was[4] !== film[i][4] || was[5] !== film[i][5])
    if (Math.abs(gap) > 4) { if (why) since = t; since ??= t; if (t - since > 450 && !far) { far = true; where.push(t - film[0][0] - 300) } longest = Math.max(longest, t - since) } else since = null
    // Opening and closing something are two movements, each with a press of its own.
    if (was && was[6] !== film[i][6]) side = 0
    const s = gap > 8 ? 1 : gap < -8 ? -1 : 0
    if (s) { if (side && s !== side && t - at < 600) { back++; where.push(t - film[0][0]) } side = s; at = t }
    if (more && !why && was[6] === film[i][6] && Math.abs(gap) > 8) { up++; where.push(t - film[0][0]) }
  }
  return { longest, back, up, where, left: film.at(-1)[1], worst: film.reduce((m, x) => (Math.abs(x[1]) > Math.abs(m) ? x[1] : m), 0), frames: film.length }
}

const bad = []
await withEdge(async (p) => {
  const there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms), has = (t) => `document.body.innerText.includes(${str(t)})`
  const open = async (t) => { await until(p, `document.querySelector('.nav.task')`, 'the tasks'); await p.run(`[...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(${str(t)})).click()`); await until(p, `document.querySelector('.row[data-i]') || [...document.querySelectorAll('.review .bar .b')].some((b) => /^Chat/.test(b.innerText))`, 'the task'); await wait(100); await p.run(`[...document.querySelectorAll('.review .bar .b')].find((b) => /^Chat/.test(b.innerText))?.click()`); await there('.row[data-i]'); await wait(500) }
  const send = async (t) => { await p.run(`document.querySelector('.box textarea').focus()`); await p.type(t); await p.key('Enter') }
  const wheel = async (dy, n = 1) => { const [x, y] = await p.run(`(() => { const r = document.querySelector('[data-chat]').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`); for (let i = 0; i < n; i++) { await p.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY: dy }); await wait(40) } }
  const click = (sel, i = -1) => p.run(`[...document.querySelectorAll(${str(sel)})].at(${i}).click()`)
  // The turn of `Why one key?` is over in 0.7 seconds. On a busy computer Stop may not have been drawn by then, so its whole answer counts too.
  const turn = () => until(p, `document.querySelector('.send.run') || (() => { const l = [...document.querySelectorAll('.row[data-i]')], i = l.findLastIndex((r) => r.querySelector('.bubble')?.innerText.includes('Why one key?')); return i >= 0 && l.slice(i + 1).some((r) => r.querySelector('.foot') || r.matches('.foot')) })()`, 'the turn', 15_000)
  const idle = () => until(p, `!document.querySelector('.send.run')`, 'the end of the turn', 40_000)
  // What a restart needs is written down every 2 seconds.
  const kept = () => until(p, `localStorage.view?.includes('"chat"') && localStorage.world?.includes(JSON.parse(localStorage.view).task)`, 'the place is kept')
  // A chat shorter than the view starts at the top and has nothing to follow yet: its end is where it ends.
  const gap = () => p.run(`(() => { const b = document.querySelector('[data-chat]'), r = [...b.querySelectorAll('.row[data-i]')].at(-1), d = Math.round(r.getBoundingClientRect().bottom - b.getBoundingClientRect().bottom); return d < 0 && b.scrollHeight <= b.clientHeight + 1 ? 0 : d })()`)
  const part = async (name, f, most = 450, turns = 0) => {
    if (only && !name.includes(only)) return
    await p.size(1440, 800); await f(async (g) => {
      await p.run(watch); await g(); await wait(700); for (let i = 0; i < 12 && Math.abs(await gap()) > 4; i++) await wait(250); const film = await p.run(`window.cut()`), j = judge(film)
      const wrong = [j.longest > most && `away from the end for ${j.longest} ms`, Math.abs(j.left) > 4 && `ends ${j.left} px from the end`, j.back > turns && `back and forth ${j.back} times`, j.up && `jumps away ${j.up} times with nothing new`].filter(Boolean)
      if (process.env.LOG) { let was; console.log(film.filter((x) => { const k = x.slice(1).join(); if (k === was) return false; was = k; return true }).slice(0, 400).map((x) => `${x[0] - film[0][0]}:${x.slice(1).join('/')}`).join('  ')) }
      console.log(`${wrong.length ? 'BAD ' : 'good'} ${name}: ${wrong.join(', ') || `at most ${j.longest} ms, ${j.worst} px`}`); if (wrong.length) { bad.push(name); if (Math.abs(j.left) > 4) j.where.push(film.at(-1)[0] - film[0][0] - 300); for (const w of j.where.slice(-3)) console.log('     ' + film.filter((x) => Math.abs(x[0] - film[0][0] - w) < 330).map((x) => `${x[0] - film[0][0]}:${x.slice(1).join('/')}`).join('  ')) }
    })
  }

  await part('a message and its answer', async (film) => { await p.open('?full&speed=2'); await open('Fix double'); await film(async () => { await send('Why one key?'); await turn(); await idle() }) })
  await part('a message while you read higher up', async (film) => { await p.open('?full&speed=2'); await open('Fix double'); await wheel(-200, 3); await wait(500); await film(async () => { await send('Why one key?'); await turn(); await idle() }) })
  await part('a message after opening steps at the end', async (film) => { await p.open('?full&speed=2'); await open('Fix double'); await click('.row .sum'); await wait(400); await film(async () => { await send('Why one key?'); await turn(); await idle() }) })
  await part('a long turn, with questions', async (film) => {
    await p.open('?full&speed=3'); await open('Fix double'); await film(async () => {
      await send('Do it all again'); await until(p, `document.querySelector('.card .answer')`, 'the question', 30_000); await wait(400); await p.key('1', { alt: true }); await wait(300)
      for (let i = 0; i < 40; i++) { await p.run(`(() => { const b = [...document.querySelectorAll('.card .b')].find((b) => /^(Allow|Next|Send|Skip)/.test(b.innerText.trim())) ?? document.querySelector('.card .answer'); b?.click() })()`); await wait(400); if (await p.run(`!document.querySelector('.send.run') && !document.querySelector('.card')`)) break }
      await idle()
    })
  })
  await part('a new task', async (film) => { await p.open('?full&speed=2'); await there('.start .box textarea'); await send('Look at how a payment is made'); await there('.row[data-i]'); await film(async () => { await until(p, `document.querySelector('.foot')`, 'the answer', 30_000) }) })
  await part('folding while it works', async (film) => { await p.open('?full&speed=1'); await open('Fix double'); await send('Do it all again'); await wait(3500); await film(async () => { for (let i = 0; i < 4; i++) { await p.run(`(() => { const b = [...document.querySelectorAll('.row:last-child .line[aria-expanded]')].at(-1); b?.focus({ preventScroll: true }); b?.click() })()`); await wait(500) } }) })
  // Pressed again and again, also while the last movement still goes on. A question that comes in meanwhile turns it around once.
  await part('folding very fast', async (film) => {
    await p.open('?full&speed=1'); await open('Fix double'); await send('Do it all again'); await wait(2500)
    await film(() => p.run(async () => {
      const to = performance.now() + 15_000; let n = 0
      while (performance.now() < to && n < 25) { if (document.querySelector('.card')) n++; await new Promise((k) => setTimeout(k, 45)); const b = [...document.querySelectorAll('.row:last-child .line[aria-expanded]')].at(-1); b?.focus({ preventScroll: true }); b?.click() }
    }))
  }, 450, 1)
  await part('the window changes size', async (film) => { await p.open('?full&speed=1'); await open('Fix double'); await send('Why one key?'); await film(async () => { for (const [w, h] of [[1400, 760], [1300, 700], [1180, 640], [1000, 560], [900, 620], [1100, 720], [1440, 800]]) { await p.size(w, h); await wait(120) } await idle() }) })
  await part('the message box grows', async (film) => { await p.open('?full&speed=1'); await open('Fix double'); await film(async () => { await p.run(`document.querySelector('.box textarea').focus()`); for (let i = 0; i < 8; i++) { await p.key('Enter', { shift: true }); await wait(40) } await p.key('a', { ctrl: true }); await p.key('Backspace'); await wait(200) }) })
  await part('the browser moves it, not you', async (film) => {
    await p.open('?full&speed=1'); await open('Fix double'); await film(async () => {
      // As when a card comes and goes while steps fold: the view gets taller, so the place is cut off, and lower again before anybody looks.
      await p.run(async () => { const d = document.querySelector('.dock'), frame = () => new Promise(requestAnimationFrame); for (let i = 0; i < 12; i++) { d.style.paddingTop = i % 2 ? '' : '180px'; await frame(); if (i % 3 === 0) await frame() } d.style.paddingTop = '' })
      await send('Why one key?'); await turn(); await idle()
    })
  })

  // After a restart straight in the chat: the line above the box is in a file of its own, and comes later than the chat.
  await part('a part that comes late', async (film) => {
    const at = () => p.run(() => { const r = [...document.querySelectorAll('.row[data-i]')].at(-1).getBoundingClientRect(); return [r.left, r.right, r.bottom].map(Math.round) })
    await p.cdp('Network.enable'); await p.cdp('Network.setCacheDisabled', { cacheDisabled: true })
    for (const [file, sees, panel] of [['merge', '.b.to-main', false], ['panelview', '.panel .grip', true]]) {
      await p.open('?full&still'); await open('Fix double'); await there('.row[data-i]'); await wait(400); if (await p.run(`!!document.querySelector('.panel')`) !== panel) { await p.key('b', { ctrl: true, alt: true }); await wait(300) }
      await kept(); p.slow(new RegExp(`[\\\\/]${file}-[^\\\\/]*\\.js$`)); await p.open('?full&still&keep', true); await there('.row[data-i]'); await wait(200)
      const was = await at(); assert.ok(!(await p.run(`!!document.querySelector('${sees}')`)), `${file} is not there yet`)
      await film(async () => { p.slow(); await there(sees, 15_000) }); const now = await at()
      if (was.some((x, i) => Math.abs(x - now[i]) > 2)) { bad.push('a part that comes late'); console.log(`BAD  the chat moved from ${was} to ${now} when ${file} came`) }
    }
  })

  // A question in the first second, while its card is still being read: the chat says that the agent works until the card can be drawn.
  await part('a question before its card is there', async (film) => {
    await p.open('?full&speed=4'); await open('Fix double'); await there('.row[data-i]'); await kept(); p.slow(/[\\/]question-[^\\/]*\.js$/); await p.open('?full&speed=4&keep', true); await there('.row[data-i]'); await wait(300)
    await film(async () => {
      await send('Do it all again'); await until(p, `window.savrionDemo.state('Fix double') === 'question'`, 'the question'); await wait(600)
      const seen = await p.run(`({ card: !!document.querySelector('.card'), run: !!document.querySelector('.send.run') })`); if (seen.card || !seen.run) { bad.push('a question before its card is there'); console.log(`BAD  the chat didn't stay as it was: ${str(seen)}`) }
      p.slow(); await there('.card .answer')
    })
  })

  if (!only || 'reading stays'.includes(only)) {
    await p.open('?full&speed=2'); await open('Fix double'); await send('Do it all again'); await wait(1200); await wheel(-60, 3); await wait(700)
    const where = () => p.run(`(() => { const v = document.querySelector('[data-chat]').getBoundingClientRect().top, r = [...document.querySelectorAll('.row[data-i]')].find((x) => x.getBoundingClientRect().bottom > v + 5); return [r.dataset.i, Math.round(r.getBoundingClientRect().top - v)] })()`)
    const was = await where(); await wait(2500); const now = await where(); const ok = was[0] === now[0] && Math.abs(was[1] - now[1]) <= 2 && (await gap()) > 50
    console.log(`${ok ? 'good' : 'BAD '} reading stays: ${was} then ${now}`); if (!ok) bad.push('reading stays')
    await wheel(600, 8); await wait(900); const held = await gap(); await wait(1500); const ok2 = Math.abs(held) <= 4 && Math.abs(await gap()) <= 30
    console.log(`${ok2 ? 'good' : 'BAD '} back at the end it holds again: ${held}`); if (!ok2) bad.push('holds again')
  }
  assert.deepEqual(p.errors, [])
})
if (bad.length) { console.error(`The chat leaves its end: ${bad.join(', ')}`); process.exit(1) }
