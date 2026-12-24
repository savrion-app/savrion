// Scratch: Enter, type on at once, Enter again. What goes out, and what is left in the box? With a slow engine, a slow file and a slow processor.
import { until, wait, withEdge } from './edge.mjs'
const label = process.env.LABEL ?? '', rate = +(process.env.SLOW ?? 1), rounds = +(process.argv[2] ?? 4)
await withEdge(async (p) => {
  const letters = async (t, ms = 45) => { for (const c of t) { await p.type(c); await wait(ms) } }
  const box = () => p.run(() => [...document.querySelectorAll('.box textarea')].filter((e) => !e.closest('.leaving')).map((e) => e.value).join(' ¦ '))
  const out = () => p.run(() => window.sentNow.map((r) => `${r.cmd === 'task.start' ? 'start' : 'send'}“${r.args.text}”`).join(' '))
  const begin = async (q, title) => {
    await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await p.size(1200, 800); await p.open(q); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen')
    await p.run(() => {
      const enqueue = window.queueMicrotask.bind(window), held = []; window.sentNow = []; let hold = 0
      // The engine takes in a message at once, and its answer comes later.
      window.queueMicrotask = (fn) => { if (hold && String(fn).includes('structuredClone')) { held.push(fn); return } enqueue(fn) }
      window.slowEngine = (ms) => { hold = ms }
      window.heard = (r) => { if (r.cmd !== 'task.start' && r.cmd !== 'task.send') return; window.sentNow.push(r); if (hold) setTimeout(() => { for (const f of held.splice(0)) enqueue(f) }, hold) }
    })
    if (title) { await until(p, `document.querySelector('.nav.task')`, 'chats'); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), title); await until(p, `document.querySelector('.chat .box textarea')`, 'the box'); await wait(500); await p.run(`document.querySelector('.chat .box textarea').focus()`) }
    else await until(p, () => document.activeElement?.matches('.start:not(.leaving) textarea'), 'new message')
    await p.cdp('Emulation.setCPUThrottlingRate', { rate })
  }
  const seen = new Map(), say = async (name, f) => { for (let n = 0; n < rounds; n++) { let r; try { r = await f() } catch (e) { r = 'ERROR ' + e.message.slice(0, 160) } const k = `${name} | ${r}`; seen.set(k, (seen.get(k) ?? 0) + 1); p.errors.length = 0; p.slow() } }
  const go = async (gap, more) => {
    await p.type('First words'); await p.key('Enter'); await wait(gap); const atOnce = await box(); if (more) setTimeout(more, 900)
    await letters('Second words'); const typed = await box(); await p.key('Enter'); await wait(120); const after = await box(); await wait(3500); const end = await box(), sent1 = await out()
    await p.run(() => { const e = [...document.querySelectorAll('.box textarea')].filter((e) => !e.closest('.leaving')).at(-1); if (document.activeElement !== e) window.lostFocus = true })
    let sent2 = ''; if (end.trim()) { await p.key('Enter'); await wait(2500); sent2 = ` ; one more Enter: ${(await out()).slice(sent1.length)} left “${await box()}”` }
    return `box right after Enter “${atOnce}” ; after typing “${typed}” ; after the second Enter “${after}” ; went out: ${sent1} ; in the box at the end “${end}”${sent2}`
  }
  for (const ms of [0, 60, 2000]) await say(`chat at rest, engine answers after ${ms} ms`, async () => { await begin('?full&still', 'Fix double'); await p.run((ms) => slowEngine(ms), ms); return go(0) })
  for (const ms of [0, 2000]) await say(`chat at work, engine answers after ${ms} ms`, async () => { await begin('?full&still', 'Upgrade'); await p.run((ms) => slowEngine(ms), ms); return go(0) })
  for (const gap of [0, 60, 150]) await say(`new task, everything quick, typed on after ${gap} ms`, async () => { await begin('?full&still'); return go(gap) })
  await say('new task, engine answers after 2000 ms', async () => { await begin('?full&still'); await p.run(() => slowEngine(2000)); return go(0) })
  await say('new task, the file of the first send comes after 900 ms', async () => { await begin('?full&still'); p.slow(/follow-start/); return go(0, () => p.slow()) })
  for (const [k, n] of seen) console.log(`SUM ${label} ${rate}x ${n}× ${k}`)
})
