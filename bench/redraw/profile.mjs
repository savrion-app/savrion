// Where the time of one update goes while 2,000 lines of code arrive. SAVRION_DEMO=<built page> node bench/redraw/profile.mjs
import { until, wait, withEdge } from '../../ui/test/edge.mjs'
const line = (i) => `export const value${i} = await sum(row[${i}], "euro") // adds up row ${i}\n`
const chunks = (s, n) => { const o = []; for (let i = 0; i < s.length; i += n) o.push(s.slice(i, i + n)); return o }
const code = chunks('Here is the file:\n\n```ts\n' + Array.from({ length: 2000 }, (_, i) => line(i)).join('') + '```\n', 260)
await withEdge(async (p) => {
  await p.size(1440, 900); await p.open('?full&still&bench=5&messages=40')
  await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts', 60000)
  const spot = `[...document.querySelectorAll('.nav.task')].find((e) => e.innerText.trim().startsWith('Agent 0'))`
  await until(p, spot, 'the chat'); await p.run(`${spot}.click()`); await until(p, `document.querySelector('[data-chat] .rows .row')`, 'the rows'); await wait(1500)
  await p.run(() => { const b = window.bench, t = b.world.tasks.find((t) => t.title === 'Agent 0'); window.go = async (l) => { for (const add of l) { b.post({ is: 'delta', task: t.id, chat: t.chat, id: 'x', kind: 'text', add }); await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))) } } })
  await p.run(`window.go(${JSON.stringify(code.slice(0, 400))})`)
  const next = code.slice(400, 480)
  await p.cdp('Profiler.enable'); await p.cdp('Profiler.setSamplingInterval', { interval: 200 }); await p.cdp('Profiler.start')
  const ev = []; p.on('Tracing.dataCollected', (d) => ev.push(...d.value)); let done; p.on('Tracing.tracingComplete', () => done())
  await p.run(`window.go(${JSON.stringify(next)})`)
  const { profile } = await p.cdp('Profiler.stop'), self = new Map(), by = new Map(profile.nodes.map((n) => [n.id, n]))
  profile.samples.forEach((id, i) => { const f = by.get(id).callFrame, k = `${f.functionName || 'anon'} ${f.url.split('/').pop()}:${f.lineNumber}`; self.set(k, (self.get(k) ?? 0) + profile.timeDeltas[i] / 1000) })
  console.log([...self].sort((a, b) => b[1] - a[1]).slice(0, 25).map(([k, v]) => `${(v / next.length).toFixed(2)} ms ${k}`).join('\n'))
  await p.cdp('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { includedCategories: ['devtools.timeline', 'disabled-by-default-devtools.timeline', 'blink', 'cc'] } })
  await p.run(`window.go(${JSON.stringify(code.slice(480, 540))})`); const end = new Promise((r) => { done = r }); await p.cdp('Tracing.end'); await end
  const sum = new Map(); for (const e of ev) if (e.ph === 'X') sum.set(e.name, (sum.get(e.name) ?? 0) + (e.tdur ?? e.dur ?? 0) / 1000)
  console.log('--- trace, ms per update'); console.log([...sum].sort((a, b) => b[1] - a[1]).slice(0, 30).map(([k, v]) => `${(v / 60).toFixed(2)} ${k}`).join('\n'))
})
