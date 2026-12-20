// How much work a long chat full of code costs: 2,500 answers, one in five with a code block (`?many&codes`).
// Counts the processor time of the page itself (script, style, layout), which stays steady when other programs are busy,
// unlike the time on the clock. Only measures and prints, to compare a change before and after. Headless, as every test here.
// SAVRION_DEMO=<demo build> ROUNDS=5 node test/code-speed.mjs
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, rounds = +(process.env.ROUNDS ?? 3)
const median = (a) => [...a].sort((x, y) => x - y)[a.length >> 1]
await withEdge(async (p) => {
  await p.cdp('Performance.enable', { timeDomain: 'threadTicks' })
  const cpu = async () => { const m = Object.fromEntries((await p.cdp('Performance.getMetrics')).metrics.map((x) => [x.name, x.value])); return { script: m.ScriptDuration, style: m.RecalcStyleDuration, layout: m.LayoutDuration } }
  const less = (a, b) => ({ script: (b.script - a.script) * 1000, style: (b.style - a.style) * 1000, layout: (b.layout - a.layout) * 1000 })
  const opens = [], scrolls = [], frames = []
  for (let r = 0; r < rounds; r++) {
    await p.size(1366, 820); await p.open('?full&still&many&codes')
    const title = 'Ten thousand messages', spot = `[...document.querySelectorAll('.nav.task')].find((e) => e.innerText.trim().startsWith(${str(title)}))`
    await until(p, spot, title); await wait(500)
    let a = await cpu()
    await p.run(`new Promise((done) => { ${spot}.click(); const look = () => document.querySelector('.title h1')?.innerText.startsWith(${str(title)}) && document.querySelector('[data-chat] .rows .codebox') ? requestAnimationFrame(() => done()) : requestAnimationFrame(look); look() })`)
    opens.push(less(a, await cpu()))
    await wait(500)
    // Up a screen at a time, 80 times, each time until the new rows are drawn.
    a = await cpu()
    const steps = await p.run(`(async () => { const b = document.querySelector('[data-chat]'), out = []; for (let i = 0; i < 80; i++) { const t = performance.now(); b.scrollTop -= 700; await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))); out.push(performance.now() - t) } return out })()`)
    scrolls.push(less(a, await cpu())); frames.push(median(steps))
  }
  const f = (x) => `script ${median(x.map((v) => v.script)).toFixed(0)} ms, style ${median(x.map((v) => v.style)).toFixed(0)} ms, layout ${median(x.map((v) => v.layout)).toFixed(0)} ms`
  console.log(`open the chat: ${f(opens)}`)
  console.log(`80 screens up: ${f(scrolls)}; a frame on the clock ${median(frames).toFixed(0)} ms (noisy)`)
  console.log(`code blocks drawn now: ${await p.run(`document.querySelectorAll('[data-chat] .codebox').length`)}`)
})
