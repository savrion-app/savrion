// How the movements feel, measured: every frame of each key movement, at normal speed and with the processor 4 times slower.
// A frame over 16.7 ms is a dropped frame. Content that jumps (layout shift) and movements of anything but transform
// and opacity are named. `node test/motion-feel.mjs` checks; with RECORD=<folder> it also keeps a short film of each.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const RECORD = process.env.RECORD, only = process.argv[2]
/// What may change while it moves: what the compositor does alone, and colours of a hover, which only paint.
const CHEAP = /^(transform|opacity|translate|scale|rotate|background-color|background|color|fill|stroke|box-shadow|filter|--.*)$/
const LAYOUT = /^(width|height|left|top|right|bottom|margin.*|padding.*|inset.*|font-size|line-height|grid-template.*|flex.*)$/

const inPage = () => {
  window.sleep = (ms) => new Promise((r) => setTimeout(r, ms))
  window.key = (k, o = {}) => (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: k, ctrlKey: !!o.c, altKey: !!o.a, shiftKey: !!o.s, bubbles: true, cancelable: true }))
  window.$ = (q) => document.querySelector(q)
  window.byText = (q, t) => [...document.querySelectorAll(q)].find((x) => t.test(x.textContent.trim()))
  /// Every frame for `ms`, what moved in them, and what jumped.
  window.measure = (ms, act) => new Promise((done) => {
    // A frame's own work: from its animation frame until the page is drawn and the next task can run. A gap between frames
    // that is longer than that work was the computer, not the page: on a busy computer the browser gets its turn later.
    const frames = [], work = [], shifts = [], long = [], moved = new Map(), ch = new MessageChannel()
    let began = 0
    ch.port1.onmessage = () => { if (!work.length) shown = +(performance.now() - pressed).toFixed(1); work.push(+(performance.now() - began).toFixed(1)) }
    let shown = 0
    const po = new PerformanceObserver((l) => { for (const e of l.getEntries()) shifts.push({ v: +e.value.toFixed(4), input: e.hadRecentInput, from: (e.sources ?? []).map((s) => s.node?.className || s.node?.nodeName || '?').join(' | ').slice(0, 160) }) })
    po.observe({ type: 'layout-shift' })
    const lo = new PerformanceObserver((l) => { for (const e of l.getEntries()) long.push(Math.round(e.duration)) })
    try { lo.observe({ type: 'long-animation-frame' }) } catch { /* older browser */ }
    const look = () => {
      for (const a of document.getAnimations()) {
        if (a.playState !== 'running') continue
        const t = a.effect?.target, who = `${t?.className?.baseVal ?? t?.className ?? t?.nodeName}`.slice(0, 50) + (a.effect?.pseudoElement ?? '')
        const props = a.transitionProperty ? [a.transitionProperty] : [...new Set(a.effect.getKeyframes().flatMap((k) => Object.keys(k)).filter((k) => !['offset', 'easing', 'composite', 'computedOffset'].includes(k)))]
        for (const p of props) moved.set(`${who}: ${p}`, (a.animationName ?? a.transitionProperty ?? 'script'))
      }
    }
    let last = performance.now()
    const t0 = last
    const tick = (t) => {
      frames.push(+(t - last).toFixed(1)); last = t; began = performance.now(); ch.port2.postMessage(0); look()
      if (t - t0 < ms) requestAnimationFrame(tick)
      else { po.disconnect(); lo.disconnect(); done({ frames: frames.slice(1), work, shown, shifts, long, moved: [...moved.keys()], failed }) }
    }
    let failed = null
    let pressed = 0
    requestAnimationFrame((t) => { last = t; pressed = performance.now(); Promise.resolve().then(act).catch((e) => { failed = String(e) }).then(() => requestAnimationFrame(tick)) })
    setTimeout(() => done({ frames, shifts, long, moved: [...moved.keys()], failed: failed ?? 'no frames' }), ms + 5000)
  })
}

/// The key movements. `set` makes the screen ready, `act` is the movement, `ms` how long it is watched.
const send = (box, text) => `(async () => { const t = $('${box} textarea'); t.focus(); document.execCommand('insertText', false, '${text}'); await sleep(30); key('Enter') })()`
const chat = (t) => `(async () => { byText('.side .nav.task', ${t})?.click(); await sleep(400) })()`
const scenes = [
  { name: 'hover-row', set: `key('Escape')`, act: `$('.side .nav.task:nth-of-type(3)')?.dispatchEvent(new MouseEvent('mouseover', { bubbles: true }))`, ms: 300 },
  { name: 'model-menu', set: `key('n',{c:1})`, act: `$('.start [data-shot=pick]').click()`, ms: 400 },
  { name: 'model-menu-close', act: `key('Escape')`, ms: 300 },
  { name: 'plus-menu', act: `$('.start .box [aria-haspopup]')?.click()`, ms: 400, after: `key('Escape')` },
  { name: 'first-send', set: `key('n',{c:1})`, act: send('.start', 'Make the order page load faster'), ms: 1400 },
  { name: 'reply-streams', set: chat('/Where do we round/'), act: send('.dock', 'And for the old orders?'), ms: 3000 },
  { name: 'status-done', act: `(async () => { for (let i = 0; i < 400 && byText('.side .nav.task', /Where do we round/)?.querySelector('[aria-label=Working]'); i++) await sleep(50) })()`, ms: 500 },
  { name: 'toast', act: send('.dock', 'stop'), ms: 600 },
  { name: 'switch-chat', act: `byText('.side .nav.task', /Keys for old orders/)?.click()`, ms: 500 },
  { name: 'panel-open', you: true, set: chat('/Upgrade to Vite/'), act: `key('b',{c:1,a:1})`, ms: 450 },
  { name: 'panel-tab', act: `[...document.querySelectorAll('.panel-h .tabs [role=tab]')].find((x) => x.getAttribute('aria-selected') === 'false')?.click()`, ms: 400 },
  { name: 'panel-close', you: true, act: `key('b',{c:1,a:1})`, ms: 450 },
  { name: 'sidebar-close', you: true, act: `key('b',{c:1})`, ms: 450 },
  { name: 'sidebar-open', you: true, act: `key('b',{c:1})`, ms: 450 },
  { name: 'settings-tab', set: `key(',',{c:1})`, act: `(async () => { for (let i = 0; i < 40 && !$('[role=tab]'); i++) await sleep(50); [...document.querySelectorAll('[role=tab]')].find((x) => x.getAttribute('aria-selected') === 'false')?.click() })()`, ms: 450 },
  { name: 'segmented', act: `[...document.querySelectorAll('.seg [role=radio], .seg button')].find((x) => x.getAttribute('aria-checked') === 'false' || x.getAttribute('aria-selected') === 'false')?.click()`, ms: 400 },
  { name: 'switch', act: `document.querySelector('.tog')?.click()`, ms: 400, after: `document.querySelector('.tog')?.click()` },
  { name: 'new-row', set: `key('Escape'); key('n',{c:1})`, act: send('.start', 'Check the footer links'), ms: 900 },
]

const film = async (p, name) => {
  if (!RECORD) return async () => {}
  const frames = [], dir = mkdtempSync(join(tmpdir(), 'savrion-film-'))
  p.on('Page.screencastFrame', (f) => { frames.push(f); void p.cdp('Page.screencastFrameAck', { sessionId: f.sessionId }) })
  await p.cdp('Page.startScreencast', { format: 'jpeg', quality: 85, everyNthFrame: 1 })
  return async () => {
    await p.cdp('Page.stopScreencast'); p.on('Page.screencastFrame')
    if (frames.length < 2) return rmSync(dir, { recursive: true, force: true })
    // Each picture stands as long as it stood on the screen, so the film plays at the real speed.
    let list = ''
    frames.forEach((f, i) => {
      const file = join(dir, `${String(i).padStart(4, '0')}.jpg`); writeFileSync(file, Buffer.from(f.data, 'base64'))
      const next = frames[i + 1]?.metadata.timestamp ?? f.metadata.timestamp + 0.4
      list += `file '${file.replaceAll('\\', '/')}'\nduration ${Math.max(0.02, next - f.metadata.timestamp).toFixed(3)}\n`
    })
    list += `file '${join(dir, `${String(frames.length - 1).padStart(4, '0')}.jpg`).replaceAll('\\', '/')}'\n`
    writeFileSync(join(dir, 'list.txt'), list); mkdirSync(RECORD, { recursive: true })
    const r = spawnSync('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'concat', '-safe', '0', '-i', join(dir, 'list.txt'), '-vf', 'fps=50,scale=960:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=sierra2_4a', join(RECORD, `${name}.gif`)], { windowsHide: true })
    if (r.status) console.error(String(r.stderr))
    rmSync(dir, { recursive: true, force: true })
  }
}

const report = []
await withEdge(async (p) => {
  await p.size(1440, 900); await p.open('?full'); await until(p, `document.querySelectorAll('.nav.task').length > 8`, 'the tasks'); await p.run(inPage); await wait(1500)
  // The first time loads what a screen needs; after that it's how it feels every day.
  for (const [slow, round] of [[1, 'cold'], [1, 'warm'], [4, 'warm']]) {
    await p.cdp('Emulation.setCPUThrottlingRate', { rate: slow })
    for (const s of scenes) {
      if (only && !s.name.includes(only)) continue
      if (s.set) { await p.run(`(async () => { ${s.set} })()`); await wait(700) }
      const stop = round === 'warm' && slow === 1 ? await film(p, s.name) : async () => {}
      const r = await p.run(`measure(${s.ms}, () => ${s.act})`)
      await stop()
      if (s.after) { await p.run(`(async () => { ${s.after} })()`); await wait(300) }
      await wait(250)
      const f = r.frames, over = f.filter((x) => x > 16.7 * 1.25), worst = Math.max(...f), busy = Math.max(0, ...r.work.slice(1)), answer = r.work[0] ?? 0
      const layout = r.moved.filter((m) => LAYOUT.test(m.split(': ')[1])), other = r.moved.filter((m) => !CHEAP.test(m.split(': ')[1]) && !LAYOUT.test(m.split(': ')[1]))
      const shift = r.shifts.reduce((a, x) => a + x.v, 0)
      const row = { scene: s.name, cpu: `${slow}x ${round}`, frames: f.length, dropped: over.length, worst, busy, shown: r.shown, overBudget: r.work.slice(1).filter((x) => x > 16.7).length, answer, shift: +shift.toFixed(4), long: r.long, layout, other, shifts: r.shifts.slice(0, 3), failed: r.failed }
      report.push(row); print(row)
    }
  }
  // With less motion nothing breathes, and the sun stands still.
  await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 })
  await p.run(`document.documentElement.dataset.motion = 'less'`); await wait(300)
  assert.deepEqual(await p.run(`document.getAnimations().map((a) => a.animationName).filter((n) => n === 'breathe' || n === 'shine')`), [], 'nothing breathes with less motion')
  assert.equal(await p.run(`document.documentElement.hasAttribute('data-alive')`), false)
  assert.deepEqual(p.errors, [])
})
function print(r) {
  console.log(`${r.cpu.padEnd(8)} ${r.scene.padEnd(18)} on screen after ${r.shown} ms (that frame ${r.answer} ms), then ${String(r.frames).padStart(3)} frames of at most ${r.busy} ms work (${r.overBudget} over 16.7), gaps: ${r.dropped} over 21 ms, worst ${r.worst} ms, shift ${r.shift}${r.long.length ? `, long ${r.long}` : ''}${r.failed ? `, FAILED ${r.failed}` : ''}${r.layout.length ? `\n      layout: ${r.layout.join('; ')}` : ''}${r.other.length ? `\n      other: ${r.other.join('; ')}` : ''}${r.shifts.length ? `\n      shifts: ${JSON.stringify(r.shifts)}` : ''}`)
}
// Only transform and opacity move, and nothing in the chat jumps by itself. Moving the sidebar or the panel is your own doing:
// there the chat glides along, though the browser counts it as a shift because the test presses no real key.
for (const r of report) {
  assert.ok(!r.failed, `${r.scene}: ${r.failed}`)
  assert.deepEqual(r.layout.filter((x) => !/^toast-in: height$/.test(x)), [], `${r.scene}: only transform and opacity move (the toast slot's height is left on purpose)`)
  if (!scenes.find((s) => s.name === r.scene).you) assert.deepEqual(r.shifts.filter((x) => /\brow r-/.test(x.from)), [], `${r.scene}: the chat doesn't jump`)
}
