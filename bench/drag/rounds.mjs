// Drags a waiting message many times and compares three things: where the page showed it when the button went up, where the pointer
// was on what the page showed then, and where it landed.
// node bench/drag/rounds.mjs <slower: 1, 4, 8> <rounds> [seed]
import { mkdirSync, writeFileSync } from 'node:fs'
import { wait, withEdge } from '../../ui/test/edge.mjs'

const slow = +process.argv[2] || 1, rounds = +process.argv[3] || 20
let seed = +process.argv[4] || 7
const rnd = (n) => { seed = (seed * 1103515245 + 12345) % 2147483648; return Math.floor(seed / 65536) % n }
let window_told = false
const T = 'Upgrade to Vite 8', out = [], sum = {}
const add = (k) => { sum[k] = (sum[k] ?? 0) + 1 }

/// In the page: every frame that was drawn, and every press, move and release with what it hit.
const probe = () => {
  if (window.film) return
  window.film = []; window.hits = []
  const name = (q) => (q.querySelector('.bubble')?.innerText ?? q.querySelector('textarea')?.value ?? '?').trim()[0]
  window.rowsNow = () => [...document.querySelectorAll('.waits')].map((q) => { const r = q.getBoundingClientRect(); return { n: name(q), y: r.y, h: r.height } })
  const f = () => { const o = new ResizeObserver(() => { o.disconnect(); window.film.push({ t: performance.now(), rows: window.rowsNow() }); if (window.film.length > 400) window.film.splice(0, 200) }); o.observe(document.querySelector('[data-chat]')); requestAnimationFrame(f) }
  requestAnimationFrame(f)
  for (const k of ['pointerdown', 'pointermove', 'pointerup', 'pointercancel']) addEventListener(k, (e) => {
    const q = e.target.closest?.('.waits')
    window.hits.push({ k, at: e.timeStamp, heard: performance.now(), y: e.clientY, x: e.clientX, grab: !!e.target.closest?.('.grab'), on: q ? name(q) : e.target.tagName + '.' + (e.target.className?.baseVal ?? e.target.className) })
  }, true)
}

await withEdge(async (p) => {
  await p.size(1366, 820); await p.open('?full&still')
  const until = async (f, what, ms = 60_000) => { for (const end = Date.now() + ms; ;) { if (await p.run(f)) return; if (Date.now() > end) throw new Error('never: ' + what); await wait(50) } }
  await until(`!!document.querySelector('.nav.task') && document.documentElement.dataset.parts !== undefined`, 'the tasks')
  await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), T)
  await until(`!!document.querySelector('.row[data-i]')`, 'the chat'); await wait(500); await p.run(probe)
  await p.cdp('Emulation.setCPUThrottlingRate', { rate: slow })
  if (process.env.HOLD) await p.run((ms) => { const r = window.requestAnimationFrame.bind(window); window.requestAnimationFrame = (f) => (window.holding ? setTimeout(() => r(f), ms) : r(f)) }, +process.env.HOLD)
  const mouse = (type, x, y, buttons = 1) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' && !buttons ? 'none' : 'left', buttons, clickCount: 1 })
  const rows = () => p.run('window.rowsNow()'), order = async () => (await rows()).map((r) => r.n).join('')
  const more = () => p.run(() => document.querySelector('.q-more')?.getAttribute('aria-expanded') ?? null), turn = () => p.run(() => document.querySelector('.q-more').click())
  /// Everything stands still: the same places in five looks, and nothing on its way.
  const still = async () => { for (let was = '', n = 0, i = 0; i < 60; i++) { const now = JSON.stringify(await rows()), moves = await p.run(() => document.getAnimations().filter((a) => a.playState === 'running' && a.effect?.getComputedTiming().endTime !== Infinity && a.effect.target?.closest?.('[data-chat]')).map((a) => a.effect.target.className + ' ' + Object.keys(a.effect.getKeyframes()[0] ?? {}))); n = now === was ? n + 1 : 0; was = now; if (n >= 12 && !window_told) { window_told = true; console.log('never at rest, but the rows stand still:', JSON.stringify(moves).slice(0, 300)) } if ((n >= 5 && !moves.length) || n >= 12) return; await wait(40) } }
  const put = async (texts) => {
    if (await more() === 'true') await turn()
    await p.run((t, l) => { window.asked = []; window.late = undefined; window.heard = (r) => { if (/^queue\./.test(r.cmd)) window.asked.push({ cmd: r.cmd, before: r.args.before }) }; savrionDemo.wait(t, ...l) }, T, texts)
    await until(`document.querySelectorAll('.waits').length === ${texts.length > 4 ? 3 : texts.length} && window.rowsNow().map((r) => r.n).join('').startsWith('${texts[0][0]}')`, 'they wait')
  }
  const all = async () => { if (await more() === 'false') { await turn(); await until(`document.querySelectorAll('.waits').length > 3`, 'open') } return order() }
  const grab = (n) => p.run((n) => { const q = document.querySelectorAll('.waits')[n], r = q.querySelector('.grab').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] }, n)
  const spot = (n) => p.run((n) => { const r = document.querySelectorAll('.waits .bubble')[n].getBoundingClientRect(); return [r.x + r.width / 2, r.y, r.bottom] }, n)
  const mark = () => p.run(() => { window.hits.length = 0; window.film.length = 0 })

  // 1. The steps and waits of ui/test/waiting.mjs, as they are there.
  const asTest = async (n, to, below, want) => {
    await put(['A', 'B', 'C', 'D', 'E', 'F']); await p.run(() => { if (document.querySelector('.q-more[aria-expanded=true]')) document.querySelector('.q-more').click() }); await wait(200)
    const [hx, hy] = await spot(n), y0 = (await rows()).map((r) => Math.round(r.y)); await mark()
    await mouse('mouseMoved', hx, hy + 8, 0); await wait(250); const [x, y] = await grab(n), [, a, b] = await spot(to), y1 = (await rows()).map((r) => Math.round(r.y)), over = await p.run((x, y) => { const e = document.elementFromPoint(x, y); return !!e?.closest('.grab') }, x, y), before = Date.now()
    await mouse('mousePressed', x, y); await mouse('mouseMoved', x, y + (to > n ? 6 : -6)); await mouse('mouseMoved', x, below ? b + 6 : a - 6); await wait(80); const during = await order(); if (process.env.HOLD) await p.run(() => { window.holding = true }); await mouse('mouseReleased', x, below ? b + 6 : a - 6, 0); await wait(350); const after = await order(); await p.run(() => { window.holding = false })
    const took = Date.now() - before; await still(); const later = await order(), end = await all(), info = await p.run(() => ({ hits: window.hits, asked: window.asked, film: window.film })), down = info.hits.find((h) => h.k === 'pointerdown')
    const ok = during === want[0] && after === want[1], right = end === want[2]
    add(`test ${want[2]}: ${ok ? 'green' : 'RED'}, order in the end ${right ? 'right' : 'WRONG'}, ${down?.grab ? 'grabbed' : 'MISSED the handle'}`)
    // Did a frame with the old order come after one with the new order, once the button was up?
    const up = info.hits.find((h) => h.k === 'pointerup'), drawn = info.film.filter((f) => up && f.t > up.at).map((f) => f.rows.map((r) => r.n).join(''))
    add(`test ${want[2]}: after letting go the old order was ${drawn.includes('ABF') && want[0] !== 'ABF' ? 'DRAWN again' : 'never drawn'}`)
    if (!ok || !right) out.push({ how: 'as the test', n, to, below, during, after, later, end, want, over, press: [x, y], y0, y1, took, ...info, film: info.film.filter((f, i, l) => JSON.stringify(f.rows) !== JSON.stringify(l[i - 1]?.rows)).slice(-40).map((f) => [Math.round(f.t - (info.hits.at(-1)?.at ?? 0)), ...f.rows.map((r) => `${r.n} ${Math.round(r.y)}`)]) })
  }
  // 2. As a person: press what stands still, a way of many moves, and let go at once or after a look.
  const long = (c, l) => c + (l ? '\n' + Array.from({ length: l }, (_, i) => 'line ' + i).join('\n') : '')
  const person = async (how, folded, pauses, again = false) => {
    const texts = [...folded ? 'ABCDEF' : 'ABCD'].map((c) => long(c, rnd(3) ? 0 : 1 + rnd(5))); await put(texts); await still()
    const go = async (press) => {
      const l = await rows(), n = rnd(l.length); let to = rnd(l.length - 1); if (to >= n) to++
      const below = to > n, [hx, hy] = await spot(n); await mouse('mouseMoved', hx, hy + 8, 0); if (press) await wait(250)
      const [x, y] = await grab(n), [, a, b] = await spot(to), y2 = below ? b - 3 + rnd(12) : a + 3 - rnd(12), steps = 6 + rnd(10), sent = []
      await mark(); sent.push(mouse('mousePressed', x, y)); await wait(30)
      for (let i = 1; i <= steps; i++) { sent.push(mouse('mouseMoved', x, y + (y2 - y) * i / steps)); await wait(16) }
      if (pauses) await wait(pauses)
      sent.push(mouse('mouseReleased', x, y2, 0)); await Promise.all(sent)
      return { me: l[n].n, was: l.map((r) => r.n).join(''), y2 }
    }
    if (again) { await p.run((ms) => { window.late = (r) => (r.cmd === 'queue.move' ? new Promise((f) => setTimeout(f, ms)) : null) }, again); await go(true) }
    const g = await go(true); await wait(150); await still(); if (again) { await wait(again); await still() }
    const landed = await order(), end = await all(), info = await p.run(() => ({ hits: window.hits, asked: window.asked, film: window.film })), down = info.hits.find((h) => h.k === 'pointerdown'), up = info.hits.find((h) => h.k === 'pointerup')
    if (!down?.grab || down.on !== g.me) { add(`${how}: MISSED the handle`); out.push({ how, ...g, landed, end, down }); return }
    const seen = info.film.filter((f) => f.t <= up.at).at(-1) ?? info.film[0], shown = seen.rows.map((r) => r.n).join(''), aim = seen.rows.filter((r) => r.n !== g.me && r.y + r.h / 2 < g.y2).length, at = landed.indexOf(g.me)
    const a = shown === landed ? 'lands where the page showed it' : 'lands ELSEWHERE than the page showed', b = aim === at ? 'where the pointer was' : 'NOT where the pointer was'
    add(`${how}: ${a}, ${b}`)
    if (shown !== landed || aim !== at) out.push({ how, ...g, shown, landed, end, aim, at, age: Math.round(up.at - seen.t), lag: Math.round(up.heard - up.at), seen: seen.rows, asked: info.asked, hits: info.hits.slice(-6), film: info.film.filter((f, i, l) => f.t > up.at - 400 && JSON.stringify(f.rows) !== JSON.stringify(l[i - 1]?.rows)).map((f) => [Math.round(f.t - up.at), ...f.rows.map((r) => `${r.n} ${Math.round(r.y)}+${Math.round(r.h)}`)]) })
  }
  // 3. To the very top or bottom, quickly, then a look: above all of them it has to be the first, below all of them the last.
  const ends = async (folded, look, only) => {
    await put([...folded ? 'ABCDEF' : 'ABCD'].map((c) => long(c, rnd(3) ? 0 : 1 + rnd(4)))); await p.run(() => { const b = document.querySelector('[data-chat]'); b.scrollTop = b.scrollHeight }); await still()
    const l = await rows(), up = only ? true : rnd(2) === 0, n = only ?? (up ? l.length - 1 - rnd(l.length - 1) : rnd(l.length - 1)), s = await spot(n); await mouse('mouseMoved', s[0], Math.min(s[1] + 8, 760), 0); await wait(250)
    const [x, y] = await grab(n), first = l[0], last = l.at(-1), y2 = up ? first.y - 4 - rnd(10) : last.y + last.h + 4 + rnd(8), steps = 3 + rnd(8), sent = []
    await mark(); sent.push(mouse('mousePressed', x, y)); await wait(30)
    for (let i = 1; i <= steps; i++) { sent.push(mouse('mouseMoved', x, y + (y2 - y) * i / steps)); await wait(16) }
    if (look) await wait(look)
    sent.push(mouse('mouseReleased', x, y2, 0)); await Promise.all(sent); await wait(150); await still()
    const landed = await order(), end = await all(), info = await p.run(() => ({ hits: window.hits, film: window.film })), down = info.hits.find((h) => h.k === 'pointerdown'), let_go = info.hits.find((h) => h.k === 'pointerup')
    const how = `${only ? ['', 'the second ', 'the last '][only] : ''}to the very ${up ? 'top' : 'bottom'}${folded ? ', folded' : ''}, ${look ? 'looks 500 ms' : 'lets go at once'}`
    if (!down?.grab || down.on !== l[n].n) return add(`${how}: missed the handle (behind the box)`)
    const right = (up ? end[0] : end.at(-1)) === l[n].n; add(`${how}: ${right ? 'right' : 'WRONG PLACE'}`)
    if (!right) out.push({ how, steps, me: l[n].n, was: l.map((r) => `${r.n} ${r.y}+${r.h}`), y, y2, landed, end, hits: info.hits.map((h) => `${h.k.slice(7)} ${Math.round(h.at - let_go.at)}/${Math.round(h.heard - let_go.at)} y${Math.round(h.y)}`), film: info.film.filter((f, i, l) => JSON.stringify(f.rows) !== JSON.stringify(l[i - 1]?.rows)).slice(-40).map((f) => [Math.round(f.t - let_go.at), ...f.rows.map((r) => `${r.n} ${Math.round(r.y)}+${Math.round(r.h)}`)]) })
  }
  // 4. For the repair: quickly up and down, slowly, halfway, there and back, by keyboard, with Escape, and without movement.
  const seven = ['A', 'B', 'C', 'D', 'E', 'F'], label = process.env.LABEL ?? ''
  const tell = async (how, want, extra) => { await wait(150); await still(); const end = await all(), right = end === want; add(`${how}: ${right ? 'right' : 'WRONG PLACE'}`); if (!right) out.push({ how, end, want, ...extra }) }
  const drag = async (n, path, gap, look = 0, key) => {
    await put(seven); await p.run(() => { const b = document.querySelector('[data-chat]'); b.scrollTop = b.scrollHeight }); await still()
    const l = await rows(), s = await spot(n); await mouse('mouseMoved', s[0], s[1] + 8, 0); await wait(200); const [x, y] = await grab(n), ys = path(l, y), sent = []
    await mark(); sent.push(mouse('mousePressed', x, y)); await wait(30); for (const to of ys) { sent.push(mouse('mouseMoved', x, to)); await wait(gap) } if (key) { await Promise.all(sent); await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key, code: key, windowsVirtualKeyCode: 27 }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key, code: key, windowsVirtualKeyCode: 27 }) }
    if (look) await wait(look); const slid = await p.run(() => window.film.some((f, i, a) => i && JSON.stringify(f.rows.map((r) => r.n)) === JSON.stringify(a[i - 1].rows.map((r) => r.n)) && f.rows.some((r, j) => Math.abs(r.y - a[i - 1].rows[j].y) > .5)))
    sent.push(mouse('mouseReleased', x, ys.at(-1) ?? y, 0)); await Promise.all(sent); return { slid, y, ys: ys.map(Math.round) }
  }
  const line = (from, to, steps) => Array.from({ length: steps }, (_, i) => from + (to - from) * (i + 1) / steps), top = (l) => l[0].y - 4 - rnd(10), low = (l) => l.at(-1).y + l.at(-1).h + 4 + rnd(8)
  const without = (c, at) => { const o = seven.filter((x) => x !== c); o.splice(at, 0, c); return o.join('') }
  if (process.env.REPAIR) {
    for (let i = 0; i < rounds; i++) {
      for (const n of [1, 2]) for (const look of [0, 500]) await tell(`quickly to the top, ${look ? 'looks 500 ms' : 'lets go at once'}`, without('ABF'[n], 0), await drag(n, (l, y) => line(y, top(l), 3 + rnd(8)), 16, look))
      for (const n of [0, 1]) await tell('quickly to the bottom', without('ABF'[n], 5), await drag(n, (l, y) => line(y, low(l), 3 + rnd(8)), 16))
      if (i % 3) continue
      await tell('slowly to the top', without('F', 0), await drag(2, (l, y) => line(y, top(l), 40), 25)); await tell('slowly to the bottom', without('A', 5), await drag(0, (l, y) => line(y, low(l), 40), 25))
      await tell('halfway up, second of three', without('F', 1), await drag(2, (l, y) => line(y, l[1].y + 10, 3 + rnd(6)), 16)); await tell('halfway down, second of three', without('A', 1), await drag(0, (l, y) => line(y, l[1].y + l[1].h - 8, 3 + rnd(6)), 16))
      await tell('to the top and back again', 'ABCDEF', await drag(2, (l, y) => [...line(y, top(l), 5), ...line(top(l), y, 5)], 16)); await tell('a press without a move', 'ABCDEF', await drag(1, () => [], 0))
      for (const [n, key, want] of [[1, 'ArrowUp', 'BACDEF'], [0, 'ArrowDown', 'BACDEF']]) { await put(seven); await still(); await p.run((n) => document.querySelectorAll('.waits')[n].querySelector('.grab').focus(), n); await p.key(key); await tell('by keyboard, ' + key, want) }
    }
    await p.media({ 'prefers-reduced-motion': 'reduce' }); let slid = 0
    for (let i = 0; i < rounds / 2; i++) for (const n of [1, 2]) { const g = await drag(n, (l, y) => line(y, top(l), 3 + rnd(8)), 16); slid += g.slid; await tell('movement off, quickly to the top', without('ABF'[n], 0), g) }
    await p.media({ 'prefers-reduced-motion': 'no-preference' }); console.log(`movement off: rows slid in ${slid} drags`)
    for (let i = 0; i < 5; i++) { const g = await drag(2, (l, y) => line(y, top(l), 6), 30, 100, 'Escape'), state = await p.run((t) => savrionDemo.state(t), T); await wait(150); await still(); add(`Escape while dragging to the top, then letting go: ${await all()}, the task is ${state}`); await p.run((t) => savrionDemo.put(t, 'working'), T); await wait(300) }
  }
  // The same drag as in the first measurement, only of the second and the last one, folded, to the top.
  if (process.env.TOP) for (let i = 0; i < rounds; i++) { await ends(true, i % 2 ? 500 : 0, 1); if (i % 3 === 0) await ends(true, i % 2 ? 500 : 0, 2) }
  for (let i = 0; i < (process.env.REPAIR || process.env.TOP ? 0 : rounds); i++) {
    const safe = async (what, f) => { try { await f() } catch (e) { if (e.hung) throw e; add(what + ': BROKE'); out.push({ how: what, error: String(e?.message ?? e).slice(0, 300) }); await mouse('mouseReleased', 5, 5, 0) } }
    await safe('test', () => asTest(0, 2, true, ['BFA', 'BCA', 'BCDEFA'])); await safe('test', () => asTest(0, 1, true, ['BAF', 'BAF', 'BACDEF'])); await safe('test', () => asTest(2, 0, false, ['FAB', 'FAE', 'FABCDE']))
    if (!process.env.HOLD) for (const folded of [false, true]) for (const look of [0, 500]) for (let k = 0; k < 2; k++) await safe('ends', () => ends(folded, look))
  }
  if (p.errors.length) { add('errors in the page'); out.push({ errors: p.errors.slice(0, 5) }) }
})
mkdirSync('out', { recursive: true }); writeFileSync(`out/slow${slow}-${process.env.BUSY ?? 0}-${process.env.HOLD ?? 0}${process.env.LABEL ?? ''}.json`, JSON.stringify(out, null, 1))
console.log(`\n${process.env.LABEL ?? ''} ${slow}x slower, ${process.env.BUSY ?? 0} busy programs beside it, frames held ${process.env.HOLD ?? 0} ms after letting go, ${rounds} rounds`)
for (const k of Object.keys(sum).sort()) console.log(String(sum[k]).padStart(5), k)
for (const how of [...new Set(out.map((x) => x.how))]) for (const x of out.filter((x) => x.how === how).slice(0, 3)) console.log('  e.g.', JSON.stringify(x).slice(0, 1800))
