// What the page does for each update of an agent. node bench/redraw/run.mjs <out file> <rounds> <name>=<built page> [<name>=<built page>...]
// Several pages take turns, in the other order every second round. A page built with `count` also says which parts were drawn.
// Headless, with the pretend engine. ONLY="words;code" picks situations. STILL=1 without movement.
import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { cpus } from 'node:os'

const [out, rounds, ...pages] = process.argv.slice(2)
const line = (i) => `export const value${i} = await sum(row[${i}], "euro") // adds up row ${i}\n`
const words = (n) => Array.from({ length: n }, (_, i) => i % 40 === 39 ? 'done.\n\n' : ['The ', 'order ', 'goes ', 'to ', '`src/pay.ts` ', 'and ', '**then** ', 'back '][i % 8])
const chunks = (s, n) => { const o = []; for (let i = 0; i < s.length; i += n) o.push(s.slice(i, i + n)); return o }
const code = chunks('Here is the file:\n\n```ts\n' + Array.from({ length: 2000 }, (_, i) => line(i)).join('') + '```\n', 260)
export const CASES = {
  // One answer of plain words.
  'words, 5 chats': { q: '&bench=5&messages=40', add: words(400) },
  'words, 500 chats': { q: '&bench=500&messages=40', add: words(400) },
  'words, 2,000 messages': { q: '&bench=5&messages=2000', add: words(400) },
  'words, 5,000 chats': { q: '&bench=5000&messages=40', add: words(400) },
  // 2,000 lines of code, about four lines at once: all in sight, as it arrives (a block that began short stays open), and folded by you.
  'code': { q: '&bench=5&messages=40', add: code },
  'folded code': { q: '&bench=5&messages=40', add: code, fold: true },
  // Five agents write at once. Each also does a step after every eight updates, and then its line in the list changes.
  'five agents, 5 chats': { q: '&bench=5&messages=40', add: words(400), all: true },
  'five agents, 500 chats': { q: '&bench=500&messages=40', add: words(400), all: true },
  'five agents, 5,000 chats': { q: '&bench=5000&messages=40', add: words(400), all: true },
  // Review of 200 files is open while the agent writes, and does steps.
  'review, words': { q: '&bench=5&messages=40&files=200', add: words(400), review: true },
  'review, five agents': { q: '&bench=5&messages=40&files=200', add: words(400), review: true, all: true },
  // You type in a chat: from the key until it is drawn. At rest, while words arrive, and while the second half of 2,000 lines of code does.
  'typing, at rest, 2,000 messages': { q: '&bench=5&messages=2000', type: true },
  'typing, words, 2,000 messages': { q: '&bench=5&messages=2000', add: words(400), type: true },
  'typing, code': { q: '&bench=5&messages=40', add: code, type: true, from: code.length >> 1 },
}
const at = (l, part) => [...l].sort((a, b) => a - b)[Math.min(l.length - 1, Math.floor(l.length * part))]
async function typing(p, c, cpu) {
  const { wait } = await import('../../ui/test/edge.mjs')
  if (c.from) await p.run(`window.go(${JSON.stringify(c.add.slice(0, c.from))})`)
  await p.run(() => {
    window.drawn = []; document.querySelector('.dock .box textarea').focus()
    addEventListener('keydown', (e) => { const t = e.timeStamp, { port1, port2 } = new MessageChannel(); port1.onmessage = () => { window.drawn.push(performance.now() - t) }; requestAnimationFrame(() => port2.postMessage(0)) }, true)
  })
  const a = await cpu(), text = 'please also look at the other files '
  if (c.add) await p.run(`window.writes = true; void window.go(${JSON.stringify(c.add.slice(c.from ?? 0))}).then(() => { window.writes = false })`)
  let n = 0
  while (c.add ? await p.run('window.writes') : n < 150) { await p.key(text[n++ % text.length]); await wait(40) }
  await wait(200)
  const b = await cpu(), drawn = await p.run('window.drawn'), typed = await p.run(`document.querySelector('.dock .box textarea').value.length`)
  if (typed !== n || drawn.length !== n) throw new Error(`${n} keys, ${typed} letters, ${drawn.length} drawn`)
  const per = (x) => +((b[x] - a[x]) * 1000 / (c.add ? c.add.length - (c.from ?? 0) : n)).toFixed(4)
  await p.cdp('HeapProfiler.collectGarbage')
  return { updates: n, script: per('script'), style: per('style'), layout: per('layout'), all: per('all'), quarters: [per('script')], key: +at(drawn, 0.5).toFixed(2), slowKey: +at(drawn, 0.95).toFixed(2), heapMB: +((await cpu()).heap / 1e6).toFixed(1), errors: p.errors }
}
async function one(page, name) {
  // edge.mjs reads the folder of the page when it starts, so every measurement is a program of its own.
  const { until, wait, withEdge } = await import('../../ui/test/edge.mjs'), c = CASES[name]
  let result
  await withEdge(async (p) => {
    await p.cdp('Performance.enable', { timeDomain: 'threadTicks' })
    const counts = existsSync(join(page, 'counts'))
    if (counts) await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: readFileSync(join(import.meta.dirname, 'count.js'), 'utf8') })
    const cpu = async () => { const m = Object.fromEntries((await p.cdp('Performance.getMetrics')).metrics.map((x) => [x.name, x.value])); return { script: m.ScriptDuration, style: m.RecalcStyleDuration, layout: m.LayoutDuration, all: m.TaskDuration, heap: m.JSHeapUsedSize } }
    await p.size(1440, 900); await p.open('?full' + (process.env.STILL ? '&still' : '') + c.q)
    await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts', 60000)
    const spot = `[...document.querySelectorAll('.nav.task')].find((e) => e.innerText.trim().startsWith('Agent 0'))`
    await until(p, spot, 'the chat'); await p.run(`${spot}.click()`); await until(p, `document.querySelector('[data-chat] .rows .row')`, 'the rows')
    if (c.review) { await p.run(`document.querySelector('[data-chat]').focus()`); await p.run(`window.bench.set(window.bench.world.tasks.find((t) => t.title === 'Agent 0'), {})`); await p.run(() => window.bench.review()); await until(p, `document.querySelectorAll('.review .sect').length === 200`, 'Review', 20000) }
    await wait(1500)
    await p.run((all) => {
      const b = window.bench, agents = b.world.tasks.filter((t) => t.title.startsWith('Agent ')).sort((x, y) => x.title.localeCompare(y.title)).slice(0, all ? 5 : 1)
      const ids = agents.map(() => b.id('m')); let n = 0
      const frame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))
      window.go = async (list) => {
        for (const add of list) {
          b.post(...agents.map((t, i) => ({ is: 'delta', task: t.id, chat: t.chat, id: ids[i], kind: 'text', add })))
          if (all && ++n % 8 === 0) { const t = agents[(n / 8) % 5]; b.ev(t, { type: 'usage', data: { input: 10, cached: 10, output: 10 } }); b.set(t, {}) }
          await frame()
        }
      }
    }, !!c.all)
    if (c.type) return void (result = await typing(p, c, cpu))
    const start = c.fold ? 12 : 0, quarter = Math.ceil((c.add.length - start) / 4), parts = []
    if (start) { await p.run(`window.go(${JSON.stringify(c.add.slice(0, start))})`); await until(p, `document.querySelector('.cb-more')`, 'the fold'); await p.run(`document.querySelector('.cb-more').click()`); await wait(600) }
    if (counts) await p.run(`Object.assign(counted, { commits: 0, parts: {}, ms: 0 })`)
    for (let k = 0; k < 4; k++) {
      const list = c.add.slice(start + k * quarter, start + (k + 1) * quarter), a = await cpu(); await p.run(`window.go(${JSON.stringify(list)})`); const b = await cpu(), per = (x) => +((b[x] - a[x]) * 1000 / list.length).toFixed(4)
      parts.push({ script: per('script'), style: per('style'), layout: per('layout'), all: per('all') })
    }
    const mean = (k) => +(parts.reduce((n, x) => n + x[k], 0) / 4).toFixed(4)
    await p.cdp('HeapProfiler.collectGarbage')
    result = { updates: c.add.length - start, script: mean('script'), style: mean('style'), layout: mean('layout'), all: mean('all'), quarters: parts.map((x) => x.script), heapMB: +((await cpu()).heap / 1e6).toFixed(1), ...(counts ? { counted: await p.run('counted') } : {}), errors: p.errors }
  })
  return result
}
if (process.env.ONE) { console.log('RESULT ' + JSON.stringify(await one(resolve(process.env.SAVRION_DEMO), process.env.ONE))); process.exit(0) }
const all = [], only = process.env.ONLY?.split(';'), names = Object.keys(CASES).filter((n) => !only || only.some((o) => n.startsWith(o)))
for (let r = 0; r < +rounds; r++) for (const name of names) for (const page of r % 2 ? pages.toReversed() : pages) {
  const at = page.indexOf('='), who = page.slice(0, at), folder = resolve(page.slice(at + 1))
  const x = spawnSync(process.execPath, [import.meta.filename], { env: { ...process.env, ONE: name, SAVRION_DEMO: folder }, encoding: 'utf8', windowsHide: true, timeout: 300_000 }), got = /^RESULT (.*)$/m.exec(x.stdout ?? '')
  if (!got) { console.error(`${name}, ${who}: no result\n${(x.stderr ?? '').slice(-1500)}`); all.push({ name, who, round: r, failed: true }); continue }
  const v = { name, who, round: r, ...JSON.parse(got[1]) }; all.push(v)
  console.log(`${r + 1} ${name.padEnd(26)} ${who.padEnd(6)} script ${v.script.toFixed(2)} (${v.quarters.map((x) => x.toFixed(2)).join(' ')}) style ${v.style.toFixed(2)} layout ${v.layout.toFixed(2)} all ${v.all.toFixed(2)} ms, ${v.heapMB} MB${v.key ? `, a key ${v.key} ms, slow ${v.slowKey}` : ''}${v.errors.length ? ' ERRORS ' + v.errors[0].slice(0, 200) : ''}`)
  if (v.counted) { const u = v.updates; console.log(`    React ${(v.counted.ms / u).toFixed(2)} ms, ${(v.counted.commits / u).toFixed(2)} drawings per update: ` + Object.entries(v.counted.parts).sort((a, b) => b[1].ms - a[1].ms).slice(0, 14).map(([k, x]) => `${k} ${(x.n / u).toFixed(1)}x ${(x.ms / u).toFixed(3)}`).join(', ')) }
}
mkdirSync(dirname(resolve(out)), { recursive: true }); writeFileSync(out, JSON.stringify({ cpu: cpus()[0]?.model, node: process.version, rounds: +rounds, all }, null, 1))
const mid = (l) => { const s = [...l].sort((a, b) => a - b); return s.length % 2 ? s[s.length >> 1] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2 }
for (const name of names) for (const k of ['script', 'style', 'layout', 'all', 'last', 'heapMB', ...(CASES[name].type ? ['key', 'slowKey'] : [])]) console.log(`${name} | ${k} | ` + pages.map((p) => { const who = p.slice(0, p.indexOf('=')), l = all.filter((x) => x.name === name && x.who === who && !x.failed).map((x) => (k === 'last' ? x.quarters.at(-1) : x[k])); return `${who} ${l.length ? `${mid(l).toFixed(2)} (${Math.min(...l).toFixed(2)} to ${Math.max(...l).toFixed(2)}), n=${l.length}` : 'none'}` }).join(' | '))
if (all.some((x) => x.failed || x.errors?.length)) process.exitCode = 1
