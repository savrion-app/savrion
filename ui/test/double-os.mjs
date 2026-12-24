// Scratch, only on GitHub's machines: it opens a window and moves the real mouse of Windows. Can the second click of a double click stop what the first one sent?
import { spawn } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'
if (!process.env.GITHUB_ACTIONS) { console.error('Only on GitHub'); process.exit(1) }
const label = process.env.LABEL, rounds = +(process.argv[2] ?? 3), out = '../out'; mkdirSync(out, { recursive: true })
const ps = spawn('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', join(import.meta.dirname, 'mouse.ps1')], { stdio: ['pipe', 'pipe', 'inherit'] })
let next, rest = ''; const lines = []; ps.stdout.setEncoding('utf8'); ps.stdout.on('data', (d) => { const a = (rest + d).split(/\r?\n/); rest = a.pop(); for (const l of a) next ? (next(l), next = null) : lines.push(l) })
const line = () => lines.length ? Promise.resolve(lines.shift()) : new Promise((r) => { next = r }), tell = (t) => { ps.stdin.write(t + '\n'); return line() }
await line()
const table = new Map(), show = []
await withEdge(async (p) => {
  await wait(1500); let dx, dy
  const one = (sel, t) => `[...document.querySelectorAll('${sel}')].filter((b) => b.checkVisibility() && !b.closest('.leaving')).find((b) => (b.innerText.trim() || b.ariaLabel || '').startsWith('${t}'))`
  const go = async (rate, engine, hang, gap, time, made) => {
    await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await tell('time ' + time); await p.open('?full'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen')
    await until(p, `!!${one('.nav.task', 'Fix double')}`, 'the list'); await p.run(`${one('.nav.task', 'Fix double')}.click()`)
    await until(p, `!!(${one('.review .bar .b', 'Chat')} || document.querySelector('.chat .box textarea'))`, 'the task'); await p.run(`${one('.review .bar .b', 'Chat')}?.click()`); await until(p, `document.querySelector('.chat .box textarea')`, 'the box'); await wait(400)
    await p.run(`document.querySelector('.chat .box textarea').focus()`); await p.type('Also log the order'); await until(p, `!!${one('.chat .box .send', 'Send')}`, 'Send'); await wait(300)
    if (dx === undefined) { await p.run(() => { addEventListener('mousemove', (e) => { window.at = [e.clientX, e.clientY] }, true) }); for (let i = 0; i < 20 && !(await p.run('window.at')); i++) { await tell(`move ${500 + i} 450`); await wait(200); const a = await p.run('window.at'); if (a) { dx = 500 + i - a[0]; dy = 450 - a[1] } } console.log('calibrated', dx, dy, await p.run('[innerWidth, innerHeight, devicePixelRatio].join()')); await tell(`shot ${resolve(out, label + '-screen.png')}`); if (dx === undefined) throw new Error('no real mouse here') }
    await p.run((engine, hang, made) => {
      window.clicks = []; window.stops = []; window.went = 0; const enqueue = window.queueMicrotask.bind(window), held = []; let hold = false
      addEventListener('click', (e) => { const b = e.target.closest?.('.send'); clicks.push({ t: e.timeStamp, late: Math.round(performance.now() - e.timeStamp), detail: e.detail, on: b?.ariaLabel ?? e.target.tagName, trusted: e.isTrusted }) }, true)
      if (engine) window.queueMicrotask = (fn) => { if (hold && String(fn).includes('structuredClone')) held.push(fn); else enqueue(fn) }
      window.heard = (r) => {
        if (r.cmd === 'task.send') { went = performance.now(); if (engine) { hold = true; setTimeout(() => { hold = false; for (const f of held.splice(0)) enqueue(f) }, engine) } }
        if (r.cmd === 'task.stop') stops.push(performance.now())
      }
      const look = () => { const s = document.querySelector('.chat .box .send[aria-label=Stop]'); if (!s) return requestAnimationFrame(look); window.shown = performance.now(); if (hang) setTimeout(() => { const end = performance.now() + hang; while (performance.now() < end); }, 0); if (made) s.click() }; requestAnimationFrame(look)
    }, engine, hang, made)
    const [x, y] = await p.run(`(() => { const r = ${one('.chat .box .send', 'Send')}.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2] })()`)
    await tell(`move ${Math.round(x + dx)} ${Math.round(y + dy)}`); await wait(120); await p.cdp('Emulation.setCPUThrottlingRate', { rate })
    await tell('press ' + gap); await wait(1500 + engine + (hang || 0) + rate * 120); await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await wait(500)
    const r = await p.run(() => ({ clicks, stops: stops.length, shown: window.shown ? Math.round(shown - clicks[0]?.t) : null }))
    if (show.length < 2) { show.push(1); writeFileSync(`${out}/${label}-${show.length}.png`, await p.shot()) }
    const c = r.clicks, dt = c[1] ? Math.round(c[1].t - c[0].t) : 0
    const k = `${rate}x engine +${engine} hang ${hang || 0} | ${made ? 'made-up b.click() as Stop appears' : `gap ${gap}, double-click time ${time}`}`, e = table.get(k) ?? { n: 0, stopped: 0, second: [], notes: [] }
    e.n++; if (r.stops) e.stopped++; e.notes.push(`detail ${c.map((q) => q.detail).join('+')} dt ${dt} on ${c[1]?.on} handled ${c[1]?.late} late, Stop shown at ${r.shown}${c.every((q) => q.trusted) ? '' : ' (made)'}${r.stops ? ' STOPPED' : ''}`); table.set(k, e); p.errors.length = 0
  }
  const settings = [[1, 0, 0], [1, 300, 0], [1, 0, 800], [8, 0, 0], [8, 300, 0], [20, 0, 0], [20, 300, 0]], gaps = [[60, 500], [150, 500], [300, 500], [460, 500], [600, 900], [850, 900], [600, 500], [800, 500]]
  for (const [rate, engine, hang] of settings) {
    for (let n = 0; n < rounds; n++) { for (const [gap, time] of gaps) try { await go(rate, engine, hang, gap, time) } catch (e) { console.log('ERROR', rate, engine, gap, e.message.slice(0, 200)); if (dx === undefined) throw e } try { await go(rate, engine, hang, 0, 500, true) } catch (e) { console.log('ERROR made', e.message.slice(0, 200)) } }
    for (const [k, e] of table) { console.log(`ROW ${label} ${k}: stopped ${e.stopped} of ${e.n}`); for (const x of e.notes) console.log('    ' + x) } table.clear()
  }
})
ps.kill()
