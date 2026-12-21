// How smooth the window feels under load: switching chats, scrolling a long chat, a long answer that streams in, typing while
// it streams, Review with a big diff, the sidebar with 5,000 tasks and the Settings pages. Only measures and prints, to compare
// a change before and after. Headless, as every test here. Clicks and keys are real input events, so Event Timing sees them.
// SAVRION_DEMO=<demo build> SLOW=4 ROUNDS=5 node test/smooth.mjs [switch scroll stream type review side settings]
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, rounds = +(process.env.ROUNDS ?? 5), slow = +(process.env.SLOW ?? 1), only = process.argv.slice(2)
const median = (a) => { a = a.filter((x) => !Number.isNaN(x)); return a.length ? [...a].sort((x, y) => x - y)[a.length >> 1] : NaN }
const p95 = (a) => (a.length ? [...a].sort((x, y) => x - y)[Math.min(a.length - 1, Math.floor(a.length * 0.95))] : NaN)
const max = (a) => (a.length ? Math.max(...a) : 0)
const r0 = (x) => Math.round(x), r1 = (x) => Math.round(x * 10) / 10
const out = { slow }

// What the page records from its first line on: long tasks, slow input events and layout shifts.
const watch = `(() => {
  const p = window.__p = { lt: [], ev: [], ls: [] }
  const ob = (type, f, o = {}) => { try { new PerformanceObserver((l) => { for (const e of l.getEntries()) f(e) }).observe({ type, ...o }) } catch {} }
  ob('longtask', (e) => p.lt.push({ s: e.startTime, d: e.duration }))
  ob('event', (e) => p.ev.push({ n: e.name, s: e.startTime, d: e.duration, delay: e.processingStart - e.startTime, run: e.processingEnd - e.processingStart, id: e.interactionId }), { durationThreshold: 16 })
  ob('layout-shift', (e) => p.ls.push({ s: e.startTime, v: e.value, input: e.hadRecentInput, by: e.sources.map((x) => (x.node?.nodeType === 1 ? x.node.tagName.toLowerCase() + '.' + [...x.node.classList].join('.') : x.node?.nodeName) + ' x' + Math.round(x.previousRect.x) + '>' + Math.round(x.currentRect.x) + ' w' + Math.round(x.previousRect.width) + '>' + Math.round(x.currentRect.width) + ' y' + Math.round(x.previousRect.y) + '>' + Math.round(x.currentRect.y) + ' h' + x.previousRect.height + '>' + x.currentRect.height) }))
  // Waits, from the next pointer down, until __cond() is true in a frame, then for that frame to be painted.
  window.__arm = () => { let t0 = null; addEventListener('pointerdown', (e) => { t0 = e.timeStamp }, { capture: true, once: true }); addEventListener('keydown', (e) => { t0 ??= e.timeStamp }, { capture: true, once: true })
    const armed = performance.now(); window.__w = new Promise((res) => { const tick = () => { if (performance.now() - armed > 15000) return res({ ms: NaN, lt: [], late: true }); if (t0 !== null && window.__cond()) { const c = new MessageChannel(); c.port1.onmessage = () => { const t1 = performance.now(); res({ ms: t1 - t0, lt: p.lt.filter((x) => x.s + x.d >= t0 && x.s <= t1).map((x) => x.d) }) }; c.port2.postMessage(0) } else requestAnimationFrame(tick) }; requestAnimationFrame(tick) }) }
  // Frames on the clock between two calls.
  window.__frames = () => { const f = []; let on = true, last = performance.now(); const t = (n) => { f.push(n - last); last = n; if (on) requestAnimationFrame(t) }; requestAnimationFrame(t); return () => { on = false; return f } }
})()`

await withEdge(async (p) => {
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: watch })
  await p.cdp('Performance.enable', { timeDomain: 'threadTicks' })
  const cpu = async () => { const m = Object.fromEntries((await p.cdp('Performance.getMetrics')).metrics.map((x) => [x.name, x.value])); return (m.ScriptDuration + m.RecalcStyleDuration + m.LayoutDuration) * 1000 }
  const mouse = (type, x, y, more = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1, ...more })
  const spot = (s, t = null) => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].find((x) => x.checkVisibility() && (${str(t)} === null || [x.title, x.ariaLabel, x.innerText].some((v) => v?.trim().startsWith(${str(t)})))); if (!e) throw new Error('Not there: ' + ${str(s)} + ' ' + ${str(t)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
  /// Clicks like a person, and gives how long until `cond` is painted, with the long tasks in between.
  const timed = async (s, t, cond) => {
    const [x, y] = await spot(s, t)
    await mouse('mouseMoved', x, y, { button: 'none' }); await wait(60)
    await p.run(`window.__cond = () => (${cond}); window.__arm()`)
    const a = await cpu()
    await mouse('mousePressed', x, y); await mouse('mouseReleased', x, y)
    const r = await p.run('window.__w')
    // Processor time of the page itself, which stays about the same when other programs keep this computer busy.
    r.cpu = (await cpu()) - a
    return r
  }
  const start = async (q, w = 1366, h = 820) => {
    await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 })
    await p.size(w, h); await p.open(q); await until(p, `document.querySelector('.side .nav.task') && document.documentElement.dataset.parts !== undefined`, 'the sidebar', 60_000); await wait(800)
    await p.cdp('Emulation.setCPUThrottlingRate', { rate: slow })
  }
  const want = (n) => !only.length || only.includes(n)
  const chatShows = (title, code = false) => `document.querySelector('.title h1')?.innerText.startsWith(${str(title)}) && document.querySelector('[data-chat] .rows .row')${code ? ` && document.querySelector('[data-chat] .rows .codebox:not(.cb-wait)')` : ''}`

  if (want('switch')) {
    // Short chats, a chat full of code, and one of 10,000 messages with code and diffs. The first visit reads the chat; later ones have it.
    const short = ['Keys for old orders', 'Show cancelled lessons', 'Upgrade to Vite 8', 'Code in answers'], long = 'Ten thousand messages'
    const cold = { short: [], long: [] }, warm = { short: [], long: [] }, lts = [], cpus = { cold: { short: [], long: [] }, warm: { short: [], long: [] } }
    for (let r = 0; r < Math.max(2, Math.ceil(rounds / 2)); r++) {
      await start('?full&still&many&codes')
      const met = new Set()
      for (let k = 0; k < 3; k++) for (const title of [short[0], long, short[1], short[2], long, short[3]]) {
        const x = await timed('.nav.task', title, chatShows(title, title === long))
        ;(met.has(title) ? warm : cold)[title === long ? 'long' : 'short'].push(x.ms); cpus[met.has(title) ? 'warm' : 'cold'][title === long ? 'long' : 'short'].push(x.cpu); met.add(title); lts.push(...x.lt)
        await wait(250)
      }
    }
    out.switch = { shortCold: r0(median(cold.short)), shortWarm: r0(median(warm.short)), shortWarmMax: r0(max(warm.short)), longCold: r0(median(cold.long)), longWarm: r0(median(warm.long)), longWarmMax: r0(max(warm.long)), longTasks: lts.length, longestTask: r0(max(lts)), cpuShortCold: r0(median(cpus.cold.short)), cpuShortWarm: r0(median(cpus.warm.short)), cpuLongCold: r0(median(cpus.cold.long)), cpuLongWarm: r0(median(cpus.warm.long)) }
  }

  if (want('scroll')) {
    const res = []
    for (let r = 0; r < Math.max(1, rounds >> 1); r++) {
      await start('?full&still&many&codes')
      await timed('.nav.task', 'Ten thousand messages', chatShows('Ten thousand messages', true)); await wait(800)
      const [x, y] = await p.run(`(() => { const r = document.querySelector('[data-chat]').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
      await mouse('mouseMoved', x, y, { button: 'none' })
      const a = await cpu(), t0 = await p.run(`window.__stop = window.__frames(); performance.now()`)
      // Up with the wheel, about a screen every 4 frames, like a quick flick.
      for (let i = 0; i < 120; i++) { await p.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY: -240 }); await wait(16) }
      await wait(300)
      const f = await p.run(`window.__stop()`), lt = await p.run(`__p.lt.filter((x) => x.s >= ${t0}).map((x) => x.d)`), b = await cpu()
      res.push({ frames: f, lt, cpu: b - a, ls: await p.run(`__p.ls.filter((x) => x.s >= ${t0}).reduce((n, x) => n + (x.input ? 0 : x.v), 0)`) })
    }
    const f = res.flatMap((x) => x.frames.slice(1)), lt = res.flatMap((x) => x.lt)
    out.scroll = { fps: r1(1000 / (f.reduce((a, b) => a + b, 0) / f.length)), p95Frame: r1(p95(f)), framesOver33: f.filter((x) => x > 33.4).length, of: f.length, longTasks: lt.length, longestTask: r0(max(lt)), cpuMs: r0(median(res.map((x) => x.cpu))), shift: r1(median(res.map((x) => x.ls))) }
  }

  // A long answer: words, lists, a table and every kind of code block, a few times over.
  const answer = (await import('node:fs')).readFileSync(new URL('../src/demo-code.ts', import.meta.url), 'utf8')
  const codes = [...answer.matchAll(/```[\s\S]*?```/g)].map((m) => m[0].replace(/\\n/g, '\n').replace(/\\'/g, "'").replace(/\$\{plans\}/g, '  { id: 1 },\n  { id: 2 },'))
  const longAnswer = Array.from({ length: 3 }, (_, k) => [`### Part ${k + 1}: what changed and why`, 'The retry now sends the same key every time, so the bank sees one charge. Older orders get a key the first time they are retried, and the migration adds the empty column.', '- `payments/keys.ts` makes one key per order\n- `payments/retry.ts` sends it with each try\n- the tests cover a dropped connection', ...codes.slice(0, 6), '| What | Before | After |\n| --- | --- | --- |\n| Charges per retry | 2 | 1 |\n| Tests | 38 | 41 |', 'That is all for this part.'].join('\n\n')).join('\n\n')
  const streamed = async (typing) => {
    const res = []
    for (let r = 0; r < Math.max(1, rounds >> 1); r++) {
      await start('?full&still&codes')
      await timed('.nav.task', 'Code in answers', chatShows('Code in answers', true)); await wait(600)
      if (typing) { await p.run(`document.querySelector('.box textarea').focus()`) }
      const a = await cpu(), t0 = await p.run(`window.__stop = window.__frames(); window.__n = null; window.savrionDemo.stream('Code in answers', ${str(longAnswer)}, 6, 16).then((n) => { window.__n = n }); performance.now()`)
      const keys = []
      if (typing) {
        // Typing at about 10 keys a second while it streams.
        const word = 'please also check the refund path and the old orders '
        for (let i = 0; i < 400; i++) {
          if (await p.run('window.__n !== null')) break
          const ch = word[i % word.length]
          await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: ch, text: ch, windowsVirtualKeyCode: ch === ' ' ? 32 : ch.toUpperCase().charCodeAt(0) }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: ch, windowsVirtualKeyCode: ch === ' ' ? 32 : ch.toUpperCase().charCodeAt(0) })
          keys.push(ch); await wait(100)
        }
      }
      await until(p, 'window.__n !== null', 'the answer', 300_000)
      const t1 = await p.run('performance.now()'), f = await p.run('window.__stop()'), b = await cpu(), n = await p.run('window.__n')
      // SHIFTS=1 prints what moved.
      if (process.env.SHIFTS) console.error(await p.run(`JSON.stringify(__p.ls.filter((x) => x.s >= ${t0} && !x.input), null, 1)`))
      const lt = await p.run(`__p.lt.filter((x) => x.s >= ${t0}).map((x) => x.d)`), ls = await p.run(`__p.ls.filter((x) => x.s >= ${t0}).reduce((n, x) => n + (x.input ? 0 : x.v), 0)`)
      const ev = await p.run(`__p.ev.filter((x) => x.s >= ${t0} && ['keydown', 'keypress', 'keyup', 'input', 'beforeinput'].includes(x.n))`)
      // One number per key press: the longest of its events, as INP counts it.
      const per = new Map(); for (const e of ev) if (e.id) per.set(e.id, Math.max(per.get(e.id) ?? 0, e.d))
      const typed = typing ? await p.run(`document.querySelector('.box textarea').value.length`) : 0
      res.push({ f, lt, ls, cpu: (b - a) / n, secs: (t1 - t0) / 1000, n, keys: keys.length, typed, inp: [...per.values()], delays: ev.map((e) => e.delay) })
    }
    const f = res.flatMap((x) => x.f.slice(1)), lt = res.flatMap((x) => x.lt)
    const o = { fps: r1(1000 / (f.reduce((a, b) => a + b, 0) / f.length)), p95Frame: r1(p95(f)), framesOver33: f.filter((x) => x > 33.4).length, of: f.length, msPerToken: r1(median(res.map((x) => x.cpu))), tokens: res[0].n, longTasks: lt.length, longestTask: r0(max(lt)), shift: r1(median(res.map((x) => x.ls)) * 1000) / 1000 }
    if (typing) { const inp = res.flatMap((x) => x.inp); Object.assign(o, { keys: res.reduce((n, x) => n + x.keys, 0), keysOver50: inp.filter((x) => x > 50).length, worstKey: r0(max(inp)), p95Key: r0(p95(inp)), lost: res.reduce((n, x) => n + x.keys - x.typed, 0) }) }
    return o
  }
  if (want('stream')) out.stream = await streamed(false)
  if (want('type')) out.type = await streamed(true)

  if (want('review')) {
    const res = []
    for (let r = 0; r < Math.max(2, rounds >> 1); r++) {
      await start('?full&still&big', 1440, 900)
      res.push(await timed('.nav.task', 'Fix double charge', `document.querySelector('.review .sect') && document.querySelector('.review .dl, .review .num')`))
    }
    out.review = { open: r0(median(res.map((x) => x.ms))), cpu: r0(median(res.map((x) => x.cpu))), max: r0(max(res.map((x) => x.ms))), longestTask: r0(max(res.flatMap((x) => x.lt))) }
  }

  if (want('side')) {
    const res = [], find = [], ev = []
    for (let r = 0; r < Math.max(1, rounds >> 1); r++) {
      await start('?full&still&tasks', 1440, 900)
      // Every Older opened, so the list has thousands of lines.
      for (let i = 0; i < 4; i++) { const more = await p.run(`(() => { const b = [...document.querySelectorAll('.side-l .older[aria-expanded=false], .side-l .nav.quiet[aria-expanded=false]')][0]; if (!b) return false; b.click(); return true })()`); if (!more) break; await wait(400) }
      const n = await p.run(`document.querySelector('.side-l[aria-label="Your tasks"] > div').style.paddingBottom`)
      const [x, y] = await p.run(`(() => { const r = document.querySelector('.side-l[aria-label="Your tasks"]').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
      await mouse('mouseMoved', x, y, { button: 'none' })
      const t0 = await p.run(`window.__stop = window.__frames(); performance.now()`)
      for (let i = 0; i < 120; i++) { await p.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY: 300 }); await wait(16) }
      await wait(300)
      const f = await p.run('window.__stop()'), lt = await p.run(`__p.lt.filter((x) => x.s >= ${t0}).map((x) => x.d)`)
      res.push({ f, lt, n })
      // Ctrl K, then a few letters, one at a time: how long until the list of results is painted for each.
      await p.key('k', { ctrl: true }); await until(p, () => document.activeElement?.matches('.find-h input'), 'search')
      for (const ch of 'part 42') {
        await p.run(`window.__cond = () => document.querySelector('.find-h input').value.endsWith(${str(ch)}) && !!document.querySelector('.find-l'); window.__arm()`)
        await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: ch, text: ch, windowsVirtualKeyCode: ch === ' ' ? 32 : ch.toUpperCase().charCodeAt(0) }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: ch, windowsVirtualKeyCode: ch === ' ' ? 32 : ch.toUpperCase().charCodeAt(0) })
        find.push(await p.run('window.__w')); await wait(250)
      }
      ev.push(...await p.run(`__p.ev.filter((x) => x.s >= ${t0} && x.id).map((x) => x.d)`))
      await p.key('Escape')
    }
    const f = res.flatMap((x) => x.f.slice(1)), lt = res.flatMap((x) => x.lt)
    out.side = { fps: r1(1000 / (f.reduce((a, b) => a + b, 0) / f.length)), p95Frame: r1(p95(f)), framesOver33: f.filter((x) => x > 33.4).length, of: f.length, longTasks: lt.length, longestTask: r0(max(lt)), height: res[0].n, findKey: r0(median(find.map((x) => x.ms))), findKeyMax: r0(max(find.map((x) => x.ms))), findLongest: r0(max(find.flatMap((x) => x.lt))) }
  }

  if (want('settings')) {
    const first = [], pages = [], lts = []
    for (let r = 0; r < Math.max(1, rounds >> 1); r++) {
      await start('?full&still', 1440, 900)
      const x = await timed('.side-b .nav', 'Settings', `document.querySelector('.set-in')?.innerText.length > 40`); first.push(x.ms); lts.push(...x.lt)
      await wait(400)
      const names = (await p.run(`[...document.querySelectorAll('.side-l .nav')].map((e) => e.innerText.trim()).filter(Boolean)`)).filter((x) => x !== 'Plugins') // Plugins is a screen of its own
      const there = (name) => p.run(`[...document.querySelectorAll('.side-l .nav')].some((e) => e.checkVisibility() && e.innerText.trim().startsWith(${str(name)}))`)
      for (const k of [0, 1]) for (const name of names) {
        // A page such as Plugins opens a screen of its own: then Settings opens again first, untimed.
        if (!(await there(name))) { await p.run(`[...document.querySelectorAll('.side-b .nav')].at(-1).click()`); await until(p, `document.querySelector('.set-in')`, 'settings'); await wait(400); if (!(await there(name))) continue }
        const was = await p.run(`document.querySelector('.set-in')?.innerText.slice(0, 200)`)
        const y = await timed('.side-l .nav', name, `document.querySelector('.side-l .nav[aria-current], .side-l .nav.on')?.innerText.trim().startsWith(${str(name)}) && document.querySelector('.set-in')?.innerText.slice(0, 200) !== ${str(was)} && document.querySelector('.set-in')?.innerText.length > 20`)
        pages.push({ name, k, ms: y.ms, cpu: y.cpu }); if (y.late) console.error('late:', name); lts.push(...y.lt); await wait(200)
      }
    }
    const cold = pages.filter((x) => x.k === 0), warm = pages.filter((x) => x.k === 1), worst = cold.reduce((a, b) => (b.ms > a.ms ? b : a), cold[0])
    out.settings = { cpuPage: r0(median(pages.map((x) => x.cpu))), open: r0(median(first)), pageCold: r0(median(cold.map((x) => x.ms))), pageWarm: r0(median(warm.map((x) => x.ms))), worstPage: `${worst.name} ${r0(worst.ms)}`, longTasks: lts.length, longestTask: r0(max(lts)) }
  }
  if (p.errors.length) out.errors = p.errors.slice(0, 5)
})
console.log(JSON.stringify(out))
