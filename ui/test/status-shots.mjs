// Pictures of the task marks and the plan rings in the sidebar: dark and light, at 1366 and 900, close-ups, the rings on hover,
// and strips of frames that show how the marks move. Headless, nothing opens on the screen.
// `npx vite build --mode demo --outDir node_modules/.demo-look --emptyOutDir`, then
// `SAVRION_DEMO=<that folder> SHOTS=<folder> TAG=after node test/status-shots.mjs`.
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, withEdge, wait } from './edge.mjs'

const out = process.env.SHOTS ?? join(import.meta.dirname, '../node_modules/.shots'), tag = process.env.TAG ?? 'after'
mkdirSync(out, { recursive: true })
const themes = (process.env.THEMES ?? 'dark,light').split(','), widths = (process.env.WIDTHS ?? '1366,900').split(',').map(Number)
const Q = '?full&still&marks&clash&use=0,40,85,100,x'

await withEdge(async (p) => {
  const save = (name, png) => writeFileSync(join(out, `${tag}-${name}.png`), png)
  const clip = async (sel, scale = 2, pad = 0) => {
    const r = await p.run((s) => { const r = document.querySelector(s).getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height } }, sel)
    const c = { x: Math.max(0, r.x - pad), y: Math.max(0, r.y - pad), width: r.width + 2 * pad, height: r.height + 2 * pad, scale }
    return Buffer.from((await p.cdp('Page.captureScreenshot', { format: 'png', clip: c })).data, 'base64')
  }
  const start = async (q = Q) => { await p.open(q); await until(p, () => document.querySelector('.side-b .nav') && document.querySelector('.nav.task'), 'app'); await wait(500) }
  const mouse = (xy) => p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: xy[0], y: xy[1], button: 'none' })
  // The marks project and the footer, close up.
  const marks = () => p.run(() => {
    const rows = [...document.querySelectorAll('.side-l [data-line]')], i = rows.findIndex((r) => r.innerText.includes('pocket-ledger')), list = rows.slice(i, i + 10)
    const a = list[0].getBoundingClientRect(), b = list.at(-1).getBoundingClientRect(); document.body.dataset.shotTop = a.y; return { x: a.x, y: a.y, width: a.width, height: b.bottom - a.y }
  })
  const box = async (r, scale = 2) => Buffer.from((await p.cdp('Page.captureScreenshot', { format: 'png', clip: { ...r, scale } })).data, 'base64')

  for (const theme of themes) for (const w of widths) {
    await p.size(w, 860); await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'no-preference' })
    await start()
    await wait(300); save(`${theme}-${w}`, await p.shot())
    if (w !== widths[0]) continue
    save(`${theme}-marks-close`, await box(await marks(), 3))
    save(`${theme}-rings-close`, await clip('.side-b', 3))
    // Pointing at each ring shows its number and when it starts again.
    const rings = await p.run(() => [...document.querySelectorAll('.side-b .nav.use')].map((e) => { const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] }))
    for (const [i, xy] of rings.entries()) { await mouse(xy); await wait(350); save(`${theme}-rings-hover-${i}`, await clip('.side-b', 3)) }
    await mouse([900, 400])
  }

  if (process.env.QUICK) return
  // How they move: frames of the marks and of the rings, one strip each. The ready one finished 1.5 seconds before the page opened.
  await p.size(1366, 860); await p.media({ 'prefers-color-scheme': 'dark', 'prefers-reduced-motion': 'no-preference' })
  const strip = async (name, n, every, take) => {
    const frames = []
    for (let i = 0; i < n; i++) { const t0 = Date.now(); frames.push((await take()).toString('base64')); await wait(Math.max(0, every - (Date.now() - t0))) }
    return { name, frames }
  }
  await p.open(Q); await until(p, () => document.querySelector('.nav.task svg[aria-label=Ready]'), 'ready')
  const r = { ...(await marks()), width: 230 }
  const fade = await strip('marks-done-fade', 8, 750, () => box(r, 1.5))
  const live = await strip('marks-live', 10, 260, () => box(r, 1.5))
  // The rings fill when a number changes: Claude goes from 0 to 72.
  const first = await p.run(() => { const r = document.querySelector('.side-b .nav.use').getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height } })
  // How far the arc is, 12 times a second, to show that it fills in rather than jumps.
  const arc = await p.run(async () => {
    const a = document.querySelector('.side-b .nav.use :is(.g-arc, .fill)'), out = []
    dispatchEvent(new CustomEvent('demo-use', { detail: 72 }))
    for (let i = 0; i < 10; i++) { await new Promise((r) => setTimeout(r, 80)); out.push(getComputedStyle(document.querySelector('.side-b .nav.use :is(.g-arc, .fill)') ?? a).strokeDasharray.split(/[ ,]+/)[0]) }
    return out
  })
  console.log('arc while it fills:', arc.join(' '))
  await p.run(() => dispatchEvent(new CustomEvent('demo-use', { detail: 18 }))); await wait(900)
  await p.run(() => dispatchEvent(new CustomEvent('demo-use', { detail: 96 })))
  const fill = await strip('rings-fill', 8, 110, () => box(first, 2))
  await p.media({ 'prefers-color-scheme': 'dark', 'prefers-reduced-motion': 'reduce' })
  await start()
  const calm = await strip('marks-reduced-motion', 6, 250, async () => box({ ...(await marks()), width: 230 }, 1.5))
  const anims = await p.run(() => document.getAnimations().map((a) => a.animationName ?? a.transitionProperty))

  // 5,000 tasks: what moves is only what is drawn.
  await p.media({ 'prefers-color-scheme': 'dark', 'prefers-reduced-motion': 'no-preference' })
  await start('?full&still&tasks&marks')
  const many = await p.run(() => ({ tasks: document.querySelectorAll('.nav.task').length, moving: document.getAnimations().filter((a) => a.playState === 'running').length, paused: document.getAnimations().filter((a) => a.playState === 'paused').length }))
  console.log(JSON.stringify({ reducedMotion: anims, many }))

  for (const s of [live, fade, fill, calm]) {
    await p.run((s) => {
      document.documentElement.innerHTML = `<body style="margin:0;background:#0B0C0E;display:flex;gap:6px;padding:6px;width:max-content">${s.frames.map((f, i) => `<figure style="margin:0;color:#868A92;font:11px sans-serif"><img src="data:image/png;base64,${f}" style="display:block"><figcaption>${i + 1}</figcaption></figure>`).join('')}</body>`
    }, s)
    await wait(200)
    const size = await p.run(() => [document.body.scrollWidth, document.body.scrollHeight])
    await p.size(Math.min(4000, size[0]), size[1])
    save(s.name, await p.shot())
    await p.size(1366, 860)
  }
})
