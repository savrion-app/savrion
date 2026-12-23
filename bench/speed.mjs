// How fast and light Savrion is on a Mac and on Linux: node bench/speed.mjs <part> <rounds> <folder with old/ and new/> <out folder>
// Only on a machine of GitHub, started by speed.sh, which puts the programs and the small libraries in place. A pretend agent, no internet.
// Each number is of one window: what is measured often in it gives its median. The table has the median of the windows and the lowest and
// highest of them. A round is old, new, new, old, and the next one the other way round, so what slowly changes counts for both.
//   start  opening again, as after Quit: the engine is gone too, and the files are still in memory
//   cold   the same after the files were put out of memory. The machine under this one can still have them
//   rest   a window with five finished chats that nobody touches: processor over 60 s after the first minute, then memory
//   zero   what of the memory at rest is Savrion's: beside windows without anything of it (empty.c, empty.m), with an empty page (empty) and with
//          a plain page with a text box (box). -flat: WebKitGTK without its layers, so without a graphics card made of processor and memory
//          Also on Windows (zero-line.rs), so that per system it shows what Savrion itself adds
//   ours   the new version with one thing of its page switched off at a time, to see what of the memory and the processor at rest that is
//   asks   how often something is drawn at rest, who asks for it, and which thread pays: with the cursor in the box, and with no box chosen (-blur).
//          What the threads llvmpipe do is the work of a graphics card. Linux; on a Mac only what the page asks
//   layers the same as asks, with the box or what lies behind the page as a layer of its own
//   mic    opening again, with the setting for the microphone switched off from outside too (Linux)
//   send   opening again, and when the agents are there, so that a first message can go. The pretend agent is a program that is asked too
//   use    new chat, first word, typing in an empty box and in a long chat, opening chats, moving through one
//   word   where the time to the first word goes: when the agent had the question and answered, when that came into the window, into the page
//          and on the screen. In turns with the movements of the page and without them. Also on Windows. -flat as above
//   one, five   that many agents write: processor, memory and typing meanwhile
//   five-flat   the same without the layers of WebKitGTK (Linux): how much of it is drawing by the processor for want of a graphics card
//          -late there: with an engine that begins half a second later, to see whether it's in the way of the page
//          -bare there: with an empty home folder, so that the shell of the user has no settings to read (the engine asks it for its PATH)
//   looks  pictures of the same screens with the layers of WebKitGTK and without, and how many frames the movements get (Linux)
//   many   memory after 5, 20 and 35 chats
import { spawn, spawnSync, execFileSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { appendFileSync, chmodSync, closeSync, cpSync, existsSync, lstatSync, mkdirSync, mkdtempSync, openSync, readdirSync, readFileSync, readlinkSync, rmSync, writeFileSync } from 'node:fs'
import { cpus, loadavg, tmpdir } from 'node:os'
import { join } from 'node:path'
const [, , what, rounds, programs, out] = process.argv, here = import.meta.dirname, mac = process.platform === 'darwin', win = process.platform === 'win32', exe = win ? '.exe' : '', short = process.env.TRIAL === '1'
process.env.E2E_OUT = join(out, 'windows')
const { helpers, shop, sleep, str } = await import('../ui/test/e2e/lib.mjs'), { cdp, hosted, withWindow } = await import('../ui/test/window/kit.mjs')
if (!hosted || (win && !['start', 'send', 'zero', 'asks', 'layers', 'word'].includes(what))) throw new Error('Only on a machine of GitHub, and on Windows only start, zero, asks, layers and word')
const top = mkdtempSync(join(tmpdir(), 's-')), saved = join(top, 'saved'), log = join(top, 'agent.txt'), folder = shop(join(top, 'shop')), text = (f) => { try { return readFileSync(f, 'utf8') } catch { return '' } }
writeFileSync(log, ''); writeFileSync(join(folder, 'notes.md'), 'a small file'); mkdirSync(out, { recursive: true }); mkdirSync(process.env.E2E_OUT, { recursive: true })
const med = (l) => { const s = [...l].sort((a, b) => a - b), m = s.length >> 1; return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2 }, p95 = (l) => [...l].sort((a, b) => a - b)[Math.min(l.length - 1, Math.floor(l.length * .95))], r = (x, n = 1) => +(+x).toFixed(n)
const own = { own: [{ id: 'bench', name: 'Bench', command: `"${process.execPath}" "${join(here, 'agent.mjs')}" "${log}"`, on: true }] }

// ---------- Processes

const python = (...ids) => execFileSync('python', ['-I', join(here, 'procs.py'), ...ids], { encoding: 'utf8', maxBuffer: 1 << 26, windowsHide: true })
const same = win ? (a, b) => a.toLowerCase() === b.toLowerCase() : (a, b) => a === b
/// Every process: id, parent, program, processor time in ms, bytes read from the disk. On a Mac also its footprint and who asked for it.
function every() {
  const all = new Map()
  if (win) { for (const p of JSON.parse(python())) all.set(p.pid, p); return all }
  if (mac) {
    for (const l of execFileSync('sudo', ['-n', process.env.METER_PROCS], { encoding: 'utf8', maxBuffer: 1 << 26 }).split('\n')) {
      const [pid, parent, asked, foot, cpu, read, wakes, path] = l.split('\t'); if (path) all.set(+pid, { pid: +pid, parent: +parent, asked: +asked, foot: +foot, cpu: +cpu / 1e6, read: +read, wakes: +wakes, path })
    }
    return all
  }
  for (const d of readdirSync('/proc')) {
    if (!/^\d+$/.test(d)) continue
    const stat = text(`/proc/${d}/stat`), at = stat.lastIndexOf(')'); if (at < 0) continue
    const f = stat.slice(at + 2).split(' '); let path = stat.slice(stat.indexOf('(') + 1, at); try { path = readlinkSync(`/proc/${d}/exe`) } catch { /* of another user */ }
    all.set(+d, { pid: +d, parent: +f[1], path, cpu: (+f[11] + +f[12]) * 10 })
  }
  return all
}
/// Bytes that a process of Linux holds. `pss` divides what is shared between its users, `uss` is only its own, `rss` counts shared parts
/// once for each. Of `pss`: `anon` is its own data, `file` the parts of programs and libraries, `shmem` what processes pass to each other.
function held(pid) {
  const t = text(`/proc/${pid}/smaps_rollup`), kb = (n) => +(new RegExp(`^${n}:\\s+(\\d+)`, 'm').exec(t)?.[1] ?? 0) * 1024
  return { pss: kb('Pss'), rss: kb('Rss'), anon: kb('Pss_Anon'), file: kb('Pss_File'), shmem: kb('Pss_Shmem'), uss: kb('Private_Clean') + kb('Private_Dirty'), read: +(/read_bytes: (\d+)/.exec(text(`/proc/${pid}/io`))?.[1] ?? 0) }
}
const webkit = (p) => (win ? !!p.does : /WebKit/.test(p.path) && !/WebKitWebDriver/.test(p.path))
const does = (p) => (win ? (/^gpu/.test(p.does) ? 'drawing' : /^renderer/.test(p.does) ? 'page' : /NetworkService/.test(p.does) ? 'network' : /^browser/.test(p.does) ? 'browser' : 'other')
  : /GPU/i.test(p.path) ? 'drawing' : /Network/.test(p.path) ? 'network' : /WebContent|WebProcess/.test(p.path) ? 'page' : 'other')
/// The processes of one window by what they do. On Linux the parts of WebKit are its children. On a Mac the system starts them (parent 1):
/// they are those of WebKit that weren't there before the window. `found` says what the other two ways give: who asked for them, by a function
/// that Apple doesn't document, and what WebKit itself says (rest only, meter.m).
function family(all, pid, engine, before) {
  const kids = new Map(); for (const p of all.values()) kids.set(p.parent, [...(kids.get(p.parent) ?? []), p])
  const mine = new Map(), add = (p, role) => { if (!p || mine.has(p.pid) || /WebKitWebDriver/.test(p.path)) return; mine.set(p.pid, { ...p, role }); for (const k of kids.get(p.pid) ?? []) add(k, role === 'engine' || role === 'agents' ? 'agents' : 'other') }
  const engines = [...all.values()].filter((p) => same(p.path, engine)); for (const p of engines) add(p, 'engine')
  add(all.get(pid), 'window')
  for (const p of all.values()) if (webkit(p) && (mine.has(p.pid) || !before.has(p.pid))) mine.set(p.pid, { ...p, role: does(p) })
  return mine
}
const names = (m) => [...m.values()].map((p) => `${p.role} ${p.path.split(/[\\/]/).at(-1)}`).sort().join(', ')
const screenOf = (all) => [...all.values()].filter((p) => /\/WindowServer$|Xvfb$|\\dwm\.exe$/i.test(p.path)).reduce((n, p) => n + p.cpu, 0)
const whole = () => { let busy = 0, all = 0; for (const c of cpus()) { const t = Object.values(c.times).reduce((a, b) => a + b, 0); all += t; busy += t - c.times.idle } return [busy, all] }
/// Percent of one core over so many seconds, by part, without the pretend agents. `screen`: the program of the system that puts all windows together.
async function processor(w, secs) {
  const a = every(), x = whole(), t = performance.now(); await sleep(secs * 1000); const b = every(), y = whole(), ms = performance.now() - t, parts = {}, mine = family(b, w.pid, w.engine, w.before); let wakes = 0, cycles = 0
  for (const p of mine.values()) { parts[p.role] = (parts[p.role] ?? 0) + 100 * (p.cpu - (a.get(p.pid)?.cpu ?? 0)) / ms; if (win && p.role !== 'agents') cycles += p.cycles - (a.get(p.pid)?.cycles ?? 0); wakes += (p.role === 'agents' ? 0 : p.wakes - (a.get(p.pid)?.wakes ?? 0)) / ms * 1000 }
  const app = Object.entries(parts).filter(([k]) => k !== 'agents').reduce((n, [, v]) => n + v, 0)
  return { cpu: r(app, 2), ...Object.fromEntries(Object.entries(parts).map(([k, v]) => [`cpu_${k}`, r(v, 2)])), cpu_screen: r(100 * (screenOf(b) - screenOf(a)) / ms, 2), machine_busy: r(100 * (y[0] - x[0]) / (y[1] - x[1])), ...(mac && { wakes: r(wakes) }), ...(win && { million_cycles_a_second: r(cycles / ms / 1000, 2) }) }
}
/// Memory in MB (of a million bytes) by part, the middle one of five looks. On a Mac the footprint, as Activity Monitor shows it. On Windows
/// what no other process shares, which is `own_mb` on Linux.
async function memory(w) {
  const looks = []
  for (let i = 0; i < 5; i++) {
    if (i) await sleep(1200)
    const o = { mb: 0, own_mb: 0, agents: 0, mb_agents: 0 }, mine = family(every(), w.pid, w.engine, w.before), all = win && new Map(JSON.parse(python([...mine.keys()].join())).map((m) => [m.pid, { ...m, pss: m.uss }]))
    for (const p of mine.values()) {
      const h = mac ? { pss: p.foot } : win ? all.get(p.pid) : held(p.pid)
      if (!h) continue
      const mb = h.pss / 1e6
      if (p.role === 'agents') { o.mb_agents += mb; o.agents++; continue }
      o.mb += mb; if (win) for (const [k, v] of [['own_mb', h.uss], ['asked_for_mb', h.private], ['in_memory_mb', h.rss]]) o[k] = (o[k] ?? 0) + v / 1e6
      else if (!mac) for (const [k, v] of [['own_mb', h.uss], ['counted_double_mb', h.rss - h.pss], ['data_mb', h.anon], ['files_mb', h.file], ['shared_mb', h.shmem]]) o[k] = (o[k] ?? 0) + v / 1e6; o[`mb_${p.role}`] = (o[`mb_${p.role}`] ?? 0) + mb
    }
    if (mac) delete o.own_mb
    looks.push({ o, mine })
  }
  looks.sort((a, b) => a.o.mb - b.o.mb); const { o, mine } = looks[2]
  return { values: Object.fromEntries(Object.entries(o).map(([k, v]) => [k, r(v)])), names: names(mine), mine }
}

/// What the memory of each part consists of, to look for causes: the largest kinds, in MB. It is read after everything was measured.
function kinds_of(mine) {
  if (win) return Object.fromEntries(JSON.parse(python([...mine.keys()].join())).map((m) => [`${mine.get(m.pid).role} ${m.pid} ${mine.get(m.pid).does}`, { own: r(m.uss / 1e6), asked_for: r(m.private / 1e6), in_memory: r(m.rss / 1e6) }]))
  const all = {}
  for (const p of mine.values()) {
    if (p.role === 'agents') continue
    if (mac) { all[`${p.role} ${p.pid}`] = spawnSync('sudo', ['-n', 'footprint', '-p', String(p.pid)], { encoding: 'utf8', timeout: 60_000 }).stdout?.split('\n').slice(0, 45); continue }
    const kinds = {}; let name = ''
    for (const l of text(`/proc/${p.pid}/smaps`).split('\n')) {
      const head = /^[0-9a-f]+-[0-9a-f]+ (\S+) \S+ \S+ \S+\s*(.*)$/.exec(l); if (head) { name = head[2] ? head[2].split('/').at(-1) : `no name ${head[1]}`; continue }
      const pss = /^Pss:\s+(\d+)/.exec(l); if (pss) kinds[name] = (kinds[name] ?? 0) + +pss[1] * 1024 / 1e6
    }
    all[`${p.role} ${p.pid}`] = Object.fromEntries(Object.entries(kinds).sort((a, b) => b[1] - a[1]).slice(0, 15).map(([k, v]) => [k, r(v)]))
  }
  return all
}

// ---------- A window that only the small library knows: opening and rest

/// `new-flat` is the program of `new`, with one setting of WebKitGTK.
const plain = (v) => /^(empty|box)/.test(v), place = (v) => join(programs, plain(v) ? 'empty' : v.endsWith('-late') ? v : v.split('-')[0]), program = (v) => (mac && !plain(v) ? join(place(v), 'Savrion.app/Contents/MacOS/savrion') : join(place(v), 'savrion' + exe))
const engineOf = (v) => program(v).replace(/(\.exe)?$/, `-engine${v.endsWith('-late') ? '-late' : ''}${exe}`)
const running = (path) => [...every().values()].filter((p) => same(p.path, path)).map((p) => p.pid), stop = (pid) => { try { process.kill(pid, 'SIGKILL') } catch { /* gone */ } }
const bare = join(top, 'bare'); mkdirSync(bare)
let n = 0
async function open(v, data, meter, front = 0) {
  const lines = join(top, `lines-${++n}`), page = join(top, `page-${n}.js`), said = openSync(join(out, 'windows', 'said.txt'), 'a'), engine = engineOf(v), before = new Set([...every().values()].filter(webkit).map((p) => p.pid))
  writeFileSync(page, `const METER = ${str(meter)}, STILL = ${meter.still ? STILL : null};\n${readFileSync(join(here, 'meter-page.js'), 'utf8')}`); writeFileSync(lines, '')
  const env = { ...process.env, SAVRION_DATA: data, SAVRION_POS: mac ? '0,40' : '20,20', SAVRION_FAKE_SPEED: '1', GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: join(top, 'none'), ...(v.endsWith('-flat') && { WEBKIT_DISABLE_COMPOSITING_MODE: '1' }), ...(v.endsWith('-nomic') && { SAVRION_METER_NO_MIC: '1' }), ...(v.endsWith('-bare') && { HOME: bare }), ...((what === 'mic' || (what === 'start' && process.env.METER_VERSIONS)) && !win && !mac && { SAVRION_METER_LATE: '1' }), ...(win && { WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0' }), ...(plain(v) && { METER_SIZE: size, METER_HTML: join(here, `${v.split('-')[0]}.html`) }), SAVRION_METER: lines, SAVRION_METER_PAGE: page, ...(mac && stores[data] && { SAVRION_METER_STORE: stores[data] }), ...(front && { SAVRION_METER_FRONT: String(front) }), ...(!win && { [mac ? 'DYLD_INSERT_LIBRARIES' : 'LD_PRELOAD']: process.env.METER_LIBRARY }) }
  // The number of the port that the window before it had, in the same folder, leads nowhere.
  if (win) { const f = join(data, 'webview/EBWebView/DevToolsActivePort'); for (let i = 0; ; i++) { try { rmSync(f, { force: true }); break } catch (e) { if (i > 40) throw e; await sleep(250) } } }
  const from = Date.now(), child = spawn(program(v), ['--fake'], { stdio: ['ignore', said, said], env }); closeSync(said); let ended = null; child.once('exit', (c, s) => { ended = c ?? s }); child.once('error', (e) => { ended = e.message })
  const all = () => Object.assign({}, ...text(lines).split('\n').filter((l) => l.endsWith('}')).map((l) => JSON.parse(l)))
  // No library on Windows: WebView2 has a port, for all windows of the zero line alike. Nobody is connected while it is measured.
  let known = null; const asks = async () => {
    const f = join(data, 'webview/EBWebView/DevToolsActivePort'); for (const s = Date.now(); !text(f); await sleep(50)) { if (ended !== null) throw new Error(`the window ended with ${ended}`); if (Date.now() - s > 40_000) throw new Error('WebView2 gave no port') }
    const page = await cdp(+text(f).split('\n')[0]); try { await page.until(plain(v) ? `document.readyState === 'complete'` : `!!document.querySelector('.start textarea')`, 'the page', 40_000)
      return { facts: await page.run(`({ wide: innerWidth, high: innerHeight, scale: devicePixelRatio, focus: document.hasFocus(), seen: document.visibilityState, rem: (() => { const e = document.createElement('i'); e.style.cssText = 'position:absolute;visibility:hidden;width:100rem'; document.body.append(e); const w = e.getBoundingClientRect().width; e.remove(); return w / 100 })(), wrong: [] })`) } } finally { page.close() }
  }
  /// Opening on Windows: the same script as on the other systems, but over the port, so it's there a moment after the page began. When the
  /// page was drawn it knows afterwards. When you can type is an upper limit: the port connects first.
  let line = null; const typedOnWindows = async (key) => {
    if (!line) {
      const f = join(data, 'webview/EBWebView/DevToolsActivePort'); for (const s = Date.now(); !text(f); await sleep(5)) { if (ended !== null) throw new Error(`the window ended with ${ended}`); if (Date.now() - s > 40_000) throw new Error('WebView2 gave no port') }
      line = await cdp(+text(f).split('\n')[0], (t) => !/^about:/.test(t.url))
    }
    // The port already names the page while the empty one before it is still there. What was put in that one is gone, so this looks each time.
    const put = `if (!window.METER_SAID && location.protocol !== 'about:') { window.METER_SAID = []; ((webkit) => { ${readFileSync(page, 'utf8')} })({ messageHandlers: { savrionMeter: { postMessage: (m) => METER_SAID.push(JSON.parse(m)) } } }) }`
    for (const s = Date.now(); ; await sleep(5)) {
      const said = await line.run(`${put}; window.METER_SAID && Object.assign({}, ...METER_SAID)`).catch((e) => { if (/context|navigat/i.test(e.message)) return null; throw e }); if (said && key in said) return said
      if (ended !== null) throw new Error(`the window ended with ${ended}`)
      if (Date.now() - s > 60_000) throw new Error(`the page never said ${key}: ${str({ said, page: await line.run(`({ at: location.href, seen: document.visibilityState, focus: document.hasFocus(), active: document.activeElement?.nodeName, state: document.readyState })`) })}`)
    }
  }
  const until = async (key, ms = 60_000) => {
    if (win && meter.type) return typedOnWindows(key)
    if (win) return (known ??= await asks())
     for (const s = Date.now(); ; await sleep(25)) { const a = all(); if (key in a) return a; if (ended !== null) throw new Error(`the window ended with ${ended}`); if (Date.now() - s > ms) throw new Error(`the page never said ${key}: ${str(a)}`) } }
  const end = async () => {
    line?.close()
    // The window starts a new engine when its own one is gone, so only the one that was asked to stop counts. Its id was kept before that.
    const lives = () => running(engine).some((p) => had.includes(p)); for (const s = Date.now(); meter.stop && Date.now() - s < 3000 && lives(); await sleep(10)); const left = meter.stop && lives()
    stop(child.pid); for (let i = 0; i < 3; i++) { for (const p of running(engine)) stop(p); await sleep(150) }
    // WebKit on a Mac ends its own parts a moment later. The next window may not count them.
    for (const s = Date.now(); Date.now() - s < 15_000 && [...every().values()].some((p) => webkit(p) && !before.has(p.pid)); await sleep(200));
    return left
  }
  let had = []; const keep = () => { had = running(engine) }
  return { pid: child.pid, engine, before, from, until, all, end, keep, port: () => +text(join(data, 'webview/EBWebView/DevToolsActivePort')).split('\n')[0] }
}
/// What the page keeps, by the folder it belongs to: a new folder has nothing yet. Elsewhere it stands in that folder itself.
const stores = {}, fresh = (name) => { const d = join(top, name); stores[d] = randomUUID().toUpperCase(); rmSync(d, { recursive: true, force: true }); cpSync(saved, d, { recursive: true }); chmodSync(d, 0o700); return d }
/// Nothing is corrected: a page of another size would draw something else than the version it is compared with.
const sized = (a) => { if (!process.env.METER_VERSIONS && !(a.facts.rem > 0.8 && a.facts.rem < 1.6)) throw new Error(`the page has the wrong size: 1rem is ${a.facts.rem} px`); return a }
const homes = {}
/// How long the thread of the window was busy between two moments, in stretches of more than 6 ms.
const busy = (a, from, to) => r((a.late ?? []).reduce((n, [t, ms]) => n + Math.max(0, Math.min(t + ms, to) - Math.max(t, from)), 0))
/// The first start of a copy isn't counted: then the system looks at the new program, and Savrion at its new data.
async function starts(v, cold, send = false) {
  if (!homes[v]) { homes[v] = fresh('home-' + v); const w = await open(v, homes[v], { type: true, stop: true, send }); try { note({ part: 'first', v, facts: (await w.until('typed'), w.keep(), await w.until('done')).facts }) } finally { await w.end() } await sleep(1500) }
  if (cold) { execFileSync('sync'); spawnSync('sudo', ['-n', ...(mac ? ['purge'] : ['sh', '-c', 'echo 3 > /proc/sys/vm/drop_caches'])], { stdio: 'inherit' }); await sleep(4000) }
  const w = await open(v, homes[v], { type: true, stop: true, send }); let left
  try {
    await w.until('typed'); w.keep(); const split = what === 'mic' || (what === 'start' && !!process.env.METER_VERSIONS && !win && !mac); if (split) await w.until('late'); const a = sized(await w.until('done')), at = (k) => (k in a ? r(a[k] - w.from) : NaN), read = [...family(every(), w.pid, w.engine, w.before).values()].reduce((s, p) => s + (mac ? p.read : held(p.pid).read), 0) / 1e6
    if (a.had) console.log(`     The box had "${a.had}" already`); if (a.facts.wrong.length) console.log(`     Errors in the page: ${a.facts.wrong.join('; ').slice(0, 400)}`)
    return { values: { first_picture_ms: r((win ? a.paint : Math.max(a.paint ?? NaN, a.shown)) - w.from), ready_ms: at('typed'), to_program_ms: at('loaded'), to_web_view_ms: at('view'), to_window_ms: at('shown'), to_page_ms: at('page'), to_first_script_ms: at('script'), to_paint_ms: at('paint'), to_box_ms: at('box'), ...(split && { to_page_asked_ms: at('asked'), to_mic_ms: at('mic'), to_page_given_ms: at('given'), window_busy_until_page_ms: busy(a, 0, a.page), window_busy_page_to_box_ms: busy(a, a.page, a.box), ...Object.fromEntries(Object.entries(a.used ?? {}).map(([k, [ran, waited]]) => [k, [ran, waited]]).flatMap(([k, [ran, waited]]) => [[`until_page_${k}_ran_ms`, r(ran)], [`until_page_${k}_waited_ms`, r(waited)]])) }), read_mb: r(read), ...(send && { agents_there_ms: at('agents'), agents_after_first_picture_ms: r(a.agents - a.paint) }) }, facts: { ...(send && { model: a.model, models: Object.entries(a).filter(([k]) => k.startsWith('model_')).map(([k, m]) => [r(k.slice(6) - w.from), m]) }),  ...a.facts, late: a.late?.map(([t, ms]) => [r(t - w.from), ms]) } }
  } finally { left = await w.end(); if (left) console.log('     The engine didn’t stop by itself'); await sleep(1500) }
}
/// The processor time of every thread of the page's process so far, by name, in ms. The threads of a kind are added up.
function threads(w) {
  const o = {}; if (mac || win) return o
  for (const p of family(every(), w.pid, w.engine, w.before).values()) if (p.role === 'page' || p.role === 'window') for (const t of readdirSync(`/proc/${p.pid}/task`)) {
    const l = text(`/proc/${p.pid}/task/${t}/stat`), at = l.lastIndexOf(')'); if (at < 0) continue
    const f = l.slice(at + 2).split(' '), k = `${p.role} ${l.slice(l.indexOf('(') + 1, at).replace(/[-:]?\d+$/, '')}`; o[k] = (o[k] ?? 0) + (+f[11] + +f[12]) * 10
  }
  return o
}
/// On Windows: what the page draws, as WebView2 itself writes it down, in a moment of its own after everything was measured.
async function traced(port, secs) {
  const to = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === 'page'), ws = new WebSocket(to.webSocketDebuggerUrl), kinds = {}; await new Promise((r, no) => { ws.onopen = r; ws.onerror = () => no(new Error('no connection to write down what is drawn')) })
  let over; const all = new Promise((r, no) => { over = r; setTimeout(() => no(new Error('WebView2 never gave what it drew')), (secs + 30) * 1000).unref() })
  ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.error) console.log('     ' + d.error.message); if (d.method === 'Tracing.tracingComplete') over(); if (d.method === 'Tracing.dataCollected') for (const e of d.params.value) if (e.ph === 'X' || e.ph === 'I' || e.ph === 'i') { const k = (kinds[e.name] ??= { times: 0, ms: 0 }); k.times++; k.ms += (e.tdur ?? e.dur ?? 0) / 1000 } }
  ws.send(str({ id: 1, method: 'Tracing.start', params: { transferMode: 'ReportEvents', traceConfig: { includedCategories: ['devtools.timeline', 'disabled-by-default-devtools.timeline', 'cc', 'viz'] } } })); await sleep(secs * 1000); ws.send(str({ id: 2, method: 'Tracing.end' })); try { await all } finally { ws.close() }
  return Object.fromEntries(Object.entries(kinds).sort((a, b) => b[1].ms - a[1].ms).slice(0, 30).map(([k, x]) => [k, `${r(x.times / secs, 2)} a second, ${r(x.ms / secs, 2)} ms a second`]))
}
/// On Windows the page has no script of ours before its own, so what differs is done over the port. The cursor has to blink, or the turn fails.
async function asksOfWindows(v) {
  const secs = short ? 15 : 60, w = await open(v, fresh('rest'), {}, 3000), page = async (f, ...a) => { const p = await cdp(w.port()); try { return await p.run(f, ...a) } finally { p.close() } }
  const state = () => page(`({ focus: document.hasFocus(), active: document.activeElement?.nodeName, animations: document.getAnimations().filter((a) => a.playState === 'running').length })`)
  try {
    const a = await w.until('done'); if (!plain(v)) sized(a); const front = JSON.parse(python('front', String(w.pid)))
    await page((css, blur) => { if (css) { const s = new CSSStyleSheet(); s.replaceSync(css); document.adoptedStyleSheets = [...document.adoptedStyleSheets, s] } if (blur) document.activeElement?.blur(); else document.querySelector('textarea')?.focus() }, ALL_ASKS[v].css ?? '', !!ALL_ASKS[v].blur)
    await sleep((short ? 15 : 60) * 1000); const before = await state(); await sleep(3000); const p = await processor(w, secs), after = await state(), blinks = (s) => s.focus && s.active === 'TEXTAREA'
    if (ALL_ASKS[v].blur ? blinks(before) || blinks(after) : !blinks(before) || !blinks(after)) throw new Error(`the cursor is not as asked: ${str({ front, before, after })}`)
    let seen; try { seen = await traced(w.port(), short ? 5 : 20) } catch (e) { seen = e.message }
    console.log(`     ${v}: ${str({ front, before, after, seen })}`); return { values: { ...p, running_animations: before.animations }, facts: { ...a.facts, front, before, after, seen } }
  } finally { await w.end() }
}
async function asks(v, name) {
  if (win) return asksOfWindows(v)
  const secs = short ? 15 : 60, settle = short ? 15 : 60, w = await open(v, fresh('rest'), { plain: plain(v), ...ALL_ASKS[v], count: { from: settle, secs } }, 3000)
  try {
    const a = await w.until('done'); if (!plain(v)) sized(a); focus(w.pid); const other = ALL_ASKS[v].away || ALL_ASKS[v].small ? await aside(!!ALL_ASKS[v].small) : null; await sleep(settle * 1000)
    const counts = mac || win ? null : spawn(process.env.METER_FRAMES, [String(secs)], { stdio: ['ignore', 'pipe', 'inherit'] }); let said = ''; counts?.stdout.on('data', (d) => { said += d }); const ended = counts && new Promise((r) => counts.once('close', r))
    const before = threads(w), p = await processor(w, secs), after = threads(w); await ended; const seen = said ? JSON.parse(said) : null, page = (await w.until('asks')).asks
    const by = Object.fromEntries(Object.entries(after).map(([k, ms]) => [k, r((ms - (before[k] ?? 0)) / secs / 10, 2)]).filter(([, x]) => x > 0).sort((x, y) => y[1] - x[1])), card = r(Object.entries(by).filter(([k]) => /llvmpipe/.test(k)).reduce((n, [, x]) => n + x, 0), 2)
    const number = (re) => r(Object.entries(page.count).filter(([k]) => re.test(k)).reduce((n, [, x]) => n + x, 0) / secs, 2)
    other?.kill(); if ((ALL_ASKS[v].away || ALL_ASKS[v].small) === page.focus) throw new Error('the window is still in front')
    console.log(`     ${v}: ${str({ by, seen, page })}`)
    return { values: { ...p, ...(seen && { frames_a_second: r(seen.frames / secs, 2), page_ms_a_frame: r(p.cpu_page * secs * 10 / Math.max(seen.frames, 1)), cpu_as_graphics_card: card, cpu_page_and_window_rest: r(p.cpu_page + p.cpu_window - card, 2) }), page_asks_frames_a_second: number(/^requestAnimationFrame/), page_timers_a_second: number(/^(setTimeout|interval)/), page_changes_a_second: number(/^change/), page_animations: page.animations.filter((x) => x.includes(' running')).length }, facts: { ...a.facts, by, seen, page } }
  } finally { await w.end() }
}
async function rest(v, name, secs = short ? 15 : 60) {
  const settle = short ? 15 : 60, w = await open(v, fresh('rest'), { plain: plain(v), ...OFF[v] }, 3000)
  try {
    const a = await w.until('done'); if (!plain(v)) sized(a); focus(w.pid); const early = await processor(w, settle - 5), p = await processor(w, secs), m = await memory(w), now = w.all(), mine = m.mine; writeFileSync(join(process.env.E2E_OUT, `${name}-memory.json`), JSON.stringify(kinds_of(mine), null, 1))
    const parts = [...mine.values()].filter(webkit), asked = parts.filter((p) => p.asked === w.pid || p.asked === every().get(w.pid)?.asked).length
    return { values: { ...p, cpu_first_minute: early.cpu, ...m.values }, facts: { ...a.facts, front: now.front, focus: now.focus ?? a.facts.focus, names: m.names, webkit: parts.map((p) => [p.role, p.pid, p.asked]), app_asked: every().get(w.pid)?.asked, asked, says: now.parts, agrees: mac ? Object.values(now.parts ?? {}).filter(Boolean).every((id) => mine.has(id)) : undefined } }
  } finally { await w.end() }
}
/// Another window comes in front, or that of Savrion goes to the taskbar. Linux only.
async function aside(small) {
  if (small) { spawnSync('xdotool', ['getactivewindow', 'windowminimize'], { timeout: 5000 }); return null }
  const other = spawn('display', ['-size', '240x160', '-geometry', '+1300+780', 'xc:gray'], { stdio: 'ignore' }); await sleep(1500)
  spawnSync('xdotool', ['search', '--onlyvisible', '--pid', String(other.pid), 'windowactivate'], { timeout: 5000 }); return other
}
/// The window of Savrion gets the focus, as when a user opened it. A test asks for one that leaves it alone.
function focus(pid) { if (!mac && !win) { const f = spawnSync('xdotool', ['search', '--all', '--onlyvisible', '--pid', String(pid), '--name', '(^| - )Savrion$', 'windowactivate'], { encoding: 'utf8', timeout: 5000 }); if (f.status !== 0) console.log('     The window didn’t get the focus: ' + (f.stderr || f.error?.message || 'xdotool found no window')) } }

/// In the page: takes what the canvas behind everything shows, gives it to the page as its own ground, and puts the canvas away.
const STILL = `() => { const look = () => { const c = document.querySelector('.behind'); if (!c || document.documentElement.dataset.glass === undefined) return setTimeout(look, 50)
  const url = c.toDataURL('image/png'), i = new Image(); i.src = url; i.decode().then(() => { document.body.style.setProperty('background', 'url(' + url + ') center / cover no-repeat', 'important'); c.style.setProperty('display', 'none', 'important'); document.documentElement.dataset.still = 'yes' }) }; look() }`
// ---------- A window that is driven, as the end-to-end tests do

/// In the page. A driver does one thing at a time, so what waits keeps its answer in `B.res`. `B.k` and `B.m`: the last key and the last click.
const TOOLS = `(() => { if (window.B) return 1; const b = window.B = { k: 0, m: 0, odd: 0, res: {} }, at = (e) => { const now = performance.now(), t = e.timeStamp; if (t > 0 && t <= now + 1 && now - t < 1000) return t; b.odd++; return now }
  addEventListener('keydown', (e) => { b.k = at(e) }, true); addEventListener('mousedown', (e) => { b.m = at(e) }, true)
  b.drawn = () => new Promise((r) => requestAnimationFrame(() => { const c = new MessageChannel(); c.port1.onmessage = () => r(performance.now()); c.port2.postMessage(0) }))
  b.when = async (f, ms = 20000) => { for (const s = performance.now(); ;) { const now = await b.drawn(); let v = false; try { v = f() } catch {} if (v) return now; if (performance.now() - s > ms) throw Error('waited too long: ' + f) } }
  b.seen = (w, ms = 30000) => new Promise((r, no) => { const has = () => [...document.querySelectorAll('.md, [data-chat] p')].some((e) => e.textContent.includes(w)); const stop = setTimeout(() => { o.disconnect(); no(Error('never seen: ' + w)) }, ms)
    const o = new MutationObserver((l) => { if (l.some((m) => m.target.textContent?.includes(w) || [...m.addedNodes].some((n) => n.textContent?.includes(w))) && has()) { clearTimeout(stop); o.disconnect(); b.drawn().then(r) } }); o.observe(document.body, { subtree: true, childList: true, characterData: true }) })
  b.go = (name, f) => { b.res[name] = null; f().then((v) => { b.res[name] = { v } }, (e) => { b.res[name] = { e: String(e) } }); return 1 }
  return 1 })()`
const FRESH = `(() => { const e = document.querySelector('.start textarea'); return !!e && document.activeElement === e && e.checkVisibility() && !e.value })()`
const got = async (t, name) => { const x = await t.until(`B.res[${str(name)}]`, name, 40_000); if (x.e) throw new Error(x.e); return x.v }
const go = (t, name, f) => t.run(`B.go(${str(name)}, () => ${f})`)
const done = (t) => t.events().filter((e) => e.type === 'turn.done').length
async function driven(v, body, name) {
  const before = new Set([...every().values()].filter(webkit).map((p) => p.pid)); let gives
  await withWindow(() => '', async (w) => {
    const t = helpers(w); t.at = { pid: w.pid, engine: join(w.bin, 'savrion-engine' + exe), before }
    try { await t.sized(); await t.run(TOOLS); await sleep(1500); gives = await body(t); gives.facts = { ...gives.facts, odd_times: await t.run('B.odd'), wrong: await t.main.wrong() } }
    catch (e) { for (const f of [() => w.shot(join(process.env.E2E_OUT, `${name}.png`)), async () => writeFileSync(join(process.env.E2E_OUT, `${name}.txt`), await t.text())]) try { await f() } catch { /* the words stay */ } throw e }
  }, { SAVRION_FAKE_SPEED: '1', ...(name.includes('-flat') && { WEBKIT_DISABLE_COMPOSITING_MODE: '1' }) }, ({ data }) => { if (existsSync(saved)) cpSync(saved, data, { recursive: true }); writeFileSync(join(data, 'agents.json'), str(own)) }, { programs: mac ? join(place(v), 'bare') : place(v), lost: (logs) => { for (const [f, from] of Object.entries(logs)) try { cpSync(from, join(process.env.E2E_OUT, `${name}.${f}`)) } catch { /* nothing */ } } })
  for (const s = Date.now(); Date.now() - s < 15_000 && [...every().values()].some((p) => webkit(p) && !before.has(p.pid)); await sleep(200));
  return gives
}
const pick = async (t) => {
  if (await t.run(`!!document.querySelector('[aria-label^="Model:"]')?.ariaLabel.includes('Bench one')`)) return
  for (let i = 0; ; i++) { await t.click('[aria-label^="Model:"]'); try { await t.click('.menu.models [role=option]', 'Bench one', 4000); break } catch (e) { if (i > 6) throw e; await t.key('Escape'); await sleep(800) } }
  await t.key('Escape'); await t.until(`!document.querySelector('.menu.models')`, 'the menu closes')
}
const inShop = async (t) => {
  await t.until(`!!document.querySelector('.start textarea') && !!document.querySelector('button[data-folder]')`, 'the start screen')
  if (await t.run(`document.querySelector('button[data-folder]').ariaLabel === 'Folder: shop'`)) return
  await t.click('button[data-folder]'); await t.click('.menu .mi', 'shop'); await t.until(`document.querySelector('button[data-folder]')?.ariaLabel === 'Folder: shop'`, 'the folder is chosen')
}
const newTask = async (t) => { await t.key('n', { ctrl: true }); await t.until(FRESH, 'an empty box'); await sleep(120); await inShop(t); await pick(t) }
const ask = async (t, words) => { const had = done(t); await t.say(words); return () => t.wait(() => done(t) > had, 'an answer to ' + words, 120_000) }
const chat = async (t, i, first) => { if (!first) await newTask(t); else { await inShop(t); await pick(t) } await (await ask(t, `bench seed ${i}`))(); await sleep(200) }
/// The box of this screen gets letters, each some time after the other. On a Mac real keys of the window, if it takes them.
const typing = async (t, count, facts) => {
  const at = `[...document.querySelectorAll('textarea')].find((e) => e.checkVisibility())`, took = []
  await t.run(`(${at}.focus(), 1)`); await sleep(500)
  const wait = () => go(t, 'typed', `(() => { const e = document.activeElement, n = e.value.length; return B.when(() => e.value.length > n, 4000) })()`)
  if (mac && keys === null) { await wait(); await t.main.press('x'); try { await got(t, 'typed'); keys = 'a key of the window' } catch { keys = 'text put in by a script' } }
  for (let i = 0; i < count; i++) {
    await wait(); await sleep(150 + Math.random() * 100)
    if (!mac) await t.key('x'); else if (keys.startsWith('a key')) await t.main.press('x'); else await t.run(`(B.k = performance.now(), document.execCommand('insertText', false, 'x'), 1)`)
    took.push(await got(t, 'typed') - await t.run('B.k'))
  }
  facts.keys = keys ?? 'a key of the driver'; await t.run(`(${at}.select(), document.execCommand('delete'), 1)`); await sleep(300); return took
}
let keys = null, longChat = '', size = ''

async function use(v, name) {
  return driven(v, async (t) => {
    const facts = {}, times = short ? 3 : 8, count = short ? 10 : 40; await sleep(2500)
    await go(t, 'frames', `(async () => { const a = performance.now(); for (let i = 0; i < 60; i++) await B.drawn(); return 60000 / (performance.now() - a) })()`); const frames = await got(t, 'frames')
    await inShop(t); await pick(t); const empty = await typing(t, count, facts)
    // The sidebar shows only the newest chats of a folder, so the short one is looked for again after new ones came.
    const one = () => t.until(`[...document.querySelectorAll('.nav.task')].map((e) => e.dataset.key).find((k) => k !== ${str(longChat)})`, 'a short chat'); let small = await one()
    const press = async (key, f) => {
      const at = await t.run(`(() => { const e = document.querySelector('.nav.task[data-key=' + JSON.stringify(${str(key)}) + ']'), r = (e.scrollIntoView({ block: 'nearest' }), e.getBoundingClientRect()); return [r.x + 40, r.y + r.height / 2] })()`)
      await go(t, 'open', `B.when(() => ${f})`); await sleep(30); await t.main.mouse(...at); const took = await got(t, 'open') - await t.run('B.m'); await sleep(900); return took
    }
    const inSmall = () => `document.querySelector('.nav.task.on')?.dataset.key === ${str(small)} && !!document.querySelector('[data-chat] .md')`
    const newChat = [], word = [], agent = [], shown = [], begun = []
    for (let i = 0; i < times; i++) {
      small = await one(); await press(small, inSmall()); await go(t, 'fresh', `B.when(() => ${FRESH})`); await sleep(30); await t.key('n', { ctrl: true }); newChat.push(await got(t, 'fresh') - await t.run('B.k')); await sleep(700); await inShop(t); await pick(t); await sleep(300)
      await t.say('bench hi', { send: false }); await sleep(400); const was = text(log).length, had = done(t)
      await go(t, 'seen', `B.seen('LEDGERMARK')`); await sleep(50); await t.key('Enter'); const at = await got(t, 'seen'), k = await t.run('B.k'), origin = await t.run('performance.timeOrigin')
      const lines = text(log).slice(was).trim().split('\n').map((l) => l.split(' ')), had_it = +lines.find((l) => l[2] === 'prompt')[0], s = lines.find((l) => l[2] === 'start')
      word.push(at - k); agent.push(had_it - origin - k); shown.push(at + origin - had_it); if (s) begun.push(+s[0] - origin - k); await t.wait(() => done(t) > had, 'the turn ends'); await sleep(400)
    }
    const end = `[...document.querySelectorAll('.md')].some((e) => { if (!e.textContent.includes('LONGTHREAD-END')) return false; const r = e.getBoundingClientRect(); return r.bottom > 0 && r.top < innerHeight && e.checkVisibility() })`
    // The long chat is one of the older ones by now, and those are folded.
    if (!await t.run(`!!document.querySelector('.nav.task[data-key=' + JSON.stringify(${str(longChat)}) + ']')`)) { await t.click('.nav.older'); await t.until(`!!document.querySelector('.nav.task[data-key=' + JSON.stringify(${str(longChat)}) + ']')`, 'the long chat in the sidebar'); await sleep(500) }
    small = await one(); const long = [], back = []; for (let i = 0; i < (short ? 2 : 6); i++) { back.push(await press(small, `!(${end}) && ${inSmall()}`)); long.push(await press(longChat, end)) }
    const inLong = await typing(t, count, facts); facts.elements = await t.run(`document.querySelectorAll('[data-chat] *').length`)
    await go(t, 'gaps', `(async () => { const c = document.querySelector('[data-chat]'), g = []; let last = await B.drawn(); for (let i = 0; i < 40; i++) { c.scrollTop -= 240; const now = await B.drawn(); g.push(now - last); last = now } return g })()`); const gaps = await got(t, 'gaps')
    const box = await t.run('[innerWidth, innerHeight]')
    return { values: { frames_a_second: r(frames), new_chat_ms: r(med(newChat)), first_word_ms: r(med(word)), first_word_until_agent_ms: r(med(agent)), ...(begun.length && { first_word_agent_begun_ms: r(med(begun)) }), first_word_agent_to_screen_ms: r(med(shown)), typing_empty_ms: r(med(empty)), typing_empty_p95_ms: r(p95(empty)), typing_long_ms: r(med(inLong)), typing_long_p95_ms: r(p95(inLong)), long_chat_open_ms: r(med(long)), short_chat_open_ms: r(med(back)), scroll_worst_frame_ms: r(Math.max(...gaps)), scroll_slow_frames_of_40: gaps.filter((g) => g > 33).length }, facts: { ...facts, box }, raw: { newChat, word, empty, inLong, long, back, gaps } }
  }, name)
}
/// In the page: every moment after Enter, by the clock of the page. Tauri keeps who hears its messages in a list, so each message is seen as it
/// comes in, before Savrion reads it. A word can be in the page and still be see-through: `readable` is when it's more than half there.
const WATCH = `(() => { const w = window.W ??= { on: false }; w.all = []; w.frames = []; w.at = {}; w.on = true; if (w.begun) return 1; w.begun = true
  const now = () => performance.now(), put = (what, more = '') => { if (w.on) w.all.push([now(), what, more]) }, mark = (k) => { if (w.on) w.at[k] ??= now() }
  const said = (m) => { try { const x = m && typeof m === 'object' && 'message' in m ? m.message : m; return x instanceof ArrayBuffer ? new TextDecoder().decode(x) : typeof x === 'string' ? x : JSON.stringify(x) ?? '' } catch { return '' } }
  const all = window.__TAURI_INTERNALS__.callbacks, get = Map.prototype.get
  all.get = (id) => { const f = get.call(all, id); return f && ((m) => { const s = said(m); put('in', s.length + ' ' + s.slice(0, 110)); if (s.includes('LEDGERMARK')) mark('in_window'); return f(m) }) }
  const ask = window.fetch; window.fetch = (u, o) => { put('out', String(u?.url ?? u).slice(0, 80) + ' ' + (typeof o?.body === 'string' ? o.body.slice(0, 110) : '')); return ask(u, o) }
  addEventListener('keydown', (e) => { if (e.key === 'Enter') w.at = { enter: now() } }, true)
  const word = () => [...document.querySelectorAll('.md, [data-chat] p')].find((e) => e.textContent.includes('LEDGERMARK'))
  new MutationObserver(() => { if (!w.on || !w.at.enter) return; if (document.querySelector('.title h1')) mark('chat_open'); if (document.querySelector('[data-chat]')) mark('chat_list'); if (word()) mark('in_page') }).observe(document.body, { subtree: true, childList: true, characterData: true })
  const frame = () => { requestAnimationFrame(frame); if (!w.on || !w.at.enter) return; w.frames.push(now()); const e = word(); if (!e) return; let seen = 1; for (let x = e; x; x = x.parentElement) seen *= +getComputedStyle(x).opacity
    const c = new MessageChannel(); c.port1.onmessage = () => { mark('drawn'); if (seen > .5) mark('readable') }; c.port2.postMessage(0) }
  requestAnimationFrame(frame); return 1 })()`
const word = (v, name) => driven(v, async (t) => {
  await sleep(2500); await inShop(t); await pick(t); const ways = { full: [], off: [] }, raw = [], values = {}
  for (let i = 0; i < (short ? 4 : 14); i++) {
    const way = i % 2 ? 'off' : 'full'; await t.run(`(document.documentElement.dataset.motion = ${str(way)}, [...document.querySelectorAll('.nav.task')].find((e) => e.dataset.key !== ${str(longChat)}).click(), 1)`); await sleep(900)
    await newTask(t); await sleep(300); await t.say('bench hi', { send: false }); await sleep(500); const was = text(log).length, had = done(t); await t.run(WATCH); await t.key('Enter')
    await t.until('W.at.readable > 0', 'the first word', 30_000); await t.wait(() => done(t) > had && /said hi/.test(text(log).slice(was)), 'the turn ends'); await sleep(400)
    const x = await t.run('(W.on = false, { at: W.at, all: W.all, frames: W.frames, origin: performance.timeOrigin })'), e = x.at.enter, lines = text(log).slice(was).trim().split('\n').map((l) => l.split(' ')), of = (k) => +(lines.find((l) => l[2] === k)?.[0] ?? NaN) - x.origin - e
    const f = [e, ...x.frames.filter((n) => n > e && n < x.at.readable + 5)], one = { agent_has_it: of('prompt'), agent_answered: of('said') }; for (const k of ['in_window', 'chat_open', 'chat_list', 'in_page', 'drawn', 'readable']) one[k] = x.at[k] - e
    one.longest_wait_between_frames = Math.max(...f.slice(1).map((n, j) => n - f[j])); one.frames = f.length - 1
    // The first one in a window reads files that are there afterwards.
    if (i > 1) ways[way].push(one); if (i < 4) raw.push({ way, one, at: x.at, all: x.all.filter((l) => l[0] > e - 50 && l[0] < x.at.readable + 50).map(([n, ...l]) => [r(n - e), ...l]), frames: f.map((n) => r(n - e)) })
  }
  for (const [way, l] of Object.entries(ways)) for (const k of Object.keys(l[0])) values[`${way}: ${k}`] = r(med(l.map((o) => o[k]).filter(Number.isFinite)))
  return { values, facts: {}, raw }
}, name)
const looks = (v, name) => driven(v, async (t) => {
  if (v.endsWith('-still')) { await t.run(`(${STILL})()`); await t.until(`document.documentElement.dataset.still === 'yes'`, 'the finished image') }
  const shot = async (what) => { await sleep(1200); await t.main.shot(join(process.env.E2E_OUT, `${what}-${v}.png`)) }, values = {}
  // A movement: the frames in the first 600 ms after it began, and the longest wait between two.
  const moves = async (what, f) => { await go(t, 'moves', `new Promise((r) => { const l = [], a = performance.now(), n = () => { const x = performance.now(); l.push(x); x - a < 700 ? requestAnimationFrame(n) : r({ l, a }) }; requestAnimationFrame(n) })`); await f(); const { l } = await got(t, 'moves'); values[`${what}_frames`] = l.length; values[`${what}_longest_ms`] = r(Math.max(...l.slice(1).map((x, i) => x - l[i]))) }
  await sleep(2500); await inShop(t); await pick(t); await shot('1-start')
  await moves('menu', () => t.click('[aria-label^="Model:"]')); await shot('2-menu'); await t.key('Escape'); await sleep(500)
  await moves('chat', () => t.run(`(document.querySelector('.nav.task[data-key=' + JSON.stringify(${str(longChat)}) + ']').click(), 1)`)); await shot('3-chat')
  await t.run(`(document.querySelector('[data-chat]').scrollTop -= 1500, 1)`); await shot('4-further-up')
  await moves('settings', () => t.click('.side-b .nav', 'Settings')); await t.until(`!!document.querySelector('.set-page')`, 'the settings'); await shot('5-settings')
  await t.run(`(document.documentElement.dataset.theme = 'light', 1)`); await shot('6-settings-light')
  return { values, facts: {} }
}, name)
const writes = (many) => (v, name) => driven(v, async (t) => {
  const secs = short ? 10 : 30, facts = {}; await inShop(t); await pick(t); let first
  for (let i = 0; i < many; i++) { if (i) await newTask(t); await ask(t, `bench stream ${secs + 45 + many * 12}`); await t.until(`!!document.querySelector('.title h1') && !document.querySelector('.start textarea')`, 'the chat'); await sleep(900); first ??= await t.task() }
  if (many > 1) await t.run(`(document.querySelector('.nav.task[data-key=' + JSON.stringify(${str(first)}) + ']').click(), 1)`)
  await sleep(4000); const p = await processor(t.at, secs), m = await memory(t.at), keys = await typing(t, short ? 8 : 30, facts)
  facts.still_writes = m.values.agents; facts.names = m.names
  return { values: { ...p, ...m.values, typing_ms: r(med(keys)), typing_p95_ms: r(p95(keys)) }, facts, raw: { keys } }
}, name)
const many = (v, name) => driven(v, async (t) => {
  const lot = short ? 3 : 15, wait = short ? 5000 : 45_000, values = {}; let i = 5, first = true; await sleep(short ? 3000 : 20_000); let last = await memory(t.at); values.mb_at_5 = last.values.mb
  for (const l of [1, 2]) { for (let k = 0; k < lot; k++) { await chat(t, i++, first); first = false } await sleep(wait); const m = await memory(t.at), role = (x) => m.values[x] - last.values[x]; values[`mb_after_lot_${l}`] = m.values.mb; values[`per_chat_lot_${l}_mb`] = r(role('mb') / lot, 2); values[`per_chat_lot_${l}_page_mb`] = r(role('mb_page') / lot, 2); last = m }
  return { values, facts: { names: last.names, elements: await t.run(`document.querySelectorAll('*').length`) } }
}, name)

// ---------- In turns

const rows = []; function note(row) { rows.push({ ...row, at: new Date().toISOString() }); writeFileSync(join(out, `${what}.json`), str(rows)); console.log(str({ ...row, raw: undefined })) }
async function make() {
  console.log('--- the chats that every window begins with'); await driven('old', async (t) => {
    await t.folder(folder, 'shop'); await pick(t); await (await ask(t, `bench long ${short ? 300 : 1000}`))(); await sleep(1000); longChat = await t.task(); size = (await t.run('[innerWidth, innerHeight]')).join('x')
    for (let i = 0; i < 5; i++) await chat(t, i); await sleep(1500)
    cpSync(t.data, saved, { recursive: true, filter: (f) => { const s = lstatSync(f); return (s.isDirectory() || s.isFile()) && !/\/data\/(webview|browser)(\/|$)|engine\.address|\.lock$/.test(f.replaceAll('\\', '/')) } }); return { facts: {} }
  }, 'make')
}
/// What can be switched off from outside, by the name of its window.
const OFF = {
  'new-nosky': { css: '.sky { display: none !important }' }, // The planet of the start screen.
  'new-noside': { css: '.horizon { display: none !important }' }, // The one in the sidebar.
  'new-noglass': { css: '.behind { display: none !important } * { will-change: auto !important; isolation: auto !important }' }, // The picture behind the window, and what lies on it as a layer.
  'new-nomask': { css: '*, *::before, *::after { mask: none !important; -webkit-mask: none !important; backdrop-filter: none !important; filter: none !important }' },
  'new-nocaret': { css: 'textarea, input { caret-color: transparent !important }' },
  'new-quiet': { quiet: true }, // The other screens aren't read ahead.
  'new-alloff': { quiet: true, css: '.sky, .horizon, .behind { display: none !important } *, *::before, *::after { mask: none !important; -webkit-mask: none !important; filter: none !important; backdrop-filter: none !important; will-change: auto !important; isolation: auto !important; animation: none !important; transition: none !important } textarea, input { caret-color: transparent !important }' },
}
const ASKS = { box: {}, 'box-blur': { blur: true }, new: {}, 'new-blur': { blur: true }, 'new-nosky': OFF['new-nosky'], 'new-noglass': OFF['new-noglass'] }
/// The box as a layer of its own; what lies behind the page as layers of their own; and both.
const BOX = '.start textarea { will-change: transform }', BEHIND = '.start > .sky, .behind, .horizon { will-change: transform !important }'
/// The picture behind the window: without it, with it but nothing on it as a layer of its own, and as one finished image that the page has as
/// its ground (STILL). -away: another window is in front. -small: put away in the taskbar.
const BEHINDS = { new: {}, 'new-nopicture': { css: '.behind { display: none !important }' }, 'new-nolayers': { css: '*, *::before, *::after { will-change: auto !important }' }, 'new-still': { still: true }, 'new-stillflat': { still: true, css: '*, *::before, *::after { will-change: auto !important }' }, 'new-blur': { blur: true }, 'new-away': { away: true }, 'new-small': { small: true } }
const LAYERS = { new: {}, 'new-box': { css: BOX }, 'new-behind': { css: BEHIND }, 'new-both': { css: BOX + BEHIND } }, ALL_ASKS = { ...ASKS, ...LAYERS, ...BEHINDS }
/// Opening again as in `start`, with the microphone switched off from outside too. Linux only.
const MIC = ['old', 'new', 'old-late', 'new-late', 'old-bare', 'new-bare']
const OURS = ['new', ...Object.keys(OFF)]
const PARTS = { start: (v) => starts(v, false), cold: (v) => starts(v, true), rest, zero: (v, name) => rest(v, name, 20), ours: (v, name) => rest(v, name, 20), asks, layers: asks, behind: asks, still: looks, mic: (v) => starts(v, false), send: (v) => starts(v, false, true), use, word, 'word-flat': word, looks, one: writes(1), five: writes(5), 'five-flat': writes(5), many }
const ZERO = ['empty', 'box', 'old', 'new', ...(mac || win ? [] : ['empty-flat', 'new-flat'])]
/// METER_VERSIONS: more than two versions, each a folder in the programs (halves.sh). The first is what the others are compared with.
const MORE = process.env.METER_VERSIONS?.split(',')
const SETS = { asks: Object.keys(ASKS), layers: Object.keys(LAYERS), behind: Object.keys(BEHINDS), still: ['new', 'new-still'], mic: MIC, looks: ['new', 'new-flat'], ...(MORE && { [what]: MORE }) }
const order = (i) => SETS[what] ? (i % 2 ? [...SETS[what]].reverse() : SETS[what]) : what === 'ours' ? (short ? OURS : (i % 2 ? [...OURS].reverse() : OURS)) : what === 'zero' ? (short ? ZERO : i % 2 ? [...ZERO].reverse() : ZERO) : (short ? ['old', 'new'] : i % 2 ? ['new', 'old', 'old', 'new'] : ['old', 'new', 'new', 'old'])
let failed = 0; console.log(`load at the start: ${loadavg().map((x) => r(x, 2))}`)
await make()
all: for (let i = 0; i < +rounds; i++) for (const [k, v] of order(i).entries()) {
  const name = `${what}-${i + 1}-${k + 1}-${v}`, from = Date.now()
  try { note({ part: what, v, round: i + 1, turn: k + 1, ...await PARTS[what](v, name), took_s: r((Date.now() - from) / 1000) }) }
  catch (e) { failed++; console.log(`FAILED ${name}: ${e.stack}`); note({ part: 'failed', v, name, why: e.message }); if (failed > 3 && failed > rows.length / 2) break all }
}
// The difference of the medians, and between which two numbers it lies in 95 of 100 draws from the same windows. With few windows that is rough.
let seed = 7; const chance = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648 }, draw = (l) => l.map(() => l[Math.floor(chance() * l.length)])
const of = (v, k) => rows.filter((x) => x.part === what && x.v === v).map((x) => x.values[k]).filter(Number.isFinite), kinds = [...new Set(rows.filter((x) => x.part === what).flatMap((x) => Object.keys(x.values)))]
const say = (l) => (l.length ? `${r(med(l), 2)} (${Math.min(...l)} to ${Math.max(...l)}, ${l.length})` : '-')
const between = (k, x, y) => {
  const a = of(x, k), b = of(y, k); if (!a.length || !b.length) return '-'
  const d = [...Array(2000)].map(() => med(draw(b)) - med(draw(a))).sort((p, q) => p - q); return `${r(med(b) - med(a), 2)} (${r(d[50], 2)} to ${r(d[1949], 2)})`
}
// The size of the windows is a must for the zero line.
const cols = SETS[what] ? SETS[what] : what === 'ours' ? OURS : what === 'zero' ? ZERO : ['old', 'new'], pairs = MORE ? MORE.slice(1).map((v) => [MORE[0], v]) : what === 'asks' ? [['new', 'new-blur'], ['box', 'new'], ['box', 'box-blur'], ['new', 'new-nosky'], ['new', 'new-noglass']] : what === 'layers' ? [['new', 'new-box'], ['new', 'new-behind'], ['new', 'new-both']] : what === 'mic' ? [['old', 'new'], ['new', 'new-late'], ['old-late', 'new-late'], ['new', 'new-bare'], ['old-bare', 'new-bare']] : what === 'behind' ? Object.keys(BEHINDS).slice(1).map((v) => ['new', v]) : what === 'still' ? [['new', 'new-still']] : what === 'looks' ? [['new', 'new-flat']] : what === 'ours' ? Object.keys(OFF).map((v) => ['new', v]) : what === 'zero' ? [['empty', 'new'], ['empty', 'old'], ['box', 'new'], ...(mac || win ? [] : [['empty-flat', 'new-flat']])] : [['old', 'new']]
if (what === 'zero') console.log('sizes: ' + [...new Set(rows.filter((x) => x.facts?.wide).map((x) => `${x.v} ${x.facts.wide}x${x.facts.high} focus ${x.facts.focus}`))].join(', '))
const lines = kinds.map((k) => `| ${[k, ...cols.map((v) => say(of(v, k))), ...pairs.map((p) => between(k, ...p))].join(' | ')} |`)
const table = [`## ${process.env.METER_SYSTEM}: ${what}${short ? ', short trial' : ''}`, '', process.env.METER_PAIR, '', 'Median of the windows (lowest to highest, how many). Last: the difference, and where it lies in 95 of 100 draws.', '', `| ${['', ...cols, ...pairs.map(([a, b]) => `${b} minus ${a}`)].join(' | ')} |`, `|${' --- |'.repeat(1 + cols.length + pairs.length)}`, ...lines, '', failed ? `**${failed} turns failed.**` : 'No turn failed.', ''].join('\n')
writeFileSync(join(out, `${what}.md`), table); console.log(table); if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, table + '\n')
rmSync(top, { recursive: true, force: true }); process.exit(failed || !of(MORE?.at(-1) ?? 'new', kinds[0]).length ? 1 : 0)
