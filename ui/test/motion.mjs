// Movement never gets in the way: 1,000 fast switches at random leave nothing behind, a click and a letter in the middle of
// a movement arrive, and with motion off nothing moves. The same number gives the same switches: node test/motion.mjs 7
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

let seed = +(process.argv[2] ?? Date.now() % 100_000)
const first = seed, rnd = (n) => { seed = (seed * 1103515245 + 12345) % 2 ** 31; return Math.floor((seed / 2 ** 31) * n) }
const A = 'Ten thousand messages', B = 'Keys for old orders'
const inPage = () => {
  window.key = (k, o = {}) => (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: k, ctrlKey: !!o.c, altKey: !!o.a, bubbles: true, cancelable: true }))
  window.task = (t) => [...document.querySelectorAll('.side .nav.task')].find((b) => b.title === t)
  window.sleep = (ms) => new Promise((r) => setTimeout(r, ms))
  /// What moves now, apart from what always turns, and what breathes only while an agent works.
  window.moving = () => document.getAnimations().filter((a) => !['spin', 'pulse'].includes(a.animationName) && !(a.animationName === 'breathe' && a.effect.target.closest('.busy')) && !(a.animationName === 'shine' && document.documentElement.hasAttribute('data-alive')))
  /// Apart from the light behind glass, which comes once and stays.
  window.bodies = () => document.querySelectorAll('body > :not(.behind)').length
  window.state = () => ({
    left: document.querySelectorAll('.leaving, .old').length, moving: moving().map((a) => `${a.effect.target?.className} ${a.animationName ?? a.transitionProperty ?? ''}`), body: bodies(), broke: document.body.innerText.includes('This screen broke'),
    aside: ['html', 'body', '#root', '.app', 'main', '.body'].filter((q) => document.querySelector(q)?.scrollLeft), style: [...document.querySelectorAll('.dock, .start')].filter((x) => x.getAttribute('style')).length,
    wide: [...document.querySelectorAll('main .scroll, .side-l')].filter((x) => x.scrollWidth > x.clientWidth && getComputedStyle(x).overflowX !== 'hidden').length,
  })
}
const acts = [
  ...Array(6).fill(`{ const l = document.querySelectorAll('.side .nav.task'); l[N % l.length]?.click() }`), `key('n',{c:1})`, `key('j',{c:1})`, `key(',',{c:1})`, `key('b',{c:1})`, `key('b',{c:1})`, `key('b',{c:1,a:1})`, `key('b',{c:1,a:1})`, `key('ArrowLeft',{a:1})`, `key('ArrowRight',{a:1})`, `key('Tab',{c:1})`,
  `key('/',{c:1})`, `key('k',{c:1})`, `key('Escape')`, `key('Escape')`, `document.querySelector('.title-r .drop .b')?.click()`, `key('m',{a:1})`, `key('o',{c:1})`,
  `{ const l = document.querySelectorAll('button[aria-expanded]:not([aria-haspopup])'); l[N % l.length]?.click() }`, `{ const l = document.querySelectorAll('button[aria-expanded]:not([aria-haspopup])'); l[N % l.length]?.click() }`,
  `document.querySelector('.panel .b.pri')?.click()`, `[...document.querySelectorAll('.review .bar .b')].find((b) => b.textContent === 'Chat')?.click()`, `key('k',{c:1})`,
  `[...document.querySelectorAll('.side > .nav')].find((b) => /Overview/.test(b.textContent))?.click()`, `document.querySelector('.side-p')?.click()`, `{ const l = document.querySelectorAll('[role=tab], .side-l > .nav'); l[N % l.length]?.click() }`, `{ const l = document.querySelectorAll('.skin, .orb'); l[N % l.length]?.click() }`,
]
await withEdge(async (p) => {
  const still = async (what) => {
    // What still moves is said, so a movement that never ends can be found.
    await until(p, `!moving().length && !document.querySelector('.leaving')`, `${what}: standing still`, 6000).catch(async (e) => { console.error(await p.run(`JSON.stringify(state())`)); throw e })
    const s = await p.run(`state()`)
    assert.deepEqual(s, { left: 0, moving: [], body, broke: false, aside: [], style: 0, wide: 0 }, what); assert.deepEqual(p.errors, [])
  }
  // A computer can have animations turned off, as on a Windows server. Movement is on until the test turns it off itself.
  await p.size(1440, 900); await p.media({ 'prefers-reduced-motion': 'no-preference' }); await p.open('?many&still&speed=50'); await until(p, `document.querySelectorAll('.nav.task').length > 8`, 'the tasks'); await p.run(inPage); await wait(1300)
  let body = await p.run('bodies()')

  await p.run(`task('${A}').click()`); await wait(500); await p.run(`task('${B}').click()`)
  await until(p, `document.querySelector('.chat-mid > .scroll, .review-m')?.getAnimations().some((a) => /translate\\(0px, -?6px\\)/.test(a.effect.getKeyframes()[0].transform))`, 'a chat comes in')
  const at = await p.run(`(() => { const r = task('${A}').getBoundingClientRect(); return { x: r.x + 60, y: r.y + r.height / 2, button: 'left', clickCount: 1 } })()`)
  await p.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', ...at }); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', ...at })
  await until(p, `document.querySelector('.title-l h1')?.title === '${A}'`, 'the click in the middle', 500)
  await still('after a click in the middle')
  await p.key('n', { ctrl: true }); await p.type('Right away')
  assert.equal(await p.run(`document.querySelector('.start textarea').value`), 'Right away', 'what you type right after Ctrl N lands in the box'); await wait(500)
  // Quickly through the chats: the first one moves, the others stand there.
  assert.equal(await p.run(`(async () => { let n = 0; const l = [...document.querySelectorAll('.side .nav.task')].slice(0, 10); for (const b of l) { b.click(); await sleep(33); if (b !== l[0]) n += document.querySelector('.chat-mid > .scroll, .review-m').getAnimations().length } return n })()`), 0, 'holding a key doesn’t flicker')
  await still('after ten chats')

  const log = []
  // 65532 once left a rolling number that never ended, so it always runs first.
  for (const [from, sizes] of [[65532, [[1440, 900]]], [first, [[1440, 900], [960, 640], [620, 500], [2560, 1300]]]]) {
    seed = from
    try {
      for (const [w, h] of sizes) {
        await p.size(w, h); await wait(300)
        for (let i = 0; i < 250; i++) { const a = acts[rnd(acts.length)].replaceAll('N', rnd(1000)), ms = [0, 0, 16, 40, 90, 200][rnd(6)]; log.push(`${a}, ${ms} ms`); await p.run(`(async () => { ${a}; await sleep(${ms}) })()`); assert.deepEqual(p.errors, []) }
        await still(`${w} x ${h}`)
      }
    } catch (e) { console.error(`Start number ${from}. The last steps were:\n${log.slice(-10).join('\n')}`); throw e }
  }

  await p.size(1440, 900); await p.run(`(async () => { for (let i = 0; i < 4; i++) { key('Escape'); await sleep(60) } })()`)
  // Turned off in the middle of a movement: that one stops too. The browser tells the page about Windows with its next frame.
  const frame = () => p.run(`new Promise((r) => requestAnimationFrame(() => setTimeout(r)))`), moves = `moving().filter((a) => !(a instanceof CSSAnimation || a instanceof CSSTransition)).length`
  for (const [off, turn, back] of [
    ['the switch of the app', () => p.run(`document.documentElement.dataset.motion = 'off'`), () => p.run(`delete document.documentElement.dataset.motion`)],
    ['the one of Windows', () => p.media({ 'prefers-reduced-motion': 'reduce' }), () => p.media({ 'prefers-reduced-motion': 'no-preference' })],
  ]) {
    // Slowed down, so that the movement is still there when it's turned off, also on a slow computer.
    await p.run(`(async () => { key('n',{c:1}); await sleep(700); key(',',{c:1}); await sleep(0); for (const a of document.getAnimations()) a.playbackRate = .01 })()`)
    assert.ok(await p.run(moves) > 0, 'something moves'); await turn(); await frame()
    assert.equal(await p.run(moves), 0, `what moved stops with ${off}`); assert.equal(await p.run(`document.querySelectorAll('.leaving').length`), 0); await back(); await p.run(`key('Escape')`); await wait(300)
  }
  for (const off of ['the switch of the app', 'the one of Windows']) {
    // Through the settings, as you would do it.
    // Each step waits for what it presses: the settings come in a file of their own.
    const motion = (to) => p.run(`(async () => {
      const there = async (f) => { for (let i = 0; i < 400; i++) { const x = f(); if (x) return x; await sleep(50) } throw new Error('Not there: ' + f) }, one = (q) => there(() => document.querySelector(q))
      if (!document.querySelector('.set-page')) key(',',{c:1}); await one('.set-page'); await sleep(300); if (!document.querySelector('.side-l')) key('b',{c:1}); (await there(() => [...document.querySelectorAll('.side-l .nav')].find((b) => /^Appearance/.test(b.textContent.trim())))).click();
      (await there(() => [...document.querySelectorAll('[role=tab]')].find((b) => b.textContent === 'Text and layout'))).click(); (await there(() => [...document.querySelectorAll('[role=radiogroup][aria-label=Motion] button')].find((b) => b.textContent === '${to}'))).click(); await sleep(300); key('Escape'); await sleep(300)
    })()`)
    if (off.includes('app')) { await motion('Off'); assert.equal(await p.run(`document.documentElement.dataset.motion`), 'off') }
    else { await motion('Full'); await p.media({ 'prefers-reduced-motion': 'reduce' }); await frame() }
    const n = await p.run(`(async () => { const n = []; for (const a of [() => key('n',{c:1}), () => key('b',{c:1}), () => key('b',{c:1}), () => task('${B}')?.click(), () => key('b',{c:1,a:1}), () => key('b',{c:1,a:1}), () => key(',',{c:1}), () => document.querySelector('.skin')?.click(), () => key('Escape')]) { a(); await sleep(0); n.push(...moving().filter((x) => !(x instanceof CSSAnimation || x instanceof CSSTransition)).map((x) => x.effect.target.className + ' ' + JSON.stringify(x.effect.getKeyframes())), ...[...document.querySelectorAll('.leaving')].map((x) => x.className)); await sleep(60) } return n })()`)
    assert.deepEqual(n, [], `nothing moves with ${off}`)
  }
  assert.deepEqual(p.errors, [])

  // The light that comes by itself: it shows, takes no click, and is gone again. With motion off there is none.
  await p.media({ 'prefers-reduced-motion': 'no-preference' })
  const light = async (q, what, ms = 4000) => {
    await until(p, `!!document.querySelector('${q}')`, what, ms)
    assert.ok(await p.run(`[...document.querySelectorAll('${q}')].every((x) => getComputedStyle(x).pointerEvents === 'none')`), `${what} takes no click`)
    await until(p, `!document.querySelector('${q}')`, `${what} is gone again`, 3000)
  }
  // The effort is plain words now: choosing Max throws no sparks, and the planet on the start screen stands still.
  const max = async () => { await p.key('n', { ctrl: true }); await wait(300); await p.run(`document.querySelector('.start [data-shot=pick]').click()`); await wait(300); await p.run(`[...document.querySelectorAll('.effort-s button')].at(-1)?.click()`); await wait(300) }
  await p.open('?full&speed=50'); await until(p, `document.querySelectorAll('.nav.task').length > 8`, 'the tasks'); await p.run(`localStorage.setItem('settings', JSON.stringify({ planet: 'both' }))`); await p.open('?full&speed=50&keep', true); await until(p, `document.querySelectorAll('.nav.task').length > 8`, 'the tasks'); await p.run(inPage); await wait(800)
  await max(); assert.equal(await p.run(`document.querySelectorAll('.spark').length`), 0, 'no sparks at Max'); await p.key('Escape'); await wait(300)
  await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1400, y: 300 }); await wait(100)
  assert.equal(await p.run(`document.querySelector('.start .sky .turn').style.rotate`), '', 'the planet on the start screen stands still')
  await p.run(`task('Fix double charge on retry').click()`); await wait(600)
  // A full list can leave 150px or less below the tasks. The planet then stays mounted but CSS hides it.
  const showHorizon = async () => {
    await p.size(1440, 1200)
    await until(p, `document.querySelector('.side .horizon .planet')?.getBoundingClientRect().width > 0`, 'a visible sidebar planet before merging')
  }
  await showHorizon()
  await until(p, `[...document.querySelectorAll('main button')].some((b) => /^Merge into/.test(b.textContent.trim()))`, 'the button to merge')
  await p.run(`[...document.querySelectorAll('main button')].find((b) => /^Merge into/.test(b.textContent.trim())).click()`)
  assert.ok(await p.run(() => document.querySelector('.side .horizon > div') !== null), 'the saved sidebar planet is present')
  // It doesn't need you any more, so the count of the overview rolls down.
  await until(p, `document.querySelector('.ov-count.rolling')?.dataset.now === '6'`, 'a count that rolls', 2000)
  await light('.side .horizon .shoot', 'a shooting star after the merge', 14_000)
  await p.size(1440, 900)
  // Everything that needs you goes at once: the overview's planet lights up.
  await p.run(`(async () => { const press = async (q, t) => { for (let i = 0; i < 400; i++) { const b = [...document.querySelectorAll(q)].find((b) => t.test(b.textContent)); if (b) return b.click(); await sleep(50) } throw new Error('Not there: ' + q + t) }; for (const b of document.querySelectorAll('.side .nav.task.you')) b.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true })); await sleep(100); [...document.querySelectorAll('.side > .nav')].find((b) => /Overview/.test(b.textContent)).click(); await sleep(600);
    document.querySelector('.picks [aria-haspopup=menu]').click(); await sleep(200); await press('.menu [role^=menuitem], .menu button', /delete/i);
    await press('.going .acts button', /delete/i) })()`)
  await light('.ov-calm .sky .flare', 'the sunrise when nothing needs you')
  await until(p, `!moving().length && !document.querySelector('.leaving, .spark, .shoot, .flare, .rolling')`, 'standing still after the light', 6000)
  await p.run(`document.documentElement.dataset.motion = 'off'`); await max(); await wait(400)
  assert.equal(await p.run(`document.querySelectorAll('.spark').length`), 0, 'no sparks with motion off')
  assert.deepEqual(p.errors, [])

  // With the sidebar on the right: it slides in from the right, the planet's light comes from there, the switch itself fades,
  // and fast switches still leave nothing behind.
  // The app writes its first settings once it has started, so the test's own settings go in after that.
  const right = async (q) => { await p.open(q); await until(p, `document.querySelectorAll('.nav.task').length > 8`, 'the tasks'); await p.run(`localStorage.setItem('settings', JSON.stringify({ sidebar: 'right', planet: 'both' }))`); await p.open(q + "&keep", true); await until(p, `document.querySelectorAll('.nav.task').length > 8`, 'the tasks'); await p.run(inPage); await wait(800) }
  await right('?full&speed=50')
  assert.equal(await p.run(`document.documentElement.dataset.side`), 'right')
  assert.equal(await p.run(`getComputedStyle(document.querySelector('.start .sky .turn')).animationDuration`), '0s', 'the planet of the start screen stands still, also with the sidebar on the right')
  assert.ok(await p.run(`document.querySelector('.app > main').nextElementSibling.matches('.side')`), 'the sidebar comes after the work, so Tab goes the way you see')
  const from = () => p.run(`(() => { const a = document.querySelector('.app > .side')?.getAnimations().find((x) => /translate/.test(x.effect.getKeyframes()[0]?.transform)); return a ? parseFloat(a.effect.getKeyframes()[0].transform.split('translate(')[1]) : null })()`)
  await p.key('b', { ctrl: true }); await wait(400); await p.key('b', { ctrl: true }); await wait(20)
  assert.ok((await from()) > 0, 'the sidebar slides in from the right')
  await wait(400)
  await p.run(`task('Fix double charge on retry').click()`); await wait(600)
  await showHorizon()
  await until(p, `[...document.querySelectorAll('main button')].some((b) => /^Merge into/.test(b.textContent.trim()))`, 'the button to merge')
  await p.run(`[...document.querySelectorAll('main button')].find((b) => /^Merge into/.test(b.textContent.trim())).click()`)
  await until(p, `!!document.querySelector('.side .horizon .shoot')`, 'a shooting star on the right', 14_000)
  const shoot = await p.run(`(() => { const k = document.querySelector('.side .horizon .shoot').getAnimations()[0].effect.getKeyframes(), x = (t) => parseFloat(t.split('translate(')[1]); return { a: x(k[0].transform), b: x(k.at(-1).transform), flip: k[0].transform.includes('scale(-1, 1)') } })()`)
  assert.ok(shoot.flip && shoot.a < shoot.b, 'the shooting star comes from the chat, now on the left')
  await light('.side .horizon .shoot', 'the shooting star on the right', 100)
  await p.size(1440, 900)
  // The switch itself fades like a theme, and is kept.
  await p.run(`(async () => { key(',',{c:1}); await sleep(300); document.querySelectorAll('[role=tab]')[1].click(); await sleep(400) })()`)
  const flipTo = (t) => p.run(`(async () => { [...document.querySelectorAll('[role=radiogroup][aria-label=Sidebar] button')].find((b) => b.textContent === '${t}').click(); await sleep(0); return !!document.querySelector('.old.veil') })()`)
  assert.ok(await flipTo('Left'), 'the switch to the left fades'); assert.equal(await p.run(`document.documentElement.dataset.side`), undefined)
  assert.ok(await p.run(`document.querySelector('.app > .side').nextElementSibling.matches('main')`), 'on the left the sidebar comes first')
  await wait(400); assert.ok(await flipTo('Right'), 'the switch to the right fades'); await wait(400)
  assert.equal(await p.run(`JSON.parse(localStorage.getItem('settings')).sidebar`), 'right', 'the side is kept for the next start')
  await p.key('Escape'); await wait(300)
  await right('?many&still&speed=50'); body = await p.run('bodies()')
  seed = first
  try {
    for (const [w, h] of [[1440, 900], [620, 500]]) {
      await p.size(w, h); await wait(300)
      for (let i = 0; i < 150; i++) { const a = acts[rnd(acts.length)].replaceAll('N', rnd(1000)), ms = [0, 0, 16, 40, 90, 200][rnd(6)]; log.push(`${a}, ${ms} ms`); await p.run(`(async () => { ${a}; await sleep(${ms}) })()`); assert.deepEqual(p.errors, []) }
      await still(`sidebar right, ${w} x ${h}`)
    }
  } catch (e) { console.error(`Sidebar right, start number ${first}. The last steps were:\n${log.slice(-10).join('\n')}`); throw e }
  assert.deepEqual(p.errors, [])
  console.log('1,300 fast switches left nothing behind, also with the sidebar on the right, and no click or letter got lost')
})
