// Scratch: Enter, type on at once, Enter again. What goes out, and what is left in the box? With a slow engine, a slow file and a slow processor.
import { until, wait, withEdge } from './edge.mjs'
const label = process.env.LABEL ?? '', rate = +(process.env.SLOW ?? 1), rounds = +(process.argv[2] ?? 4)
await withEdge(async (p) => {
  // Real keys, as from a keyboard: they go to whatever has the focus, also when that is nothing.
  const letters = async (t, ms = 45) => { for (const c of t) { const k = { key: c, code: c === ' ' ? 'Space' : 'Key' + c.toUpperCase(), windowsVirtualKeyCode: c.toUpperCase().charCodeAt(0) }; await p.cdp('Input.dispatchKeyEvent', { type: 'keyDown', text: c, ...k }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', ...k }); await wait(ms) } }
  const box = () => p.run(() => [...document.querySelectorAll('.box textarea')].filter((e) => !e.closest('.leaving')).map((e) => e.value).join(' ¦ '))
  const out = () => p.run(() => window.sentNow.map((r) => `${r.cmd === 'task.start' ? 'start' : 'send'}“${r.args.text}”`).join(' '))
  const begin = async (q, title) => {
    await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await p.size(1200, 800); await p.open(q); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen')
    await p.run(() => {
      const enqueue = window.queueMicrotask.bind(window), held = []; window.sentNow = []; let hold = 0
      // The engine takes in a message at once, and its answer comes later.
      window.queueMicrotask = (fn) => { if (hold && String(fn).includes('structuredClone')) { held.push(fn); return } enqueue(fn) }
      window.slowEngine = (ms) => { hold = ms }
      window.heard = (r) => { if (r.cmd !== 'task.start' && r.cmd !== 'task.send') return; window.sentNow.push(r); if (hold) setTimeout(() => { hold = 0; for (const f of held.splice(0)) enqueue(f) }, hold) }
    })
    if (title) { await until(p, `document.querySelector('.nav.task')`, 'chats'); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), title); await until(p, `document.querySelector('.chat .box textarea, .review .bar')`, 'the task'); await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText.startsWith('Chat'))?.click()); await until(p, `document.querySelector('.chat .box textarea')`, 'the box'); await wait(500); await p.run(`document.querySelector('.chat .box textarea').focus()`) }
    else await until(p, () => document.activeElement?.matches('.start:not(.leaving) textarea'), 'new message')
    await p.cdp('Emulation.setCPUThrottlingRate', { rate })
  }
  // Exactly: where each key landed, and where every word is during the next 20 seconds. Only texts count, never field names.
  const words = () => p.run(() => {
    const d = {}; for (const [k, v] of Object.entries(localStorage)) if (k.startsWith('draft') && !k.endsWith(':files')) { let t = v; try { const j = JSON.parse(v); t = typeof j === 'string' ? j : j ? 'text=' + (j.text ?? '') + ' follow=' + (j.follow ?? '') : '' } catch {} if (t) d[k] = t }
    const b = [...document.querySelectorAll('.box textarea')].filter((e) => !e.closest('.leaving'))
    return { boxes: b.map((e) => e.value), focus: document.activeElement?.tagName + '.' + (document.activeElement?.className ?? '').toString().slice(0, 20), drafts: d, chat: !!document.querySelector('.chat'), said: [...document.querySelectorAll('.toast, [role=status], [role=alert]')].map((e) => e.innerText.trim()).filter(Boolean).join(' / ').slice(0, 160) }
  })
  for (const gap of (process.env.GAPS ?? '0 40 80').split(' ').map(Number)) for (let n = 0; n < rounds; n++) {
    try {
      if (process.env.HOLD) p.slow(/follow-start/)
      await begin('?full&still'); await p.run((ms) => slowEngine(ms), 2000)
      await p.type('First words')
      await p.run(() => { window.landed = []; window.told = []; new MutationObserver((l) => { for (const m of l) for (const n of m.addedNodes) { const x = (n.innerText ?? '').trim(); if (/follow-up|different draft|Couldn|Copy it/.test(x)) window.told.push(x.slice(0, 200)) } }).observe(document.body, { childList: true, subtree: true }); const t0 = performance.now(); addEventListener('keydown', (e) => window.landed.push([e.key, e.target.tagName, e.target.closest?.('.leaving') ? 'leaving' : '', e.defaultPrevented ? 'stopped' : '', Math.round(e.timeStamp - t0)].filter((x) => x !== '').join(':')), true); addEventListener('input', (e) => window.landed.push('=' + e.target.value), true) })
      await p.key('Enter'); if (process.env.HOLD) setTimeout(() => p.slow(), +process.env.HOLD); await wait(gap); await letters('Second words'); await p.key('Enter')
      console.log(`CASE ${label} ${rate}x gap ${gap} round ${n}`); let last = ''
      for (let t = 0; t <= 20000; t += 500) { const w = JSON.stringify({ ...(await words()), out: await out() }); if (w !== last) console.log(`  ${t} ${w}`); last = w; await wait(500) }
      console.log('  keys ' + (await p.run(() => window.landed.join(' '))).slice(0, 2500)); console.log('  told ' + JSON.stringify(await p.run('window.told')))
      const all = (await out()) + (await words()).boxes.join(''); console.log(`VERDICT file ${process.env.HOLD ?? 0} ms late, ${label} ${rate}x gap ${gap}: ${all.replace(/start|send|[^A-Za-z]/g, '') === 'FirstwordsSecondwords' ? 'whole' : 'LOST'} ${all}`); console.log('  errors ' + JSON.stringify(p.errors).slice(0, 400)); p.errors.length = 0
    } catch (e) { console.log(`CASE ${label} ${rate}x gap ${gap} round ${n} ERROR ${e.message.slice(0, 200)}`); p.errors.length = 0 }
  }
})
