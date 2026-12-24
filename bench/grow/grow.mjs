// What the memory of the page is made of, and what makes it grow: node bench/grow/grow.mjs <programs> <out folder>. Only a try-out, never to merge.
// The same work every time: chats of one kind are made, opened again and again, and closed. After each part it waits, measures, collects
// the garbage and measures again. Windows: the browser's own count of each part. Linux: the maps of the program.
//   MANY=1: also 60 chats more, twenty at a time.   NOGC=1: never collects the garbage, and tells the browser at the end that memory is short.
//   SPEED=1: only the speed and the pictures.
//   PLAIN=1: without the glass and without motion.   ROUNDS=4: how often all chats are opened again.
import { execFileSync } from 'node:child_process'
import { appendFileSync, copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { helpers, shop, sleep, str, windows } from '../../ui/test/e2e/lib.mjs'
import { withWindow } from '../../ui/test/window/kit.mjs'
import { tag } from '../soak/words.mjs'
import { line, MB, objects, parts } from './tools.mjs'

const here = import.meta.dirname, out = process.argv[3], ROUNDS = +(process.env.ROUNDS ?? 4), soak = join(here, '../soak'); mkdirSync(out, { recursive: true })
const began = Date.now(), log = (...a) => { const l = `[${((Date.now() - began) / 6e4).toFixed(1)}] ${a.join(' ')}`; console.log(l); appendFileSync(join(out, 'grow.txt'), l + '\n') }

let N = 0
await withWindow(() => '<!doctype html>', async (w) => {
  const t = helpers(w), dir = shop(join(w.top, 'shop')), list = () => JSON.parse(execFileSync('python', ['-I', join(soak, 'watch.py'), w.top, '-'], { encoding: 'utf8', maxBuffer: 1e8 }))
  let b = null, p = null, page = null
  if (windows) {
    const port = readFileSync(join(w.data, 'webview/EBWebView/DevToolsActivePort'), 'utf8').split('\n')[0], get = async (x) => (await fetch(`http://127.0.0.1:${port}/json${x}`)).json()
    b = await line((await get('/version')).webSocketDebuggerUrl); p = await line((await get('')).find((x) => x.type === 'page').webSocketDebuggerUrl); await p.send('Performance.enable')
    await t.main.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }] }); if (await t.run('innerWidth') < 1200) await t.main.send('Emulation.setDeviceMetricsOverride', { width: 1400, height: 900, deviceScaleFactor: 0, mobile: false })
  } else page = list().find((x) => x[1] === 'web-page')[0]
  if (process.env.PLAIN) await t.run(`(() => { const d = document.documentElement.dataset; delete d.glass; d.motion = 'off' })()`)
  // HOW: one thing of the page changed, to see which one lets it grow.
  const hows = {
    glass: `delete document.documentElement.dataset.glass`, motion: `document.documentElement.dataset.motion = 'off'`, less: `document.documentElement.dataset.motion = 'less'`,
    noanimate: `Element.prototype.animate = function (f, o) { const a = new Animation(), ms = typeof o === 'number' ? o : o?.duration ?? 0; setTimeout(() => a.onfinish?.(new Event('finish')), ms); return a }`,
    cancel: `(() => { const was = Element.prototype.animate; Element.prototype.animate = function (...x) { const a = was.apply(this, x); a.addEventListener('finish', () => setTimeout(() => a.cancel())); return a } })()`,
    nowill: `document.head.append(Object.assign(document.createElement('style'), { textContent: '* { will-change: auto !important }' }))`, nocss: `document.head.append(Object.assign(document.createElement('style'), { textContent: '*, *::before, *::after { animation: none !important; transition: none !important }' }))`,
  }
  for (const h of (process.env.HOW ?? '').split(' ').filter(Boolean)) { if (!hows[h]) throw new Error('no such way: ' + h); await t.run(`(() => { ${hows[h]}; return 1 })()`); log('changed: ' + h) }
  log('look: ' + str(await t.run(`({ ...document.documentElement.dataset, w: innerWidth, h: innerHeight, dpr: devicePixelRatio, agent: navigator.userAgent, gc: typeof $vm !== 'undefined' && typeof $vm.gc })`).catch((e) => e.message)))
  const own = (what) => Object.fromEntries(list().filter((x) => /^(web|engine|window)/.test(x[1])).map((x) => [x[1], MB(x[3])])), counts = async () => { const m = windows && Object.fromEntries((await p.send('Performance.getMetrics')).metrics.map((m) => [m.name, m.value])); return { elements: await t.run(`document.getElementsByTagName('*').length`), ...(m && { heap: MB(m.JSHeapUsedSize), heap_all: MB(m.JSHeapTotalSize), nodes: m.Nodes, documents: m.Documents, listeners: m.JSEventListeners }) } }
  const measure = async (name) => {
    await sleep(12_000); const x = { name, chats: made.length, own: own(), ...(await counts()) }; if (!windows) x.maps = JSON.parse(execFileSync('sudo', ['python3', '-I', join(here, 'maps.py'), String(page)], { encoding: 'utf8' }))
    if (process.env.NOGC) { /* as it is for a person */ } else if (windows) for (let i = 0; i < 2; i++) await p.send('HeapProfiler.collectGarbage'); else await t.run(`typeof $vm !== 'undefined' && $vm.gc ? ($vm.gc(), 1) : 0`)
    await sleep(6000); x.clean = { own: own(), ...(await counts()) }; if (windows) x.parts = await parts(b); else x.clean.maps = JSON.parse(execFileSync('sudo', ['python3', '-I', join(here, 'maps.py'), String(page)], { encoding: 'utf8' }))
    appendFileSync(join(out, 'grow.jsonl'), str(x) + '\n'); log(name, str({ own: x.own, clean: x.clean.own, heap: x.clean.heap, elements: x.elements }))
  }
  const made = [], ends = new Set(), look = () => { for (const e of t.events()) if (['turn.done', 'turn.failed', 'turn.stopped'].includes(e.type)) ends.add(e.task) }
  const fresh = async () => { await t.key('n', { ctrl: true }); await t.until(`(() => { const e = document.querySelector('.start textarea'); return !!e && e.checkVisibility() && !e.value })()`, 'an empty start screen'); await sleep(250) }
  const label = () => t.run(`document.querySelector('[aria-label^="Model:"]')?.ariaLabel ?? ''`)
  const model = async (agent, name) => { for (let i = 0; !(await label()).includes(name); i++) { if (i === 5) throw new Error('another model: ' + await label()); try { await t.model(agent, name) } catch (e) { if (i === 4) throw e; await t.key('Escape'); await sleep(700) } await sleep(200) } if (await t.run(`!!document.querySelector('.menu.models')`)) { await t.key('Escape'); await sleep(200) } }
  const chat = async (words) => {
    await fresh(); await model('Soak', 'Soak one'); if (!made.length) { await t.mode('Full access'); if (await t.run(`!!document.querySelector('.menu')`)) await t.key('Escape') }
    const n = ++N; await t.say(`${tag(n)} soak ${words}`)
    const task = await t.wait(() => t.events().find((e) => e.type === 'message.user' && e.data.text.startsWith(tag(n)))?.task, 'the message', 40_000); await t.wait(() => { look(); return ends.has(task) }, 'the answer', 180_000); await sleep(400); made.push({ task, n, words })
  }
  const again = async (l) => { for (const c of l) { const row = `.nav.task[data-key="${c.task}"]`; if (!(await t.run(`!!document.querySelector(${str(row)})`))) continue; await t.click(row); await t.until(`document.querySelector('.nav.task.on')?.dataset.key === ${str(c.task)} && !!document.querySelector('[data-chat]')`, 'the chat'); await sleep(350); await t.run(`(() => { const c = document.querySelector('[data-chat]'); if (c) c.scrollTop = 0 })()`); await sleep(350) } }
  await t.engine('away.set', { waits: true }); await t.folder(dir, 'shop')
  if (process.env.OPENS === 'hidden') {
    // Answers that are written while the window is minimised. HIDDEN=0: the same with the window as it is.
    const size = (how) => { if (process.env.HIDDEN === '0') return; if (windows) execFileSync('python', ['-I', '-c', `import ctypes as c, sys
from ctypes import wintypes as w
u = c.windll.user32; found = []
@c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
def each(h, _):
    p = w.DWORD(); u.GetWindowThreadProcessId(h, c.byref(p))
    if p.value == int(sys.argv[1]) and u.IsWindowVisible(h) and u.GetWindowTextLengthW(h): found.append(h)
    return True
u.EnumWindows(each, 0); print(len(found)); [u.ShowWindow(h, int(sys.argv[2])) for h in found]`, String(w.pid), how === 'away' ? '6' : '9'], { encoding: 'utf8' })
      else execFileSync('bash', ['-c', `id=$(xdotool search --all --pid ${w.pid} --name '^Savrion$' | head -1); xdotool ${how === 'away' ? 'windowminimize' : 'windowactivate'} $id`]) }
    const see = async (name) => log(name + ': ' + str(await t.run(`(() => { const l = document.getAnimations(), n = (s) => l.filter((a) => a.playState === s && a.effect.getComputedTiming().endTime !== Infinity).length; return { hidden: document.hidden, all: l.length, running: n('running'), finished: n('finished'), kept: document.querySelectorAll('.row').length } })()`)))
    await measure('at the start')
    for (let i = 1; i <= +(process.env.BLOCKS ?? 3); i++) {
      for (let k = 0; k < 4; k++) {
        await fresh(); if (!N) { await model('Soak', 'Soak one'); await t.mode('Full access') } const n = ++N; await t.say(`${tag(n)} soak stream 150`)
        const task = await t.wait(() => t.events().find((e) => e.type === 'message.user' && e.data.text.startsWith(tag(n)))?.task, 'the message', 40_000); await sleep(800); size('away')
        await t.wait(() => { look(); return ends.has(task) }, 'the answer', 180_000); await sleep(500); made.push({ task, n, words: 'stream 150' }); await see(`answer ${n}, before the window comes back`); if (k < 3) { size('back'); await sleep(1500); await see('a moment after it is back') }
      }
      await measure(`${i * 4} answers, still away`); size('back'); await sleep(1500); await fresh(); await measure(`${i * 4} answers, back`)
    }
    return
  }
  if (process.env.OPENS === 'flow') {
    // Answers that are written while you look: every new line moves the page a little.
    await measure('at the start')
    for (let i = 1; i <= +(process.env.BLOCKS ?? 4); i++) { for (let k = 0; k < 8; k++) await chat('stream 100'); await fresh(); await measure(`${i * 8} answers of 100 lines watched`) }
    return
  }
  if (process.env.OPENS) {
    // The page opens its own chats, without a question of the test in between: does that go on growing, and does the size of a chat matter?
    for (const k of process.env.OPENS === 'small' ? Array(6).fill('stream 5') : ['stream 40', 'long 300', 'stream 40', 'long 300', 'stream 40', 'long 300']) await chat(k); await fresh(); await measure('six chats')
    for (let i = 1; i <= +(process.env.BLOCKS ?? 4); i++) {
      const n = await t.run(`(() => { window.opens = 0; const l = ${str(made.map((c) => c.task))}; const go = () => { if (window.opens >= 300) return; document.querySelector('.nav.task[data-key="' + l[window.opens++ % l.length] + '"]')?.click(); setTimeout(() => { const c = document.querySelector('[data-chat]'); if (c) c.scrollTop = 0; setTimeout(go, 150) }, 150) }; go(); return l.length })()`)
      await sleep(300 * 310 + 8000); log(`opened ${await t.run('window.opens')} times, moving now: ${await t.run('document.getAnimations().length')}, look: ${str(await t.run('({ ...document.documentElement.dataset })'))}, of ` + n); await fresh(); await measure(`opened ${i * 300} times by the page itself`)
    }
    return
  }
  if (process.env.WHY) {
    // Does my own asking make it grow? The page does nothing here. Then chats of one kind at a time.
    await measure('at the start'); let asks = 0; const ask = async (f) => { for (const s0 = Date.now(); Date.now() - s0 < 180_000; await sleep(20)) { await t.run(f(asks++)) } log(`asked ${asks} times`) }
    await ask(() => `!!document.querySelector('.never')`); await measure('three minutes of the same question'); await ask((n) => `!!document.querySelector('.never${n}')`); await measure('three minutes of ever another question')
    for (const k of ['stream 40', 'long 300', 'steps', 'file', 'visual', 'stream 40']) { for (let i = 0; i < 12; i++) await chat(k); await fresh(); await measure(`twelve of: ${k}`) }
    for (let i = 0; i < 6; i++) { await fresh(); await sleep(300) } for (let i = 0; i < 40; i++) await again(made.slice(-6)); await fresh(); await measure('the last six opened forty times more')
  } else if (process.env.SPEED) for (const k of ['long 300', 'long 300', 'long 300', 'visual', 'long 300', 'long 300', 'long 300']) await chat(k)
  else {
  await measure('at the start'); await sleep(30_000); await measure('nothing done, half a minute later')
  if (windows) await objects(p, join(out, 'objects-start.json'))
  await chat('stream 5'); await fresh(); await measure('one small chat')
  for (let i = 0; i < 10; i++) await chat('stream 40'); await fresh(); await measure('ten chats of 40 lines, closed')
  await again(made); await fresh(); await measure('all opened once more, closed')
  for (let i = 0; i < ROUNDS; i++) await again(made); await fresh(); await measure(`all opened ${ROUNDS} times more, closed`)
  if (windows) await objects(p, join(out, 'objects-ten.json'))
  for (let i = 0; i < 10; i++) await chat('long 300'); await fresh(); await measure('ten chats of 300 lines more, closed')
  for (let i = 0; i < 6; i++) await chat('visual'); await fresh(); await measure('six chats with a chart or drawing more, closed')
  for (let i = 0; i < ROUNDS; i++) await again(made); await fresh(); await measure(`all opened ${ROUNDS} times more, closed again`)
  if (windows) { await objects(p, join(out, 'objects-end.json')); await b.send('Memory.simulatePressureNotification', { level: 'critical' }).catch(() => p.send('Memory.simulatePressureNotification', { level: 'critical' })).catch((e) => log('no pressure: ' + e.message)); await measure('after the browser was told that memory is short') }
  await sleep(120_000); await measure('two minutes of rest')
  if (process.env.MANY) for (const upTo of [20, 40, 60]) { for (let i = 0; i < 20; i++) await chat(['stream 40', 'long 300', 'steps', 'file', 'visual'][i % 5]); await again(made.slice(-20)); await fresh(); await measure(`${upTo} chats more, closed`) }
  if (process.env.MANY && windows) await objects(p, join(out, 'objects-many.json'))
  }
  for (const [f, from] of Object.entries(w.logs)) try { copyFileSync(from, join(out, f)) } catch { /* it wrote nothing */ }
  // How fast it is with this way of drawing, and what it looks like.
  const smooth = async () => { const l = made.filter((c) => /300/.test(c.words)).slice(-6), clicks = []; let frames = null
    for (const c of l) { if (!await t.run(`!!document.querySelector('.nav.task[data-key="${c.task}"]')`)) continue; /* folded away under Older */ clicks.push(await t.run(`new Promise((ok) => { const t0 = performance.now(); document.querySelector('.nav.task[data-key="${c.task}"]').click(); const look = () => (document.querySelector('.nav.task.on')?.dataset.key === '${c.task}' && document.querySelector('[data-chat] .row') ? requestAnimationFrame(() => { const m = new MessageChannel(); m.port1.onmessage = () => ok(Math.round(performance.now() - t0)); m.port2.postMessage(0) }) : requestAnimationFrame(look)); look() })`)); await sleep(500) }
    frames = await t.run(`new Promise((ok) => { const c = document.querySelector('[data-chat]'), all = []; let last = performance.now(), n = 0; const go = (now) => { all.push(now - last); last = now; c.scrollTop -= 40; ++n < 150 ? requestAnimationFrame(go) : ok(all.slice(2).sort((a, b) => a - b)) }; requestAnimationFrame(go) })`)
    return { clicks: clicks.sort((a, b) => a - b), frame_middle: Math.round(frames[frames.length >> 1] * 10) / 10, frame_95: Math.round(frames[Math.floor(frames.length * 0.95)] * 10) / 10 } }
  for (let i = 0; i < (process.env.SPEED ? 5 : 2); i++) log('speed: ' + str(await smooth())); try { await w.shot(join(out, 'chat.png')) } catch { /* only a picture */ } await t.key('k', { ctrl: true }); await sleep(700); try { await w.shot(join(out, 'search.png')) } catch { /* only a picture */ }
}, {}, ({ data, top }) => {
  writeFileSync(join(data, 'agents.json'), str({ own: [{ id: 'soak', name: 'Soak', command: `"${process.execPath}" "${join(soak, 'agent.mjs')}" "${join(top, 'agent.txt')}" "${join(top, 'agent-chats')}"`, on: true }] })); writeFileSync(join(top, 'agent.txt'), '')
  return { SAVRION_FAKE_SPEED: '4', SAVRION_FAKE_SLEEP: '30000' }
}, { programs: process.argv[2], lost: (l) => { for (const [f, from] of Object.entries(l)) try { copyFileSync(from, join(out, f)) } catch { /* none */ } } })
