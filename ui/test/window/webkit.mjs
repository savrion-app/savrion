// The page of the real window on Linux and Mac, with the same handles as `cdp` in kit.mjs. Only on a machine of GitHub.
// Linux: WebKitWebDriver, the official way to drive WebKitGTK. Tauri lets it in when TAURI_WEBVIEW_AUTOMATION is set, so this is
// the program as it is, with real keys and a real mouse.
// Mac: WKWebView has nothing like it. mac-drive.m is loaded into our own unsigned copy of the program and passes scripts on, so the
// program is as it is there too. Clicks and keys are events that the page gets, not of the system.
import { spawn, spawnSync } from 'node:child_process'
import { closeSync, existsSync, openSync, rmSync, writeFileSync } from 'node:fs'
import { connect, createServer } from 'node:net'
import { join } from 'node:path'

const sleep = (ms) => new Promise((r) => setTimeout(r, ms)), str = JSON.stringify
const ELEMENT = 'element-6066-11e4-a52e-4f735466cecf'
/// A key as WebDriver writes it.
const NAMED = { Enter: '\uE006', Escape: '\uE00C', Tab: '\uE004', Backspace: '\uE003', PageUp: '\uE00E', PageDown: '\uE00F', End: '\uE010', Home: '\uE011', ArrowLeft: '\uE012', ArrowUp: '\uE013', ArrowRight: '\uE014', ArrowDown: '\uE015' }

/// What gives the value of `f` as text. A part of the page counts as yes: it can't leave the page.
export const code = (f, args) => `const v = await (${typeof f === 'string' ? `\n${f}\n` : `(${f})(${args.map(str).join(',')})`}); return JSON.stringify(v instanceof Node ? true : v === undefined ? null : v)`
/// Keeps what goes wrong in the page. Not a fault: WebKit says this when a box changes its size twice in one drawing.
const LISTEN = `(() => { if (window.__wrong) return; window.__wrong = []; const put = (e) => { const t = String(e?.stack || e?.message || e); if (!/ResizeObserver loop/.test(t)) window.__wrong.push(t) }; addEventListener('error', (e) => put(e.error ?? e.message)); addEventListener('unhandledrejection', (e) => put(e.reason)) })()`

/// `tell(words, code)` runs `code` in the page, or in the frame whose address has `words`, and gives the text it returns.
export function pageOf({ tell, shot, mouse, right, key, close, front }) {
  const said = async (words, f, args) => JSON.parse((await tell(words, code(f, args))) ?? 'null'), run = (f, ...args) => said(null, f, args)
  const until = async (f, what, ms = 15_000) => { for (const t = Date.now(); ; await sleep(60)) { const v = await run(f); if (v) return v; if (Date.now() - t > ms) throw new Error(`Waited too long for: ${what}`) } }
  return {
    run, until, mouse, right, key, shot, close, front,
    frame: async (words, f, ...args) => { for (const t = Date.now(); ; await sleep(150)) try { return await said(words, f, args) } catch (e) { if (!/no frame/.test(e.message) || Date.now() - t > 4000) throw e } },
    type: (text) => run((t) => document.execCommand('insertText', false, t), text),
    wrong: async () => (await run('window.__wrong')) ?? [], listen: () => run(LISTEN),
  }
}

// ---------- Linux

async function ask(at, method, path, body) {
  const r = await fetch(at + path, { method, signal: AbortSignal.timeout(45_000), ...(body && { body: str(body), headers: { 'content-type': 'application/json' } }) }), { value } = await r.json()
  if (!r.ok) throw new Error(`${value?.error}: ${value?.message}`)
  return value
}
/// One session of WebKitWebDriver at this address.
export async function driven(at, program) {
  const s = await ask(at, 'POST', '/session', { capabilities: { alwaysMatch: { 'webkitgtk:browserOptions': { binary: program, args: ['--fake'] } } } }), to = (method, path, body) => ask(at, method, `/session/${s.sessionId}${path}`, body)
  await to('POST', '/timeouts', { script: 30_000 })
  // Going into a frame is a state of the session, so one thing at a time.
  let last = Promise.resolve()
  const alone = (f) => { const p = last.then(f); last = p.catch(() => {}); return p }
  const evaluate = async (body) => {
    const r = await to('POST', '/execute/async', { script: `const done = arguments[arguments.length - 1]; (async () => { ${body} })().then((v) => done({ v }), (e) => done({ e: String(e?.stack ? e + '\\n' + e.stack : e) }))`, args: [] })
    if (r?.e) throw new Error(r.e)
    return r?.v
  }
  const act = (type, id, actions, more = {}) => alone(() => to('POST', '/actions', { actions: [{ type, id, ...more, actions }] }))
  return pageOf({
    tell: (words, body) => alone(async () => {
      if (words === null) return evaluate(body)
      const found = await to('POST', '/execute/sync', { script: `return [...document.querySelectorAll('iframe')].reverse().find((f) => (f.hasAttribute('srcdoc') ? 'about:srcdoc' : f.src).includes(arguments[0])) ?? null`, args: [words] })
      if (!found?.[ELEMENT]) throw new Error(`no frame at ${words}`)
      await to('POST', '/frame', { id: found })
      try { return await evaluate(body) } finally { await to('POST', '/frame', { id: null }) }
    }),
    shot: async (file) => writeFileSync(file, Buffer.from(await alone(() => to('GET', '/screenshot')), 'base64')),
    /// The right button. On Linux a real one, so WebKit opens its own menu where the page lets it.
    right: (x, y) => act('pointer', 'mouse', [{ type: 'pointerMove', duration: 0, x: Math.round(x), y: Math.round(y), origin: 'viewport' }, { type: 'pointerDown', button: 2 }, { type: 'pointerUp', button: 2 }], { parameters: { pointerType: 'mouse' } }),
    mouse: (x, y, type = 'click') => act('pointer', 'mouse', [{ type: 'pointerMove', duration: 0, x: Math.round(x), y: Math.round(y), origin: 'viewport' }, ...(type === 'click' ? [{ type: 'pointerDown', button: 0 }, { type: 'pointerUp', button: 0 }] : [])], { parameters: { pointerType: 'mouse' } }),
    key: (key, m = {}) => { const held = [m.ctrl && '\uE009', m.shift && '\uE008', m.alt && '\uE00A'].filter(Boolean), k = NAMED[key] ?? key; return act('key', 'keys', [...held.map((value) => ({ type: 'keyDown', value })), { type: 'keyDown', value: k }, { type: 'keyUp', value: k }, ...held.reverse().map((value) => ({ type: 'keyUp', value }))]) },
    close: () => { void to('DELETE', '').catch(() => {}) },
  })
}
const freePort = () => new Promise((r) => { const s = createServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => r(port)) }) })
async function onLinux({ program, pids, said, env }) {
  const port = await freePort(), at = `http://127.0.0.1:${port}`, fd = openSync(said, 'a')
  const driver = spawn('WebKitWebDriver', [`--port=${port}`, '--host=127.0.0.1'], { stdio: ['ignore', fd, fd], env: { ...env, TAURI_WEBVIEW_AUTOMATION: 'true' } }); closeSync(fd)
  let gone = null; driver.once('error', (e) => { gone = e })
  for (const t = Date.now(); ; await sleep(100)) { if (gone) throw new Error(`WebKitWebDriver didn't start: ${gone.message}`); try { if ((await ask(at, 'GET', '/status')).ready) break } catch { /* not yet */ } if (Date.now() - t > 20_000) throw new Error('WebKitWebDriver gave no answer') }
  const page = await driven(at, program), [pid] = pids(); if (!pid) throw new Error('the window has no process')
  // The test asks for a window that leaves the focus alone. A user has it, and WebKit gives some events only then.
  const front = spawnSync('xdotool', ['search', '--all', '--onlyvisible', '--pid', String(pid), '--name', '^Savrion$', 'windowactivate'], { encoding: 'utf8', timeout: 5000 })
  if (front.status !== 0) console.log(`     The window didn't get the focus: ${front.error?.message ?? (front.stderr.trim() || 'xdotool found no window')}`)
  return { child: driver, pid, page }
}

// ---------- Mac

/// A click or a key as the page gets it: every event that a hand gives, in that order.
const PRESS = (x, y, only) => {
  const e = document.elementFromPoint(x, y); if (!e) throw new Error(`nothing at ${x}, ${y}`)
  const at = { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, view: window, button: 0, detail: 1 }, send = (C, type, more) => e.dispatchEvent(new C(type, { ...at, ...more })), pen = { pointerId: 1, pointerType: 'mouse', isPrimary: true }
  send(PointerEvent, 'pointerover', pen); send(MouseEvent, 'mouseover'); send(PointerEvent, 'pointermove', pen); send(MouseEvent, 'mousemove')
  if (only) return
  send(PointerEvent, 'pointerdown', { ...pen, buttons: 1 }); if (send(MouseEvent, 'mousedown', { buttons: 1 })) e.closest('input, textarea, select, [tabindex], [contenteditable]')?.focus()
  send(PointerEvent, 'pointerup', pen); send(MouseEvent, 'mouseup'); if (e.click) e.click(); else send(MouseEvent, 'click')
}
/// The right button, as the page hears it. An event that is made up opens no menu of WebKit itself. Gives whether that one would come.
const RIGHT = (x, y) => document.elementFromPoint(x, y).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, view: window, button: 2 }))
/// What is ⌘ on a Mac is Ctrl elsewhere, and the tests say Ctrl.
const STRIKE = (key, m) => {
  const e = document.activeElement ?? document.body, k = { key, code: key.length === 1 ? (/\d/.test(key) ? 'Digit' + key : 'Key' + key.toUpperCase()) : key, keyCode: { Enter: 13, Escape: 27, Tab: 9, Backspace: 8, End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40 }[key] ?? key.toUpperCase().charCodeAt(0), metaKey: !!m.ctrl, shiftKey: !!m.shift, altKey: !!m.alt, bubbles: true, cancelable: true, composed: true }
  // A real Enter in a field also sends its form, by the button of it. One that is made up doesn't, so that is done here.
  if (e.dispatchEvent(new KeyboardEvent('keydown', k)) && key === 'Enter' && e.tagName === 'INPUT' && e.form) { const b = [...e.form.elements].find((x) => x.type === 'submit'); if (b) b.click(); else e.form.requestSubmit() }
  e.dispatchEvent(new KeyboardEvent('keyup', k))
}
/// Puts text in a box. A Mac makes other quotes, dashes and dots of what is typed there. A test that says exactly what an agent gets has
/// to put those in as they are, without that.
const PUT = (t) => {
  const e = document.activeElement
  if (!/["']|--|\.\.\./.test(t) || !['INPUT', 'TEXTAREA'].includes(e?.tagName)) return document.execCommand('insertText', false, t)
  e.setRangeText(t, e.selectionStart, e.selectionEnd, 'end'); e.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: t }))
}
/// Talks to mac-drive.m: a line of JSON for each question and each answer.
export function passed(socket) {
  let n = 0, rest = '', over = null; const wait = new Map(), all = (e) => { over = e; for (const w of wait.values()) w.no(e); wait.clear() }
  socket.setEncoding('utf8'); socket.on('error', all); socket.on('close', () => all(new Error('the window closed')))
  socket.on('data', (d) => { const lines = (rest + d).split('\n'); rest = lines.pop(); for (const l of lines) { const m = JSON.parse(l), w = wait.get(m.id); wait.delete(m.id); if (m.wrong) w?.no(new Error(m.wrong)); else w?.ok(m.value) } })
  const tell = (m) => new Promise((ok, no) => { if (over) return no(over); const id = ++n, t = setTimeout(() => { wait.delete(id); no(new Error(`No answer to ${str(m).slice(0, 120)}`)) }, 30_000); wait.set(id, { ok: (v) => { clearTimeout(t); ok(v) }, no: (e) => { clearTimeout(t); no(e) } }); socket.write(str({ id, ...m }) + '\n') })
  const page = pageOf({ tell: (words, body) => tell({ do: 'run', code: body, ...(words !== null && { frame: words }) }), shot: (file) => tell({ do: 'shot', file }), front: () => tell({ do: 'front' }), mouse: (x, y, type = 'click') => page.run(PRESS, x, y, type !== 'click'), right: (x, y) => page.run(RIGHT, x, y), key: (key, m = {}) => page.run(STRIKE, key, m), close: () => socket.end() })
  page.type = (text) => page.run(PUT, text)
  return page
}
async function onMac({ program, top, said, env }) {
  const way = join(top, 'drive'), drive = process.env.SAVRION_DRIVE_LIBRARY; if (!drive || !existsSync(drive)) throw new Error('SAVRION_DRIVE_LIBRARY names no library. See ui/test/window/mac-drive.m')
  rmSync(way, { force: true }); const fd = openSync(said, 'a')
  const child = spawn(program, ['--fake'], { stdio: ['ignore', fd, fd], env: { ...env, DYLD_INSERT_LIBRARIES: drive, SAVRION_DRIVE: way } }); closeSync(fd)
  let gone = null; child.once('error', (e) => { gone = e.message }); child.once('exit', (c, s) => { gone = `ended with ${c ?? s}` })
  for (const t = Date.now(); ; await sleep(100)) {
    if (gone) throw new Error(`the window ${gone}`)
    const socket = await new Promise((r) => { const s = connect(way); s.once('connect', () => { s.removeAllListeners('error'); r(s) }); s.once('error', () => r(null)) })
    if (socket) return { child, pid: child.pid, page: passed(socket) }
    if (Date.now() - t > 40_000) throw new Error('the window made no page')
  }
}

/// Starts `program` and gives its page. `pids()` finds the window itself, which on Linux isn't the program that is started here.
export async function openWebkit(how) {
  const got = await (process.platform === 'darwin' ? onMac(how) : onLinux(how))
  // The first page can still be on its way, and then it takes the listener along.
  await got.page.until(`document.readyState === 'complete' && !!document.querySelector('#root')`, 'the page', 40_000); await got.page.listen()
  if (got.page.front) { const how = await got.page.front(); if (how !== 'real') console.log(`     The Mac gave the window no focus, so the test told the page that it has it (${how})`) }
  return got
}
/// The copy of a test in `bin`.
export async function startWebkit(how) {
  const got = await openWebkit({ ...how, program: join(how.bin, 'savrion'), pids: () => idsOf(how.bin, 'savrion') }), { child } = got, kill = child.kill.bind(child)
  child.kill = () => { kill('SIGKILL'); return endOf(how.bin, ['savrion']) }
  return got
}
/// The ids of this program of this test, by the whole path in its own temporary folder. One that ended but wasn't asked for its
/// result has no path any more, so it doesn't count.
export function idsOf(bin, name) {
  const path = join(bin, name).replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), found = spawnSync('pgrep', ['-f', `^${path}( |$)`], { encoding: 'utf8' })
  if (found.error) throw found.error
  return found.stdout.split('\n').filter(Boolean).map(Number)
}
/// Holds a program of this test, or lets it go on. Never another one.
export function hold(bin, pid, how) {
  if (!['savrion', 'savrion-engine'].some((n) => idsOf(bin, n).includes(pid))) throw new Error(`${pid} is no program of this test`)
  process.kill(pid, how === 'suspend' ? 'SIGSTOP' : 'SIGCONT')
}
function endOf(bin, names) {
  for (const name of names) for (const pid of idsOf(bin, name)) try { process.kill(pid, 'SIGKILL') } catch { /* gone */ }
  return true
}
/// The whole screen, with what stands outside the page: the border of the window, menus of the system and dialogs. As well as it goes.
export function screen(file) {
  const [program, ...args] = process.platform === 'darwin' ? ['screencapture', '-x', file] : ['import', '-window', 'root', file], r = spawnSync(program, args, { encoding: 'utf8', timeout: 15_000 })
  if (r.status !== 0) throw new Error(`no picture of the screen: ${r.error?.message ?? r.stderr.trim()}`)
}
/// The window first, because it starts its engine again.
export function endWebkit(bin, child) { try { child?.kill() } catch { /* gone */ } endOf(bin, ['savrion', 'savrion-engine']) }
