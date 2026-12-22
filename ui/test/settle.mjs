// When an answer ends, its steps fold, the line about the work goes and the row under it comes. All of that is one change:
// your eyes are on the answer, so it moves to its place once and never up and back. Writes down on every frame where it stands.
// node test/settle.mjs    LOG=1 shows the numbers.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify
/// Runs in the page. Where the answer stands in the view, as the last one before each frame is drawn.
const watch = () => {
  window.film = []; let on = true
  window.cut = () => { on = false; return window.film }
  const look = () => {
    if (!on) return
    const last = new ResizeObserver(() => {
      last.disconnect()
      const b = document.querySelector('[data-chat]'), v = b.getBoundingClientRect(), at = (e) => (e ? Math.round((e.getBoundingClientRect().top - v.top) * 10) / 10 : null)
      const says = [...b.querySelectorAll('.r-say .md')], busy = document.querySelector('.dock .busy'), work = [...b.querySelectorAll('.r-work')].at(-1), foot = [...b.querySelectorAll('.r-foot')].at(-1), me = [...b.querySelectorAll('.r-me')].at(-1)
      if (on) window.film.push([Math.round(performance.now()), at(says.at(-1)), at(work), work ? Math.round(work.offsetHeight) : 0, at(foot), at(me), busy ? busy.offsetHeight : 0, Math.round(v.height), Math.round(b.scrollTop), b.querySelectorAll('.foot').length, document.querySelector('.send.run') ? 1 : 0])
    })
    last.observe(document.querySelector('[data-chat]')); requestAnimationFrame(look)
  }
  requestAnimationFrame(look)
}
/// How far something goes one way and then back again.
const hops = (l) => { const runs = []; for (let i = 1; i < l.length; i++) { const d = l[i] - l[i - 1]; if (!d) continue; if (runs.length && Math.sign(runs.at(-1)) === Math.sign(d)) runs[runs.length - 1] += d; else runs.push(d) } return Math.round(Math.max(0, ...runs.slice(1).map((d, i) => Math.min(Math.abs(d), Math.abs(runs[i]))))) }

const bad = []
await withEdge(async (p) => {
  const open = async (t) => { await p.size(1440, 800); await p.open('?full&speed=2'); await until(p, `document.querySelector('.nav.task')`, 'the tasks'); await p.run(`[...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(${str(t)})).click()`); await until(p, `document.querySelector('.row[data-i]') || [...document.querySelectorAll('.review .bar .b')].some((b) => /^Chat/.test(b.innerText))`, 'the task'); await wait(100); await p.run(`[...document.querySelectorAll('.review .bar .b')].find((b) => /^Chat/.test(b.innerText))?.click()`); await until(p, `document.querySelector('.row[data-i]')`, 'the chat'); await wait(500) }
  const send = async (t) => { await p.run(`document.querySelector('.box textarea').focus()`); await p.type(t); await p.key('Enter') }
  /// `early`: what it said stood above its steps, and only becomes the answer, under them, at the end.
  const film = async (name, begin, last, early = false) => {
    await begin(); await p.run(watch); await last(); await wait(900)
    const all = await p.run(`window.cut()`), end = all.findLastIndex((x, i) => i && x[9] > all[i - 1][9]), part = all.slice(Math.max(0, end - 4), end + 45), say = hops(part.slice(early ? 4 : 3).map((x) => x[1])), me = hops(part.slice(early ? 4 : 3).map((x) => x[5]).filter((x) => x !== null))
    if (process.env.LOG || say > 2 || me > 2) { let was; console.log(name + '\n' + part.filter((x) => { const k = x.slice(1).join(); if (k === was) return false; was = k; return true }).map((x) => `  ${x[0] - part[0][0]}: say ${x[1]} work ${x[2]}+${x[3]} foot ${x[4]} me ${x[5]} busy ${x[6]} view ${x[7]} top ${x[8]}`).join('\n')) }
    console.log(`${end < 1 ? 'BAD  no end' : say > 2 || me > 2 ? 'BAD ' : 'good'} ${name}: the answer goes back ${say} px, your message ${me} px`); if (end < 1 || say > 2 || me > 2) bad.push(name)
  }
  const idle = () => until(p, `!document.querySelector('.send.run')`, 'the end of the turn', 60_000), run = () => until(p, `document.querySelector('.send.run')`, 'the turn', 15_000)
  const TITLE = 'Fix double'
  const LONG = 'The key is made once per order, so every retry sends the same one.\n\n- The first try makes the key\n- Every other try reads it\n\nThat is all it takes.'
  /// A turn with steps that ends with an answer. `apart`: the state of the task comes a moment after the end of the turn, as it can from the engine.
  const turn = (steps, apart) => p.run(`savrionDemo.settle(${str(TITLE)}, ${str(LONG)}, ${steps}, ${apart})`)
  const up = async (n) => { const [x, y] = await p.run(`(() => { const r = document.querySelector('[data-chat]').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY: -n }); await wait(400) }

  await film('a short question', async () => { await open(TITLE); await send('Why one key?'); await run() }, idle, true)
  if (await p.run(`!!savrionDemo.settle`)) {
    for (const steps of [0, 1, 5]) for (const apart of [0, 30]) await film(`${steps} steps, the state ${apart} ms later`, () => open(TITLE), () => turn(steps, apart))
    await film('scrolled up a little', () => open(TITLE), async () => { const t = turn(5, 30); await until(p, `document.querySelector('.r-say:last-child .md')?.innerText.includes('The key is made')`, 'the answer'); await up(60); await t })
    await film('scrolled up', () => open(TITLE), async () => { const t = turn(5, 30); await until(p, `document.querySelector('.r-say:last-child .md')?.innerText.includes('The key is made')`, 'the answer'); await up(300); await t })
  }
  assert.deepEqual(p.errors, [])
})
assert.deepEqual(bad, [])
console.log('An answer ends in one move')
