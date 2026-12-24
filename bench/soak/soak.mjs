// A long run in the real window, as somebody who is busy all day: node bench/soak/soak.mjs <programs> <out folder>
//   MINUTES=270    how long it goes on, without the last look at every chat
//   CHATS=240      how many chats it starts in that time, five at a time. The automations start more of them.
//   SLEEP=300000   after how many milliseconds a quiet agent is put to sleep. That is what Savrion does by itself.
//   RESTS=5        how often it lets everything finish and looks at what is left, the first and the last one included.
// One loop has the mouse and the keyboard, as one person has. watch.py measures from outside. Each line in out/ is written at once, so a
// run that is cut off can be read too. report.mjs makes the tables. Nothing of it is ever a real agent.
import assert from 'node:assert/strict'
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { appendFileSync, closeSync, copyFileSync, existsSync, mkdirSync, openSync, readdirSync, readFileSync, readSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { helpers, hosted, shop, sleep, str, windows } from '../../ui/test/e2e/lib.mjs'
import { withWindow } from '../../ui/test/window/kit.mjs'
import { makePdf } from '../../ui/test/see-files.mjs'
import { answer, asked, tag } from './words.mjs'
import { line as lineTo, parts } from '../grow/tools.mjs'

const here = import.meta.dirname, out = process.argv[3], env = (k, d) => +(process.env[k] ?? d), MINUTES = env('MINUTES', 270), CHATS = env('CHATS', 240), SLEEP = env('SLEEP', 300_000), RESTS = env('RESTS', 5), AT_ONCE = 5
const short = MINUTES < 60, every = { hide: short ? 4 : 11, offline: short ? 5 : 13, panel: short ? 1.5 : 3, search: short ? 1.5 : 3, wake: short ? 2 : 3, auto: short ? 3 : 5, commit: 10, overview: short ? 1.5 : 2.5, settings: short ? 2 : 3.5 }
mkdirSync(out, { recursive: true })
const began = Date.now(), min = () => +((Date.now() - began) / 60_000).toFixed(2), put = (file, x) => appendFileSync(join(out, file), str({ min: min(), at: Date.now(), ...x }) + '\n')
const log = (...a) => { const l = `[${min().toFixed(1)}] ${a.join(' ')}`; console.log(l); appendFileSync(join(out, 'run.txt'), l + '\n') }
let seed = 7; const rand = () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 2 ** 32, pick = (l) => l[Math.floor(rand() * l.length)], median = (l) => { l = l.filter(Number.isFinite).sort((a, b) => a - b); return l.length ? Math.round(10 * l[l.length >> 1]) / 10 : null }

// ---------- what happened, as it stands on the disk

/// Every message that was sent, by its number.
const sent = new Map(), tasks = new Map(), faults = []
const fault = (kind, text) => { if (faults.length < 500) faults.push({ min: min(), kind, text }); put('faults.jsonl', { kind, text }); log(`FAULT ${kind}: ${text}`) }
const taskOf = (id) => tasks.get(id) ?? tasks.set(id, { id, busy: false, ends: 0, q: null, last: Date.now(), kinds: {}, file: null }).get(id)
/// Reads only what is new in the chats, so that looking costs as much with 300 chats as with 5.
function follower(dir) {
  const at = new Map()
  const line = (l, file) => {
    let e; try { e = JSON.parse(l) } catch { return fault('a line that is no JSON', `${file}: ${l.slice(0, 200)}`) }
    const t = taskOf(e.task), d = e.data ?? {}; t.last = Date.now(); t.kinds[e.type] = (t.kinds[e.type] ?? 0) + 1; t.file = file
    if (e.type === 'message.user') { if (t.now && !t.now.end) t.now.end = 'turn.done' /* a waiting message goes on in the same turn */; const n = +(/m(\d{4})q/.exec(d.text)?.[1] ?? 0), m = sent.get(n); if (m) { m.times++; m.task = e.task; m.read ??= Date.now(); t.now = m; if (d.text !== m.text) fault('a message that is not what was typed', `${tag(n)}: ${str(d.text).slice(0, 300)}`) } else if (n) { t.now = null; (early.get(n) ?? early.set(n, []).get(n)).push(e.task) } else t.now = null }
    else if (e.type === 'message.agent' && !e.helper) { const m = t.now; if (m) { m.said.push(d.text) } }
    else if (e.type === 'turn.started') t.busy = true
    else if (['turn.done', 'turn.stopped', 'turn.failed'].includes(e.type)) { t.busy = false; t.ends++; t.q = null; if (t.now && !t.now.end) { t.now.end = e.type; t.now.ended = Date.now(); if (e.type === 'turn.failed') t.now.why = d.problem?.text } }
    else if (e.type === 'question.asked') t.q = { id: d.question.id, at: Date.now(), kind: d.question.kind }
    else if (e.type === 'question.answered' || e.type === 'question.expired') t.q = null
  }
  const early = new Map()
  return { early, look: () => {
    let names = []; try { names = readdirSync(dir) } catch { return }
    for (const c of names) {
      const file = join(dir, c, 'events.jsonl'), was = at.get(c) ?? { n: 0, rest: Buffer.alloc(0) }; let size; try { size = statSync(file).size } catch { continue }
      if (size < was.n) fault('a chat file that got shorter', `${c}: ${was.n} to ${size}`)
      if (size <= was.n) continue
      const b = Buffer.alloc(size - was.n), fd = openSync(file, 'r'); let got; try { got = readSync(fd, b, 0, b.length, was.n) } finally { closeSync(fd) }
      const all = Buffer.concat([was.rest, b.subarray(0, got)]), end = all.lastIndexOf(10) + 1
      at.set(c, { n: was.n + got, rest: all.subarray(end) }); for (const l of all.subarray(0, end).toString('utf8').split('\n')) if (l) line(l, c)
    }
  } }
}

// ---------- how long something takes, measured inside the page

/// `arm` waits for the next event of this kind and then for the first drawing in which `ready` holds. The page itself takes the times.
const TOOLS = `(window.S ??= (() => {
  const s = { got: {}, wrong: [], drawn: (f) => requestAnimationFrame(() => { const c = new MessageChannel(); c.port1.onmessage = () => f(performance.now()); c.port2.postMessage(0) }) }
  s.arm = (name, kind, ready, wait = 30000) => { s.got[name] = null; let t0 = null; const on = (e) => { t0 = e.timeStamp }; addEventListener(kind, on, { capture: true, once: true }); const from = performance.now()
    const look = () => { if (t0 !== null && ready()) return s.drawn((at) => { s.got[name] = at - t0 }); if (performance.now() - from > wait) { removeEventListener(kind, on, { capture: true }); s.got[name] = -1; return } requestAnimationFrame(look) }; requestAnimationFrame(look) }
  const e = console.error; console.error = (...a) => { if (s.wrong.length < 200) s.wrong.push(a.map((x) => String(x?.stack ?? x)).join(' ').slice(0, 600)); e(...a) }
  // Only to look for what holds the page (TRACE=1): which piece of work began and never came to its end.
  if (${!!process.env.TRACE}) { s.cut = []; s.now = s.last = null; let beat = performance.now()
    // A script that was ended doesn't come to its last lines either, so the next one finds that the one before is still open.
    const open = () => { if (s.now) { s.cut.push({ ...s.now, ended: false }); s.now = null } }
    const n = (what, f, at) => function (...a) { open(); const x = s.now = s.last = { what, at, from: Math.round(performance.now()) }, r = f.apply(this, a), ms = performance.now() - x.from; s.now = null; if (ms > 2000) s.cut.push({ ...x, ms: Math.round(ms) }); return r }
    const at = () => String(new Error().stack).split('\\n').slice(2, 9).join(' < '), raf = requestAnimationFrame, st = setTimeout
    setInterval(() => { open(); const t = performance.now(); if (t - beat > 3000) s.cut.push({ what: 'nothing ran', ms: Math.round(t - beat), last: s.last }); beat = t }, 500)
    window.requestAnimationFrame = (f) => raf(n('frame', f, at())); window.setTimeout = (f, ms, ...a) => st(typeof f === 'function' ? n('timer', f, at()) : f, ms, ...a); const qm = queueMicrotask; window.queueMicrotask = (f) => qm(n('micro', f, at()))
    for (const O of ['ResizeObserver', 'MutationObserver', 'IntersectionObserver']) { const Was = window[O]; window[O] = class extends Was { constructor(f, ...a) { super(n(O, f, at()), ...a) } } } }
  return s })(), 1)`
const chatHas = (words) => `[...document.querySelectorAll('[data-chat]')].some((c) => c.innerText.includes(${str(words)}))`

// ---------- the run

const programs = process.argv[2], top0 = {}
const web = () => '<!doctype html><h1>Nothing here</h1>'
const surroundings = ({ data, top }) => {
  writeFileSync(join(data, 'agents.json'), str({ own: [{ id: 'soak', name: 'Soak', command: `"${process.execPath}" "${join(here, 'agent.mjs')}" "${join(top, 'agent.txt')}" "${join(top, 'agent-chats')}"`, on: true }] })); writeFileSync(join(top, 'agent.txt'), '')
  // QUITASK=real: an ordinary start. In a test Savrion writes down its questions instead of showing them.
  return { SAVRION_FAKE_SPEED: '4', SAVRION_FAKE_SLEEP: String(SLEEP), ...(process.env.QUITASK === 'real' && { SAVRION_POS: undefined }) }
}
await withWindow(web, async (w) => {
  const t = helpers(w), dir = shop(join(w.top, 'shop')), ev = follower(join(w.data, 'chats')), agentLog = () => readFileSync(join(w.top, 'agent.txt'), 'utf8').split('\n').filter(Boolean).map((l) => l.split(' '))
  for (const n of [1, 2, 3]) writeFileSync(join(dir, `Tides${n}.pdf`), makePdf(12 * n))
  const git = (...a) => execFileSync('git', ['-C', dir, ...a], { windowsHide: true, stdio: 'pipe', env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: join(w.top, 'none') } }); git('add', '-A'); git('commit', '-q', '-m', 'Reports')
  const meter = spawn('python', ['-I', join(here, 'watch.py'), w.top, join(out, 'watch.jsonl'), '60'], { windowsHide: true, stdio: ['ignore', 'inherit', 'inherit'] }); let meterGone = null; meter.on('exit', (c) => { meterGone = c })
  let N = 0, hidden = false, shots = 0, lastSwitch = null; const ui = { done: {}, failed: {} }, times = { click: [], key: [], bubble: [], first: [], search: [], wake: [] }
  const copyLogs = () => { for (const [f, from] of Object.entries(w.logs)) try { copyFileSync(from, join(out, f)) } catch { /* it wrote nothing */ } try { copyFileSync(join(w.top, 'agent.txt'), join(out, 'agent.txt')) } catch { /* none */ } }
  /// One thing that the person does. When it doesn't work that is written down with a picture, and the day goes on.
  const act = async (name, f) => {
    put('acts.jsonl', { name, chat: slots.map((s) => s.task ?? null), n: N })
    try { const r = await f(); ui.done[name] = (ui.done[name] ?? 0) + 1; return r ?? true } catch (e) {
      ui.failed[name] = (ui.failed[name] ?? 0) + 1; fault(`could not: ${name}`, e.message.split('\n')[0].slice(0, 400))
      if (/abort|timeout|No answer/i.test(e.message)) await stuck()
      if (shots++ < 40) try { await w.shot(join(out, `fault-${shots}-${name.replace(/\W+/g, '-')}.png`)); writeFileSync(join(out, `fault-${shots}-${name.replace(/\W+/g, '-')}.txt`), await t.text()) } catch { /* then only the words */ }
      for (let i = 0; i < 3; i++) try { if (await t.run(`!!document.querySelector('.menu, .find, .dialog')`)) await t.key('Escape'); await sleep(200) } catch { /* the page is away */ }
      return null
    }
  }
  /// The page gives no answer. When it still doesn't, this looks inside its program and ends the day: nobody can work with it.
  let typedIn = null
  let ending = false, line = null, resting = 0
  /// Windows: a line of our own to the page, open from the start. Only with that can a script that holds the page be stopped and say where it is.
  const listen = async () => {
    if (!windows || process.env.NOLISTEN) return; try { line?.close() } catch { /* gone */ }
    const port = readFileSync(join(w.data, 'webview/EBWebView/DevToolsActivePort'), 'utf8').split('\n')[0], at = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((x) => x.type === 'page' && !x.url.includes('?chat=')), ws = new WebSocket(at.webSocketDebuggerUrl)
    await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no }); ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.method === 'Debugger.paused') line.paused?.(m.params.callFrames) }
    line = { close: () => ws.close(), send: (method) => ws.send(str({ id: 1, method, params: {} })) }; line.send('Debugger.enable')
  }
  const stack = async (i) => { const f = await Promise.race([new Promise((ok) => { line.paused = ok; line.send('Debugger.pause') }), sleep(8000).then(() => null)]); writeFileSync(join(out, `stack-${i}.txt`), f ? f.map((x) => `${x.functionName || '(no name)'} ${x.url}:${x.location.lineNumber + 1}:${x.location.columnNumber + 1}`).join('\n') : 'no script could be stopped'); if (f) line.send('Debugger.resume'); await sleep(700) }
  /// Asks the page every 2 seconds whether it is there. No answer for 10 seconds: a picture, the state and what it does, and the day is over.
  const watch = async () => {
    for (; !ending; await sleep(2000)) {
      if (resting) continue
      const s0 = Date.now(), turn = resting, yes = Promise.resolve().then(() => t.run('1')).then(() => true, (e) => (/no answer|abort|timeout/i.test(e.message) ? new Promise(() => {}) : true)); let ok = false, held = 0
      // When this program itself was held up, that time doesn't count.
      while (!ok && Date.now() - s0 - held < 10_000) { const a = Date.now(); ok = await Promise.race([yes, sleep(250).then(() => false)]); held += Math.max(0, Date.now() - a - 400) }
      if (ok || ending || resting !== turn) continue
      const back = yes.then(() => Date.now() - s0); await stuck(true, back); return
    }
  }
  const stuck = async (sure = false, back = null) => {
    if (ending) return new Promise(() => {}); if (!sure) try { await t.run('1'); return } catch { /* it really stands still */ }
    if (ending) return new Promise(() => {}); ending = true
    fault('the page stands still', `the last things: ${readFileSync(join(out, 'acts.jsonl'), 'utf8').trim().split('\n').slice(-6).map((l) => JSON.parse(l)).map((a) => `${a.min} ${a.name}`).join('; ')}`); copyLogs()
    try { if (windows) await Promise.race([w.shot(join(out, 'stands-still.png')), sleep(15_000)]); else w.screen(join(out, 'stands-still.png')) } catch { /* no picture */ }
    try { ev.look(); writeFileSync(join(out, 'state.json'), str({ min: min(), slots: slots.map((s) => ({ task: s.task, does: s.does, plan: s.plan, at: s.i, message: s.m && tag(s.m.n), queued: s.queued && { n: tag(s.queued.n), read: !!s.queued.read, end: s.queued.end } })), tasks: [...tasks.values()].filter((x) => x.busy || x.q), acts: readFileSync(join(out, 'acts.jsonl'), 'utf8').trim().split('\n').slice(-25).map((l) => JSON.parse(l)), wandered, programs: JSON.parse(execFileSync('python', ['-I', join(here, 'watch.py'), w.top, '-'], { encoding: 'utf8' })) }, null, 1)) } catch (e) { log('no whole state: ' + e.message) }
    if (windows && line) for (const i of [1, 2, 3, 4, 5]) try { await stack(i) } catch (e) { writeFileSync(join(out, `stack-${i}.txt`), e.message) }
    if (back) log('did it answer after all: ' + (await Promise.race([back.then((ms) => `yes, after ${ms} ms`), sleep(5000).then(() => 'not up to now')])))
    if (process.platform === 'linux') {
      const pid = JSON.parse(execFileSync('python', ['-I', join(here, 'watch.py'), w.top, '-'], { encoding: 'utf8' })).find((p) => p[1] === 'web-page')?.[0]
      // Three looks: what stands in all of them is where it turns round. The names come from Ubuntu's own server.
      for (const [i, more] of [[], [], ['-iex', 'set debuginfod enabled on']].entries()) { const g = spawnSync('sudo', ['-E', 'timeout', '900', 'gdb', ...more, '-p', String(pid), '-batch', '-ex', 'set pagination off', '-ex', 'bt 80', ...(i ? [] : ['-ex', 'thread apply all bt 12'])], { encoding: 'utf8', maxBuffer: 1 << 28, env: { ...process.env, DEBUGINFOD_URLS: 'https://debuginfod.ubuntu.com' } }); writeFileSync(join(out, `stack-${i + 1}.txt`), `${g.stdout}\n${g.stderr}`) }
    }
    // TYPED=1: what is left of words that were typed and not sent, when the window is ended and opened again.
    if (typedIn) try { await w.again(); await t.until(`!!document.querySelector('textarea') && !!document.querySelector('.nav.task')`, 'the chats', 90_000); await sleep(3000); await open(typedIn); await sleep(2000); log('after opening again ' + str(await t.run(`({ box: document.querySelector('.box textarea')?.value, waits: [...document.querySelectorAll('.waits')].map((x) => x.innerText.slice(0, 80)), mine: [...document.querySelectorAll('.r-me')].map((x) => x.innerText.slice(0, 40)) })`))) } catch (e) { log('opening again went wrong: ' + e.message) }
    if (sure) { copyLogs(); log('the day is over: the page stands still'); process.exit(3) }
    copyLogs(); throw Object.assign(new Error('the page stands still'), { still: true })
  }
  const got = async (name, ms = 30_000) => { for (const s = Date.now(); Date.now() - s < ms; await sleep(60)) { const v = await t.run(`S.got[${str(name)}]`); if (v !== null && v !== undefined) return v < 0 ? null : v } return null }
  /// The machines of GitHub with Windows ask for less motion, and with that a part of the page does nothing. MOTION=1 is a computer as most people have.
  const tools = async () => { log('less motion asked: ' + await t.run(`matchMedia('(prefers-reduced-motion: reduce)').matches`)); if (windows && process.env.MOTION) await t.main.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }] }); log('less motion now: ' + await t.run(`matchMedia('(prefers-reduced-motion: reduce)').matches`)); await listen(); return t.run(TOOLS) }
  const row = (id) => `.nav.task[data-key="${id}"]`
  const seen = (id) => t.run(`!!document.querySelector(${str(row(id))})?.checkVisibility()`)
  const at = () => t.run(`document.querySelector('.nav.task.on')?.dataset.key ?? null`)
  const words = (id) => [...sent.values()].filter((m) => m.task === id).at(-1)
  /// Finds a chat by the first words of its first message, as with Ctrl K.
  const find = async (task) => {
    const first = [...sent.values()].find((m) => m.task === task); if (!first) throw new Error('no message of ' + task)
    await t.key('k', { ctrl: true }); await t.until(`document.activeElement?.matches('.find-h input')`, 'the search')
    await t.run(`S.arm('search', 'input', () => [...document.querySelectorAll('.find-l .hit')].some((h) => h.innerText.includes(${str(tag(first.n))})))`)
    await t.main.type(tag(first.n)); const ms = await got('search'); if (ms !== null) times.search.push(ms); return first
  }
  const open = async (id) => {
    if (await at() === id) return
    if (await seen(id)) await t.click(row(id)); else { const first = await find(id); await t.click('.find-l .hit .hit-t, .find-l .hit > span > b', tag(first.n)) /* the name: a question in the row has clicks of its own */ }
    await t.until(`document.querySelector('.nav.task.on')?.dataset.key === ${str(id)} && !!document.querySelector('[data-chat]')`, 'the chat')
  }
  const fresh = async () => { await t.key('n', { ctrl: true }); await t.until(`(() => { const e = document.querySelector('.start textarea'); return !!e && e.checkVisibility() && !e.value })()`, 'an empty start screen'); await sleep(250) }
  const folder = async (name) => { const label = name ? `Folder: ${name}` : 'Folder: No folder'; if (await t.run(`document.querySelector('button[data-folder]')?.ariaLabel === ${str(label)}`)) return; await t.click('button[data-folder]'); await t.click('.menu .mi', name || 'No folder'); await t.until(`document.querySelector('button[data-folder]')?.ariaLabel === ${str(label)}`, label) }
  const label = () => t.run(`document.querySelector('[aria-label^="Model:"]')?.ariaLabel ?? ''`)
  const model = async (agent, name) => { for (let i = 0; !(await label()).includes(name); i++) { if (i === 5) throw new Error('another model: ' + await label()); try { await t.model(agent, name) } catch (e) { if (i === 4) throw e; await t.key('Escape'); await sleep(700) } await sleep(200) } if (await t.run(`!!document.querySelector('.menu.models')`)) { await t.key('Escape'); await sleep(200) } }
  const mode = async (name) => { if (!(await label()).includes(`Setting: ${name}`)) { await t.mode(name); if (await t.run(`!!document.querySelector('.menu')`)) await t.key('Escape') } }

  /// Types a message into the open box and sends it, and measures how long it takes until it stands in the chat and until the first word comes.
  const say = async (kind, size = 0, how = 'soak') => {
    const n = ++N, text = how === 'soak' ? `${tag(n)} soak ${kind}${size ? ` ${size}` : ''}` : `${tag(n)} ${size || kind}`, m = { n, kind, size, how, text, at: Date.now(), times: 0, said: [], task: null }
    sent.set(n, m); put('sent.jsonl', { n, text })
    if (!hidden) { await t.run(`S.arm('bubble', 'keydown', () => [...document.querySelectorAll('.r-me, .bubble')].some((e) => e.innerText.includes(${str(tag(n))})))`); if (how === 'soak' && ['stream', 'long', 'visual'].includes(kind)) { m.measured = true; await t.run(`S.arm('first', 'keydown', () => ${chatHas(`${tag(n, 'a')} line 1 `)}, 60000)`) } }
    await t.say(text); return m
  }
  const arrives = async (m, ms = 40_000) => { await t.wait(() => { ev.look(); return m.read || ev.early.get(m.n) }, `${tag(m.n)} in its chat`, ms); if (m.task) return m.task }

  // The user is there, so a question waits for the answer however late it comes.
  await tools(); if (windows && await t.run('innerWidth') < 1200) await t.main.send('Emulation.setDeviceMetricsOverride', { width: 1400, height: 900, deviceScaleFactor: 0, mobile: false })
  if (windows) await t.main.send('Performance.enable')
  void watch()
  await t.engine('away.set', { waits: true }); await t.folder(dir, 'shop')

  // Two small chats that never grow. Going from one to the other is what `click` measures, all day long.
  const probes = []
  for (const _ of [1, 2]) { await fresh(); await folder('shop'); await model('Soak', 'Soak one'); await mode('Full access'); const m = await say('stream', 5); await arrives(m); await t.wait(() => { ev.look(); return m.end }, 'the first answers', 60_000); await t.engine('task.pin', { task: m.task, pinned: true }); probes.push(m) }

  const plans = [ // What happens in a chat, one after another. `ask` waits for the user and is answered late.
    ['stream 40', 'long 300', 'steps', 'stream 30'], ['ask', 'stream 30', 'ask', 'long 200'], ['visual', 'stream 30', 'file', 'visual'], ['stream 40', 'crash', 'stream 20', 'stop'], ['question', 'more', 'more'],
    ['stop', 'stream 40', 'queue', 'long 400'], ['file', 'steps', 'stays', 'stream 30'], ['subagents', 'more', 'more'], ['long 500', 'stop', 'long 100', 'visual'], ['words', 'more', 'words', 'more'], ['queue', 'queue', 'stream 20', 'queue'],
  ]
  let made = 0, autos = 0; const slots = [], old = []
  const begin = async () => {
    const plan = plans[made++ % plans.length], own = !['question', 'subagents', 'words'].includes(plan[0]), s = { plan, i: 0, own, asks: plan.includes('ask'), next: 0, m: null, began: Date.now() }
    const ok = await act('start a chat', async () => { await fresh(); await folder(own ? 'shop' : ''); await (own ? model('Soak', 'Soak one') : model('Test agent', 'Recording')); await mode(s.asks ? 'Ask me' : 'Full access'); await turn(s); await arrives(s.m); s.task = s.m.task })
    if (ok) slots.push(s); else if (s.m) s.m.lost = true
  }
  const turn = async (s) => {
    const [kind, size] = s.plan[s.i++].split(' ')
    if (s.own) s.m = await say(kind === 'stop' || kind === 'queue' ? 'stream' : kind, +size || (kind === 'stop' ? 90 : kind === 'queue' ? 90 : 0)); else s.m = await say(kind, kind === 'question' ? 'question about the cart' : kind === 'subagents' ? 'subagents please' : 'and one more thing', 'test')
    s.does = kind; s.late = Date.now() + (short ? 20_000 : 30_000 + rand() * 210_000); s.stopAt = Date.now() + 2500 + rand() * 3000; s.queued = null
    if (s.m.measured) { const b = await got('bubble', 8000); if (b !== null) times.bubble.push(b); s.waitsFirst = true } else { const b = await got('bubble', 8000); if (b !== null) times.bubble.push(b) }
  }
  /// What comes next in one of the five chats. True: the person did something.
  /// Reading back while a message waits, each time in another way, with Overview or Settings in between now and then.
  let wandered = null
  const wander = (s) => act('up and down while a message waits', async () => {
    const waits = () => t.run(`(() => { const c = document.querySelector('[data-chat]'); return c ? { waits: document.querySelectorAll('.waits').length, top: Math.round(c.scrollTop), all: c.scrollHeight, view: c.clientHeight } : null })()`), by = (d, n) => t.run(`new Promise((ok) => { let i = 0; const go = () => { const c = document.querySelector('[data-chat]'); if (c) c.scrollTop += ${d}; ++i < ${n} ? setTimeout(go, 25) : ok(i) }; go() })`)
    const ways = { steps: () => by(-70, 60), keys: async () => { for (let i = 0; i < 9; i++) { await t.key('PageUp'); await sleep(90) } }, jump: () => t.run(`void (document.querySelector('[data-chat]').scrollTop = 0)`), part: () => t.run(`(() => { const c = document.querySelector('[data-chat]'); c.scrollTop = c.scrollHeight * ${rand().toFixed(2)} })()`) }
    const downs = { steps: () => by(90, 60), end: () => t.key('End', { ctrl: true }), jump: () => t.run(`(() => { const c = document.querySelector('[data-chat]'); c.scrollTop = c.scrollHeight })()`) }
    for (let i = 0; i < 3; i++) {
      const up = pick(Object.keys(ways)), down = pick(Object.keys(downs)), aside = i === 1 ? pick(['Overview', 'Settings', 'another chat', null]) : null; wandered = { at: min(), up, down, aside, before: await waits() }
      await ways[up](); await sleep(200); wandered.far = await waits()
      if (aside === 'another chat') { await open(probes[0].task); await sleep(400); await open(s.task) } else if (aside) { await visit(aside); await open(s.task) }
      await sleep(200); await downs[down](); await sleep(350); wandered.after = await waits(); put('wander.jsonl', wandered); if (wandered.after?.waits > 1) fault('a waiting message more than once', str(wandered))
    }
    await downs.jump(); await sleep(300) // Savrion keeps the place of a chat, and at the end every chat has to show its last words.
  })
  const visit = async (where) => {
    if (where === 'Overview') { await t.click('.side > .nav', 'Overview'); await t.until(`!!document.querySelector('.ov')`, 'the overview'); await sleep(500); await t.run(`(() => { const o = document.querySelector('.ov'); o.scrollTop = o.scrollHeight; setTimeout(() => { o.scrollTop = 0 }, 250) })()`); await sleep(500); return }
    await t.click('.side-b .nav', 'Settings'); await t.until(`!!document.querySelector('.set-page')`, 'the settings'); await sleep(300)
    for (let i = 0; i < 3; i++) { const n = await t.run(`(() => { const l = [...document.querySelectorAll('.side-l .nav')], b = l[Math.floor(${rand().toFixed(3)} * l.length)]; b?.click(); return b?.innerText ?? null })()`); if (n === null) throw new Error('no pages in Settings'); await sleep(450) }
    await fresh()
  }
  const goes = async (s) => {
    const k = tasks.get(s.task); if (!k) return false
    if (s.waitsFirst) { const v = await t.run(`S.got.first`); if (v !== null && v !== undefined) { if (v > 0) { times.first.push(v); if (s.woke) times.wake.push(v) } s.waitsFirst = s.woke = false } }
    if (s.does === 'stop' && k.busy && Date.now() > s.stopAt) { s.does = 'stopped'; await act('stop an answer', async () => { await open(s.task); if (!tasks.get(s.task).busy) return; await t.click('button.send.stop[aria-label="Stop"]'); s.m.stopped = true; await t.wait(() => { ev.look(); return !k.busy }, 'the turn stops', 20_000) }); return true }
    if (s.does === 'queue' && k.busy && Date.now() > s.stopAt) { s.does = 'queued'; await act('a message while it works', async () => { await open(s.task); s.queued = await say('stream', 6); s.queued.measured = false })
      if (process.env.SCROLLS) await wander(s); return true }
    if (k.q && Date.now() > s.late) { const q = k.q.id; await act('answer a question late', async () => { await open(s.task); await sleep(900); let chosen = false; for (let i = 0; i < 12 && k.q?.id === q; i++) { if (await t.run(`!!${t.find('section.card .acts button', 'Allow once')}`)) await t.click('section.card .acts button', 'Allow once'); else { await t.run(`${t.find('textarea')}?.focus()`); if (!chosen && /\b2 of 2\b/.test(await t.text())) { chosen = true; await t.key('1', { alt: true }) } await t.key('Enter') } await sleep(900); ev.look() } if (k.q?.id === q) throw new Error('the question is still there: ' + (await t.run(`document.querySelector('section.card')?.innerText`))) }); s.late = Date.now() + 15_000; return true }
    if (k.busy || k.q || !s.m.end || (s.queued && !s.queued.end)) { if (Date.now() - s.m.at > 15 * 60_000 && !s.told) { s.told = true; fault('a turn that never ends', `${tag(s.m.n)} ${s.m.kind}: ${str({ busy: k.busy, q: k.q, end: s.m.end, queued: s.queued?.end })}`); s.over = true } return false }
    if (s.i >= s.plan.length) { s.over = true; return false }
    if (!s.next) { s.next = Date.now() + 3000 + rand() * (short ? 5000 : 30_000); return false }
    if (Date.now() < s.next) return false
    s.next = 0; const r = await act('go on in a chat', async () => { await open(s.task); await turn(s); await arrives(s.m) }); if (!r) { if (s.m && !s.m.read) s.m.lost = true; s.over = true } return true
  }

  // ---------- what else somebody does

  const looks = {
    overview: () => act('the overview', () => visit('Overview')),
    settings: () => act('the settings', () => visit('Settings')),
    panel: () => act('the side panel, a PDF and the changes', async () => {
      const s = slots.find((s) => s.own); if (!s) return; await open(s.task); const name = `Tides${1 + Math.floor(rand() * 3)}.pdf`
      // In a chat that changed nothing the first press after closing it shows nothing yet.
      for (let i = 0; !await t.run(`!!document.querySelector('[data-part=panel]')`); i++) { if (i === 3) throw new Error('the panel does not open'); await t.key('b', { ctrl: true, alt: true }); await sleep(700) }
      await t.click('[data-tab=files]'); await t.click('.ft-f input'); await t.run(`document.querySelector('.ft-f input').select()`); await t.main.type(name); await t.until(`document.querySelector('.tr .tr-n')?.innerText.startsWith(${str(name)})`, name + ' in the list'); await t.click('.tr .tr-n', name)
      await t.until(`document.querySelector('.fp')?.dataset.path === ${str(name)} && document.querySelector('.fp .see-f') && document.querySelector('.fp .see-f').style.visibility !== 'hidden'`, 'the PDF', 30_000); for (let i = 0; i < 3; i++) { await t.click('.fp [aria-label="Next page"]'); await sleep(250) }
      await t.click('[data-tab=changes]'); await sleep(800); await t.key('b', { ctrl: true, alt: true }); await t.until(`!document.querySelector('[data-part=panel]')`, 'the panel closes')
    }),
    search: () => act('search', async () => { const l = [...sent.values()].filter((m) => m.task && m.end); if (!l.length) return; await find(pick(l).task); await sleep(500); await t.key('Escape'); await t.until(`!document.querySelector('.find-h')`, 'the search closes') }),
    wake: () => act('go on in a chat whose agent sleeps', async () => { const l = old.filter((s) => s.own && Date.now() - tasks.get(s.task).last > SLEEP + 15_000 && !tasks.get(s.task).busy); if (!l.length || slots.length > AT_ONCE) return; const s = pick(l); old.splice(old.indexOf(s), 1); await open(s.task); s.plan = ['stream 12']; s.i = 0; s.next = 0; s.over = false; s.woke = true; await turn(s); await arrives(s.m); slots.push(s) }),
    offline: async () => { // The internet goes for a while. A message for the test agent waits, and goes by itself when it is back.
      const s = slots.find((s) => !s.own && s.m.end && !tasks.get(s.task)?.busy && !tasks.get(s.task)?.q), file = join(w.data, 'pretend-offline'); if (!s) return false
      await act('send without internet', async () => { writeFileSync(file, ''); try { await sleep(500); await open(s.task); s.m = await say('more', 'sent without internet', 'test'); s.does = 'more'; s.next = 0; await sleep(12_000); ev.look(); if (s.m.read) throw new Error('it went while there was no internet') } finally { rmSync(file, { force: true }) } await arrives(s.m) }); return true
    },
    hide: () => act('hide the window and show it again', async () => {
      await t.run(`void window.__TAURI_INTERNALS__.invoke('plugin:window|close', { label: 'main' })`); hidden = true; await sleep(30_000); ev.look()
      try { const r = spawn(join(w.bin, windows ? 'savrion.exe' : 'savrion'), ['--fake'], { stdio: 'ignore', windowsHide: true, env: { ...process.env, SAVRION_DATA: w.data, SAVRION_POS: windows ? '-6000,60' : '20,20' } }); const code = await Promise.race([new Promise((y) => r.on('exit', y)), sleep(20_000).then(() => 'none')]); if (code === 'none') { r.kill(); throw new Error('a second start did not end') } } finally { hidden = false }
      await t.until(`document.visibilityState === 'visible'`, 'the window is there again', 20_000)
      if (process.platform === 'linux') spawnSync('xdotool', ['search', '--all', '--onlyvisible', '--pid', String(w.pid), '--name', '^Savrion$', 'windowactivate'], { timeout: 5000 }) // Somebody who opens it looks at it. A test leaves the focus alone.
    }),
  }
  const shown = async () => { // Once a minute: a click, five keys, and what the page itself has.
    const r = {}
    await act('measure a click and the keys', async () => {
      const clicks = [], keys = []; lastSwitch = null
      for (let i = 0; i < 4; i++) { const m = probes[i % 2]; if (i === 0 && await at() === m.task) continue; await t.until(`!!document.querySelector(${str(row(m.task))})`, 'the pinned chat'); await t.run(`S.arm('click', 'pointerdown', () => document.querySelector('.nav.task.on')?.dataset.key === ${str(m.task)} && ${chatHas(`The end of ${tag(m.n, 'a')}.`)})`); await t.click(row(m.task)); const v = await got('click'); if (v !== null) clicks.push(v); await sleep(250) }
      const box = t.find('textarea'); await t.run(`${box}.focus()`)
      for (let i = 0; i < 5; i++) { await t.run(`S.arm('key', 'keydown', () => ${box}?.value.length === ${i + 1})`); if (windows) for (const type of ['keyDown', 'keyUp']) await t.main.send('Input.dispatchKeyEvent', { type, key: 'x', code: 'KeyX', windowsVirtualKeyCode: 88, ...(type === 'keyDown' && { text: 'x' }) }); else await t.key('x'); const v = await got('key', 5000); if (v !== null) keys.push(v); await sleep(60) }
      for (let i = 0; i < 5; i++) await t.key('Backspace'); await t.until(`!${box}.value`, 'an empty box'); r.click = clicks; r.key = keys; times.click.push(...clicks); times.key.push(...keys)
    })
    r.page = await page(); return r
  }
  const page = async () => { try { const x = await t.run(`({ elements: document.getElementsByTagName('*').length, frames: document.querySelectorAll('iframe').length, tasks: document.querySelectorAll('.nav.task').length, kept: Object.keys(localStorage).reduce((a, k) => a + k.length + localStorage[k].length, 0), wrong: S.wrong.splice(0) })`); for (const e of [...x.wrong, ...(await t.main.wrong()).slice(heardWrong)]) fault('an error in the page', e.slice(0, 500)); heardWrong = (await t.main.wrong()).length; delete x.wrong
    if (process.env.TRACE) for (const c of await t.run('S.cut.splice(0)')) fault('work that took too long or was cut off', str(c).slice(0, 1500))
    if (windows) { const m = Object.fromEntries((await t.main.send('Performance.getMetrics')).result.metrics.map((m) => [m.name, m.value])); Object.assign(x, { heap: m.JSHeapUsedSize, nodes: m.Nodes, listeners: m.JSEventListeners, documents: m.Documents }) } return x } catch (e) { return { failed: e.message } } }
  let heardWrong = 0

  /// Everything finishes, and then nobody does anything. What is still there then is what stays.
  const rest = async (name) => {
    log(`rest: ${name}`)
    for (const s0 = Date.now(); Date.now() - s0 < 8 * 60_000 && slots.length; await sleep(300)) { ev.look(); for (const s of [...slots]) { s.i = Math.max(s.i, s.plan.length); if (!s.over) { s.late = Math.min(s.late ?? 0, Date.now()); await goes(s) } if (s.over) { slots.splice(slots.indexOf(s), 1); old.push(s) } } }
    if (slots.length) fault('chats that do not finish', str(slots.map((s) => [tag(s.m.n), s.does])))
    const r = await shown(); await act('back to a small chat', () => open(probes[0].task))
    const mark = async (what) => { writeFileSync(join(w.top, 'mark'), what); await t.wait(() => !existsSync(join(w.top, 'mark')) || meterGone !== null, 'the meter', 120_000) }
    await sleep(8000); await mark(`${name} awake`)
    let clean = null; if (windows) { await t.main.send('HeapProfiler.collectGarbage'); clean = await page() }
    await sleep(SLEEP + 15_000); await mark(`${name} asleep`); const awake = agentLog(), gone = new Set(awake.filter((l) => l[2] === 'end').map((l) => l[1]))
    put('rests.jsonl', { name, chats: tasks.size, messages: sent.size, ...r, clean, agents_started: awake.filter((l) => l[2] === 'start').length, agents_ended_well: gone.size }); copyLogs(); if (name !== '0') await count(`at rest ${name}`); await draw(`at rest ${name}`)
  }

  // PARTS=1: what the memory of the page is made of, as the browser itself divides it.
  const running = () => JSON.parse(execFileSync('python', ['-I', join(here, 'watch.py'), w.top, '-'], { encoding: 'utf8', maxBuffer: 1e8 }))
  // DRAW=1: how long drawing takes, while nothing else works. The time between two frames, and how busy the page and the window are.
  let long = null
  const draw = async (name) => {
    if (!process.env.DRAW || process.platform !== 'linux') return
    const busy = () => Object.fromEntries(running().filter((x) => /^(web-page|window)$/.test(x[1])).map((x) => { const f = readFileSync(`/proc/${x[0]}/stat`, 'utf8').split(') ')[1].split(' '); return [x[1], (+f[11] + +f[12]) * 10] })) // ms, at 100 ticks a second
    const sum = (l) => { l = l.slice(2).sort((a, b) => a - b); const at = (p) => Math.round(10 * l[Math.min(l.length - 1, Math.floor(l.length * p))]) / 10; return l.length ? { frames: l.length, middle: at(0.5), most95: at(0.95), worst: at(1), over33: l.filter((x) => x > 33.4).length } : null }
    const during = async (f) => { const b0 = busy(), t0 = Date.now(), r = await f(), ms = Date.now() - t0, b1 = busy(); return { ...r, ms, busy: Object.fromEntries(Object.keys(b1).map((k) => [k, Math.round(100 * (b1[k] - (b0[k] ?? 0)) / ms)])) } }
    await act('how fast it draws', async () => {
      if (!long) { await fresh(); await folder('shop'); await model('Soak', 'Soak one'); await mode('Full access'); long = await say('long', 400); await arrives(long); await t.wait(() => { ev.look(); return long.end }, 'the long answer', 180_000); await t.engine('task.pin', { task: long.task, pinned: true }) }
      const scroll = []
      for (let i = 0; i < 3; i++) {
        await open(probes[0].task); await sleep(400); await open(long.task); await sleep(1500)
        scroll.push(await during(async () => { await t.run(`(() => { window.drew = null; const c = document.querySelector('[data-chat]'), all = []; let last = performance.now(), n = 0; const go = (now) => { all.push(now - last); last = now; c.scrollTop -= 40; ++n < 240 ? requestAnimationFrame(go) : (window.drew = all) }; requestAnimationFrame(go) })()`); await t.until('!!window.drew', 'the scrolling', 60_000); return sum(await t.run('window.drew')) }))
        await t.key('End', { ctrl: true }); await sleep(300)
      }
      await fresh(); await folder('shop'); await model('Soak', 'Soak one'); await mode('Full access'); const m = await say('stream', 60); await arrives(m); await t.until(chatHas(`${tag(m.n, 'a')} line 4 `), 'the first lines', 60_000)
      const words = await during(async () => { await t.run(`(() => { window.drew = []; window.drawing = true; let last = performance.now(); const go = (now) => { window.drew.push(now - last); last = now; if (window.drawing) requestAnimationFrame(go) }; requestAnimationFrame(go) })()`); await sleep(8000); await t.run('window.drawing = false'); return sum(await t.run('window.drew')) })
      await t.wait(() => { ev.look(); return m.end }, 'the end of the answer', 60_000); put('draw.jsonl', { name, scroll, words }); log(`draw, ${name}: ${str({ scroll, words })}`)
    })
  }
  const count = async (name) => {
    if (!process.env.PARTS) return
    if (process.platform === 'linux') {
      // The maps of the page's program, and what WebKit's own collector said last (JSC_logGC=1): how much is ours.
      const pid = running().find((x) => x[1] === 'web-page')?.[0], maps = JSON.parse(execFileSync('sudo', ['python3', '-I', join(here, '../grow/maps.py'), String(pid)], { encoding: 'utf8', maxBuffer: 1e8 }))
      let said = ''; try { said = readFileSync(w.logs['window.txt'], 'utf8') } catch { /* it wrote nothing */ } const by = {}; for (const l of said.split('\n')) { const h = /^\[GC<(0x\w+)>/.exec(l)?.[1], kb = /=> (\d+)kb, p=/.exec(l)?.[1]; if (h && kb) by[h] = +kb }
      const scripts = Object.values(by).length ? Math.round(Math.max(...Object.values(by)) / 102.4) / 10 : null, x = { name, maps, scripts, page: await page(), answers: [...sent.values()].filter((m) => m.end).length, chats: tasks.size }
      put('parts.jsonl', x); log(`parts, ${name}: ${str({ all: maps.all, scripts, ...maps.parts })}`); return
    }
    if (!windows) return
    const port = readFileSync(join(w.data, 'webview/EBWebView/DevToolsActivePort'), 'utf8').split('\n')[0], b = await lineTo((await (await fetch(`http://127.0.0.1:${port}/json/version`)).json()).webSocketDebuggerUrl)
    await t.main.send('HeapProfiler.collectGarbage'); await sleep(3000); const own = JSON.parse(execFileSync('python', ['-I', join(here, 'watch.py'), w.top, '-'], { encoding: 'utf8', maxBuffer: 1e8 })).filter((x) => /^web/.test(x[1])).map((x) => [x[1], Math.round(x[3] / 104857.6) / 10])
    const p = await parts(b); b.close(); const r = p.programs.filter((x) => x.is === 'Renderer').sort((a, c) => c.whole - a.whole)[0], x = await page()
    put('parts.jsonl', { name, own, page: x, answers: [...sent.values()].filter((m) => m.end).length, chats: tasks.size, whole: r?.whole, totals: r?.totals, list: r?.list, gpu: p.programs.find((x) => /GPU/i.test(x.is))?.list }); log(`parts, ${name}: ${str({ own: own.find((o) => o[0] === 'web-renderer')?.[1], whole: r?.whole, ...Object.fromEntries(Object.entries(r?.list ?? {}).filter(([k]) => !k.includes('/'))) })}`)
  }
  const next50 = { at: 50 }

  // ---------- the day

  const projects = [...t.list().values()].filter((x) => x.folder && !x.agent), project = projects[0]?.id; if (!project) throw new Error('no project')
  await rest('0')
  const auto = { name: 'Look at the shop', project, text: 'say: The automation looked at the shop. | It found nothing.', agent: 'fake', model: null, effort: null, setting: 'on_its_own', starts: { on: 'time', every: { is: 'minutes', minutes: every.auto, weekdays: false } }, first: windows ? 'echo go' : 'echo go', catch_up: false, limit: { minutes: null, percent: null }, pause_after: null }
  await t.engine('auto.set', { id: null, plan: auto, on: true }); await sleep(1500); if (!existsSync(join(w.data, 'auto/list.json')) || !/Look at the shop/.test(readFileSync(join(w.data, 'auto/list.json'), 'utf8'))) fault('the automation', 'it was not kept')
  if (process.env.QUITASK) {
    // Quit while a chat has a question open: what stands on the screen, and what is left before and after an answer to it.
    const programs = () => JSON.parse(execFileSync('python', ['-I', join(here, 'watch.py'), w.top, '-'], { encoding: 'utf8' })).map((x) => `${x[1]} ${x[0]}`), windowsNow = () => spawnSync('bash', ['-c', `for i in $(xdotool search --onlyvisible --name '.*'); do echo "$i $(xdotool getwindowpid $i 2>/dev/null) $(xdotool getwindowname $i)"; done`], { encoding: 'utf8' }).stdout.trim().split('\n')
    if (process.env.QUITASK === 'real') {
      // As a person has it: the question itself, both answers to it, a second Quit, and the folder chooser, which is made the same way.
      const x = (...a) => spawnSync('xdotool', a.map(String), { encoding: 'utf8', timeout: 5000 }).stdout.trim(), ids = () => x('search', '--onlyvisible', '--name', '.*').split('\n').filter(Boolean)
      let shots = 0; const see = (what) => { const f = `real-${++shots}-${what.replace(/ /g, '-')}.png`; w.screen(join(out, f)); log(`${f}: ${str(programs())} windows ${str(windowsNow())}`) }
      const fresh = async (before, what) => { for (const s0 = Date.now(); Date.now() - s0 < 10_000; await sleep(200)) { const id = ids().find((i) => !before.includes(i) && x('getwindowname', i)); if (id) { await sleep(1200); log(`${what}: a new window after ${Date.now() - s0} ms, "${x('getwindowname', id)}"`); return id } } log(`${what}: no new window in 10 s`); return null }
      const press = async (id, part) => { const g = Object.fromEntries(x('getwindowgeometry', '--shell', id).split('\n').map((l) => l.split('='))); x('mousemove', '--window', id, Math.round(g.WIDTH * part), g.HEIGHT - 18, 'click', 1); await sleep(4000); log(`the question is ${ids().includes(id) ? 'still there' : 'gone'}`) }
      const quit = async (what) => { const before = ids(); writeFileSync(join(w.data, 'quit-now'), ''); const id = await fresh(before, what); see(what); return id }
      plans.unshift(['question']); made = 0; await begin(); const s = slots.at(-1); await t.wait(() => { ev.look(); return tasks.get(s.task)?.q }, 'the question', 60_000); await sleep(1000); ending = true; see('before')
      let id = await quit('Quit'); if (id) { await press(id, 0.75); see('after Cancel') }
      const before = ids(); await t.run(`window.folder = 'waits', void window.__TAURI_INTERNALS__.invoke('plugin:dialog|open', { options: { directory: true } }).then((v) => { window.folder = 'gave ' + v }, (e) => { window.folder = 'failed ' + e })`)
      const f = await fresh(before, 'the folder chooser'); see('folder chooser'); if (f) { x('key', 'Escape'); await sleep(2000) } log(`the folder chooser: ${await t.run('window.folder')}`)
      id = await quit('Quit again'); if (id) { await press(id, 0.25); see('after Quit the window') }
      log(`outside.txt: ${existsSync(join(w.data, 'outside.txt')) ? readFileSync(join(w.data, 'outside.txt'), 'utf8') : 'not there'}`); copyLogs(); meter.kill(); return
    }
    for (const [name, plan] of [['no question', null], ['an open question', ['question']]]) {
      if (plan) { plans.unshift(plan); made = 0; await begin(); const s = slots.at(-1); await t.wait(() => { ev.look(); return tasks.get(s.task)?.q }, 'the question', 60_000); await sleep(1000) }
      ending = true; log(`${name}, before Quit: ${str(programs())}`); const s0 = Date.now(); writeFileSync(join(w.data, 'quit-now'), '')
      for (const at of [6, 15]) { while (Date.now() - s0 < at * 1000) await sleep(200); w.screen(join(out, `quit-${name.replace(/ /g, '-')}-${at}.png`)); log(`${name}, ${at} s after Quit: ${str(programs())} windows ${str(windowsNow())}`) }
      if (plan) { spawnSync('xdotool', ['key', 'Return']); await sleep(8000); w.screen(join(out, 'quit-after-enter.png')); log(`8 s after Enter: ${str(programs())} windows ${str(windowsNow())}`) }
      else { await w.again(); await t.until(`!!document.querySelector('textarea')`, 'the window again', 60_000); await sleep(3000); await tools() }
    }
    copyLogs(); meter.kill(); return
  }
  if (process.env.EACH) {
    // One kind of thing at a time, many times, and after each the parts.
    await t.engine('auto.on', { id: JSON.parse(readFileSync(join(w.data, 'auto/list.json'), 'utf8')).autos?.[0]?.id, on: false }).catch(() => {})
    const whole = async (plan, also) => { plans.unshift(plan); made = 0; const n = slots.length; await begin(); plans.shift(); const s = slots[n]; if (!s) return; if (also) await also(s); for (const s0 = Date.now(); !s.over && Date.now() - s0 < 120_000; await sleep(200)) { ev.look(); s.late = 0; s.next = Math.min(s.next, 1); await goes(s) } slots.splice(slots.indexOf(s), 1); old.push(s) }
    const calm = async () => { await open(probes[0].task); await sleep(6000) }, still = { plan: [], i: 0, own: true, m: probes[0], task: probes[0].task, over: false }
    await calm(); await count('at the start'); const hold = async (f) => { slots.push(still); try { return await f() } finally { slots.splice(slots.indexOf(still), 1) } }
    const kinds = [
      ['nothing, a minute', 1, () => sleep(60_000)], ['short answers', 15, () => whole(['stream 30'])], ['long answers at once', 10, () => whole(['long 400'])], ['a chart or drawing', 12, () => whole(['visual'])], ['a changed file', 12, () => whole(['file'])], ['steps', 12, () => whole(['steps'])], ['subagents', 6, () => whole(['subagents'])], ['a question', 6, () => whole(['question'])],
      ['stopped answers', 10, () => whole(['stop'])], ['a waiting message, up and down', 10, () => whole(['stream 90'], async (s) => { s.queued = await say('stream', 6); s.queued.measured = false; await wander(s) })],
      ['the panel, a PDF and the changes', 20, () => hold(looks.panel)], ['the overview', 30, looks.overview], ['the settings', 20, looks.settings], ['search', 30, looks.search], ['clicks and keys', 15, shown], ['hidden and back', 4, looks.hide], ['two chats in turn', 60, async () => { await open(probes[1].task); await sleep(200); await open(probes[0].task); await sleep(200) }],
    ]
    for (const [name, n, f] of kinds) { for (let i = 0; i < n; i++) await f(); await calm(); await count(`${n} x ${name}`) }
    copyLogs(); ending = true; meter.kill(); line?.close(); return
  }
  await count('at the start')
  const from = Date.now(), end = from + MINUTES * 60_000, gap = (MINUTES * 60_000) / CHATS; const due = Object.fromEntries(Object.entries(every).map(([k, v]) => [k, from + v * 60_000 * (0.4 + rand() * 0.6)])); let nextMinute = Date.now() + 60_000, nextRest = 1, nextChat = Date.now()
  while (Date.now() < end) {
    try { ev.look() } catch (e) { fault('reading the chats', e.message) }
    if (meterGone !== null) { fault('the meter', `ended with ${meterGone}`); meterGone = null }
    for (const s of [...slots]) if (s.over) { slots.splice(slots.indexOf(s), 1); old.push(s) }
    if (nextRest < RESTS - 1 && Date.now() > from + (nextRest * (end - from)) / (RESTS - 1)) { await rest(String(nextRest++)); nextMinute = Date.now() + 60_000; continue }
    if (Date.now() > nextMinute) {
      nextMinute += 60_000; const r = await shown(), all = {}; for (const k of Object.keys(times)) { all[k] = { ms: median(times[k]), most: times[k].length ? Math.round(Math.max(...times[k])) : null, n: times[k].length }; times[k] = [] }
      put('minutes.jsonl', { times: all, page: r.page, chats: tasks.size, messages: sent.size, busy: [...tasks.values()].filter((x) => x.busy).length, asks: [...tasks.values()].filter((x) => x.q).length, ui: ui.done })
      if (Math.round(min()) % 5 === 0) { log(`${tasks.size} chats, ${sent.size} messages, ${faults.length} faults, click ${all.click.ms} ms, key ${all.key.ms} ms, message ${all.bubble.ms} ms, first word ${all.first.ms} ms`); copyLogs() }
    }
    if (process.env.PARTS && [...sent.values()].filter((m) => m.end).length >= next50.at) { await count(`${next50.at} answers`); next50.at += 50 }
    let did = false
    if (slots.length < AT_ONCE && made < CHATS && Date.now() >= Math.min(nextChat, slots.length < 3 ? 0 : Infinity)) { nextChat = Math.max(nextChat + gap, Date.now() - 3 * gap); await begin(); did = true }
    for (const s of [...slots]) if (!s.over && await goes(s)) did = true
    for (const k of ['panel', 'search', 'wake', 'offline', 'hide', 'overview', 'settings']) if (Date.now() > due[k]) { if (k === 'hide' && !hosted) { due[k] = Infinity; continue } const r = await looks[k](); due[k] = Date.now() + (r === false ? 10_000 : every[k] * 60_000); did = true }
    if (Date.now() > due.commit) { due.commit += every.commit * 60_000; try { git('add', '-A'); git('commit', '-q', '-m', 'What the agents made') } catch { /* nothing new */ } }
    // Now and then only looking: another chat, and up and down in it.
    if (!did && slots.length > 1 && rand() < 0.15) await act('look at another chat', async () => { const s = pick(slots); if (tasks.get(s.task) && await seen(s.task)) { await open(s.task); await t.run(`(() => { const c = document.querySelector('[data-chat]'); if (c) { c.scrollTop = c.scrollHeight * ${rand().toFixed(2)}; setTimeout(() => { c.scrollTop = c.scrollHeight }, 400) } })()`); await sleep(500) } })
    await sleep(250)
  }
  await t.run(`void 0`); const l = JSON.parse(readFileSync(join(w.data, 'auto/list.json'), 'utf8')), mine = (l.autos ?? l)[0]; if (mine?.id) await t.engine('auto.on', { id: mine.id, on: false }); await sleep(5000)
  await rest('end')

  // ---------- is it all right?

  ev.look(); const verdict = { chats: tasks.size, messages: sent.size, once: 0, never: [], more: [], whole: 0, wrong: [], unfinished: [], ends: {}, shown: 0, not_shown: [], automations: 0, autos: 0 }
  const heard = new Map(); for (const [, , what, name] of agentLog()) if (what === 'heard') heard.set(name, (heard.get(name) ?? 0) + 1)
  for (const m of sent.values()) {
    const name = `${tag(m.n)} (${m.text.slice(6, 40)})`; m.times === 1 ? verdict.once++ : m.times ? verdict.more.push(`${name}: ${m.times} times`) : verdict.never.push(name + (m.lost ? ', and the person saw that it did not go' : ''))
    if (!m.times) continue; verdict.ends[`${m.kind} ${m.end}`] = (verdict.ends[`${m.kind} ${m.end}`] ?? 0) + 1; if (!m.end) { verdict.unfinished.push(name); continue }
    if (m.how !== 'soak') { m.end === 'turn.done' && m.said.length ? verdict.whole++ : verdict.wrong.push(`${name}: ${m.end}, ${m.said.length} texts, ${m.why ?? ''}`); continue }
    const whole = answer(asked(m.text)).trim(), said = m.said.map((x) => x.trim()), told = heard.get(tag(m.n)) ?? 0; if (told !== 1) verdict.wrong.push(`${name}: the agent heard it ${told} times`)
    if (m.kind === 'crash') m.end === 'turn.failed' && said.length === 1 && whole.startsWith(said[0]) ? verdict.whole++ : verdict.wrong.push(`${name}: ${m.end} (${m.why}), ${said.length} texts, a begin of the answer: ${whole.startsWith(said[0] ?? '?')}`)
    else if (m.stopped) said.length <= 1 && whole.startsWith(said[0] ?? '') ? verdict.whole++ : verdict.wrong.push(`${name}: stopped, ${said.length} texts, ${str(said.at(-1)?.slice(-80))}`)
    else said.length === 1 && said[0] === whole && m.end === 'turn.done' ? verdict.whole++ : verdict.wrong.push(`${name}: ${m.end}, ${said.length} texts of ${said.map((x) => x.length)} letters, it should be ${whole.length}`)
  }
  const autoRuns = [...tasks.values()].filter((k) => ![...sent.values()].some((m) => m.task === k.id)); verdict.autos = autoRuns.length; for (const k of autoRuns) if (k.kinds['message.user'] !== 1 || k.kinds['turn.done'] !== 1) verdict.wrong.push(`a chat of the automation, ${k.id}: ${str(k.kinds)}`)
  // Every chat once more on the screen: its last message stands there once, with its whole answer.
  const every_ = [...new Set([...sent.values()].map((m) => m.task).filter(Boolean))], until = Date.now() + (short ? 5 : 25) * 60_000
  for (const id of every_) {
    if (Date.now() > until) { verdict.not_looked_at = every_.length - verdict.shown - verdict.not_shown.length; break }
    const m = words(id), last = m.how === 'soak' && m.end === 'turn.done' ? `The end of ${tag(m.n, 'a')}.` : null
    const r = await act('look at every chat once more', async () => { await open(id); const has = `[...document.querySelectorAll('[data-chat] .r-me .bubble, [data-chat] .bubble')].filter((e, i, l) => e.innerText.includes(${str(tag(m.n))}) && !l.some((o) => o !== e && o.contains(e))).length`; if (last) {
        // Left while an answer was written, a chat opens where you stopped reading, with a way to its end. That is meant so; without that way down it is a fault.
        await t.until(`${chatHas(last)} || !!document.querySelector('.latest')`, `the end of the answer to ${tag(m.n)}, or the way to it`, 8000); await sleep(300)
        if (!await t.run(chatHas(last))) { verdict.opened_where_you_stopped = (verdict.opened_where_you_stopped ?? 0) + 1; await t.click('.latest'); await t.until(chatHas(last), `the end of the answer to ${tag(m.n)}, after Latest`, 8000) }
      } const n = await t.run(has); if (n > 1) throw new Error(`${tag(m.n)} stands there ${n} times`) }); r ? verdict.shown++ : verdict.not_shown.push(tag(m.n))
  }
  writeFileSync(join(out, 'verdict.json'), str(verdict, null, 1)); log(`every message once: ${verdict.once} of ${verdict.messages}; whole answers: ${verdict.whole}; shown again: ${verdict.shown} of ${every_.length}`)
  await shown(); copyLogs()

  // ---------- Quit, and what is left then

  const left = () => JSON.parse(execFileSync('python', ['-I', join(here, 'watch.py'), w.top, '-'], { encoding: 'utf8', windowsHide: true }))
  if (process.env.SOAK_QUIT) {
    // One chat with an agent that is awake and a program that it left running, because that is what Quit has to end.
    await act('a last chat', async () => { await open(probes[0].task); const m = await say('stays'); await t.wait(() => { ev.look(); return m.end }, 'its answer', 60_000) }); await sleep(3000)
    verdict.before_quit = left(); resting++; const s0 = Date.now(); writeFileSync(join(w.data, 'quit-now'), '')
    let now; for (; Date.now() - s0 < 40_000; await sleep(1000)) { now = left(); if (!now.length) break }
    verdict.quit_ms = Date.now() - s0; verdict.after_quit = now; if (now.length) fault('something runs after Quit', str(now)); log(`Quit: ${now.length} programs left after ${Math.round(verdict.quit_ms / 1000)} s`)
    // The same data in a new window: what is gone now was held by the programs, and what is still there belongs to that many chats.
    await act('start again with all of it', async () => { const s1 = Date.now(); resting++; await w.again(); await t.until(`!!document.querySelector('textarea') && !!document.querySelector('.nav.task')`, 'the chats', 60_000); verdict.start_again_ms = Date.now() - s1; await tools(); resting = 0; if (windows) await t.main.send('Performance.enable'); heardWrong = 0; await sleep(20_000); await act('back to a small chat', () => open(probes[0].task)); const r = await shown(); await sleep(SLEEP > 100_000 ? 60_000 : 20_000); writeFileSync(join(w.top, 'mark'), 'after a new start'); await t.wait(() => !existsSync(join(w.top, 'mark')), 'the meter', 120_000); put('rests.jsonl', { name: 'after a new start', chats: tasks.size, messages: sent.size, ...r }) })
  }
  ending = true; writeFileSync(join(w.top, 'watch.end'), ''); await sleep(2500); meter.kill(); copyLogs()
  verdict.faults = {}; for (const f of faults) verdict.faults[f.kind] = (verdict.faults[f.kind] ?? 0) + 1; verdict.ui = ui; writeFileSync(join(out, 'verdict.json'), str(verdict, null, 1)); assert.ok(sent.size > 0)
}, {}, surroundings, { programs, lost: (logs) => { for (const [f, from] of Object.entries(logs)) try { copyFileSync(from, join(out, f)) } catch { /* it wrote nothing */ } } })
log('the run is over')
