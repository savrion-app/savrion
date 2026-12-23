// What a Mac and Linux do with the window itself: the buttons of a Mac, a page that crashes, and quitting. Nothing here runs on
// Windows, which has flows of its own for it. What the window did outside its page stands in outside.txt (`seam` in main.rs).
import { execFileSync, spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir, userInfo } from 'node:os'
import { join } from 'node:path'
import { assert, fact, shop, sleep, str } from './lib.mjs'

const mac = process.platform === 'darwin', linux = process.platform === 'linux'
const OUT = process.env.E2E_OUT ?? join(import.meta.dirname, 'out')
const run = (program, ...args) => execFileSync(program, args, { encoding: 'utf8' })
const lines = (t, start) => t.w.outside().split('\n').filter((l) => l.startsWith(start))
const box = `[...document.querySelectorAll('textarea')].find((e) => e.checkVisibility())`

// ---------- the buttons of a Mac

/// What AppKit says of the window now (`said` in mac_window.rs): the three buttons as they really stand, from its top left corner.
function lights(t) {
  const l = lines(t, 'lights ').at(-1)
  if (!l) return null
  const [, wide, bar, rest] = /^lights wide ([\d.]+) bar ([\d.]+) (.*?) at /.exec(l), at = l.slice(l.indexOf(' at ') + 4)
  return { wide: +wide, bar: +bar, is: rest, all: [...at.matchAll(/([\d.-]+),([\d.-]+) ([\d.]+)x([\d.]+)/g)].map((m) => m.slice(1).map(Number)) }
}
/// Three buttons in the middle of our bar, in the corner that the page keeps free, and nothing of the page under them.
async function free(t, where) {
  await t.wait(async () => { const h = await t.run(`document.querySelector('.lights')?.getBoundingClientRect().height ?? 0`), k = await t.run('innerWidth'), n = lights(t); return n && Math.abs(n.bar - h * n.wide / k) < 1 }, `the buttons follow the bar (${where})`)
  const l = lights(t), scale = (await t.run('innerWidth')) / l.wide
  assert.equal(l.all.length, 3, `three buttons (${where}): ${str(l)}`)
  assert.equal(l.is, 'titled true closes true small true sizes true whole true', where)
  const room = await t.run(`(() => { const r = document.querySelector('.lights').getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom] })()`)
  for (const [x, y, w, h] of l.all) {
    assert.ok(Math.abs(y + h / 2 - l.bar / 2) <= 1, `in the middle of the bar (${where}): ${str(l)}`)
    assert.ok(x * scale >= room[0] && (x + w) * scale <= room[2] && y * scale >= room[1] && (y + h) * scale <= room[3], `inside the free corner (${where}): ${str(l)} ${room}`)
    const under = await t.run((x, y) => { const e = document.elementFromPoint(x, y); return e?.closest('button, a, input, h1, svg')?.outerHTML.slice(0, 120) ?? null }, (x + w / 2) * scale, (y + h / 2) * scale)
    assert.equal(under, null, `nothing under a button (${where})`)
  }
  assert.equal(await t.run(`[...document.querySelectorAll('.win')].filter((e) => e.checkVisibility()).length`), 0, `no buttons of our own (${where})`)
}
/// The whole screen of the runner, with the real buttons: a picture of the page alone doesn't have them.
function screen(name) {
  mkdirSync(OUT, { recursive: true }); const f = join(OUT, `${mac ? 'mac' : 'linux'}-${name}.png`)
  try { if (mac) run('screencapture', '-x', f); else run('import', '-silent', '-window', 'root', f) } catch (e) { fact(`no picture of the screen: ${e.message.split('\n')[0]}`) }
}

const buttons = (width) => [`the buttons of a Mac, ${width} wide`, async (t) => {
  await sleep(500); await free(t, 'at the start'); screen(`${width}-start`)
  await t.key('b', { ctrl: true }); await sleep(500); await free(t, 'with the sidebar the other way'); screen(`${width}-side`)
  // Larger by the zoom, and back.
  const was = lights(t).bar
  await t.key('+', { ctrl: true }); await t.key('+', { ctrl: true })
  await t.wait(() => lights(t).bar > was * 1.1, 'a higher bar'); await free(t, 'zoomed'); screen(`${width}-zoom`)
  await t.key('0', { ctrl: true }); await t.wait(() => lights(t).bar === was, 'the first height'); await free(t, 'and back')
  // A chat gives the window another title, and AppKit then draws its bar again.
  await t.say('hello'); await t.until(`!!document.querySelector('.title h1')`, 'the chat'); await sleep(1500)
  await free(t, 'in a chat'); screen(`${width}-chat`)
}, { seed: ({ data }) => { writeFileSync(join(data, 'window.json'), str({ x: 20, y: 40, width, height: 640, maximised: false })) } }]

/// Where the window is on the screen, as macOS says it: x, y, width and height.
const place = (t) => JSON.parse(run('osascript', '-l', 'JavaScript', '-e', `ObjC.import('CoreGraphics'); const all = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(1, 0))), b = all.filter((w) => w.kCGWindowOwnerPID === ${t.w.pid} && w.kCGWindowLayer === 0).map((w) => w.kCGWindowBounds)[0]; JSON.stringify(b ? [b.X, b.Y, b.Width, b.Height] : null)`))
/// The real mouse of the runner. Each step: what it does (5 moves, 1 presses, 6 drags, 2 lets go), where, and which click in a row.
const hand = (steps) => run('osascript', '-l', 'JavaScript', '-e', `ObjC.import('CoreGraphics'); for (const [what, x, y, n] of ${str(steps)}) { const e = $.CGEventCreateMouseEvent($(), what, { x, y }, 0); $.CGEventSetIntegerValueField(e, 1, n); $.CGEventPost(0, e); delay(0.06) }`)

/// What the page heard of the mouse. Without this a window that stays where it is could also be a mouse that never came.
const hears = (t) => t.run(`void (window.heard = [], ['mousedown', 'mouseup'].forEach((n) => addEventListener(n, (e) => heard.push([n, e.detail, e.clientX, e.clientY, e.target.className]), true)))`)
const told = async (t, f) => { try { await f() } catch (e) { e.message += `; the page heard ${str(await t.run('window.heard'))}, the window is at ${str(place(t))}`; throw e } }
const at1100 = { seed: ({ data }) => { writeFileSync(join(data, 'window.json'), str({ x: 20, y: 40, width: 1100, height: 640, maximised: false })) } }

const drags = ['a Mac window is dragged by its bar', async (t) => {
  await sleep(500); await hears(t); const [x, y, w, h] = place(t), bar = [x + 700, y + 20]
  hand([[5, ...bar, 1], [1, ...bar, 1], ...[10, 30, 50, 70, 80].map((d) => [6, bar[0] + d, bar[1] + d / 2, 1]), [2, bar[0] + 80, bar[1] + 40, 1]])
  await told(t, () => t.wait(() => { const p = place(t); return Math.abs(p[0] - x - 80) <= 12 && Math.abs(p[1] - y - 40) <= 12 }, 'the window moves with the mouse', 8000)); assert.deepEqual(place(t).slice(2), [w, h], 'and keeps its size')
}, at1100]

const twices = ['a double click on the bar of a Mac makes the window large', async (t) => {
  await sleep(500); await hears(t); const [, , w] = place(t)
  const twice = () => { const p = place(t), at = [p[0] + 700, p[1] + 20]; hand([[5, ...at, 1], [1, ...at, 1], [2, ...at, 1], [1, ...at, 2], [2, ...at, 2]]) }
  twice(); await told(t, () => t.wait(() => place(t)[2] > w + 100, 'a double click makes it large', 8000)); await sleep(700); await free(t, 'large'); screen('large')
  twice(); await t.wait(() => place(t)[2] === w, 'and a second one as it was', 8000)
}, at1100]

const wholes = ['full screen on a Mac has no free corner, and the buttons are right after it', async (t) => {
  await sleep(500); const whole = (value) => t.run(`void window.__TAURI_INTERNALS__.invoke('plugin:window|set_fullscreen', { label: 'main', value: ${value} })`)
  await whole(true); await t.until(`!document.querySelector('.lights, .lit')`, 'no free corner in full screen', 15_000); await sleep(1500); screen('full-screen')
  await whole(false); await t.until(`!!document.querySelector('.lights')`, 'the free corner after it', 15_000); await sleep(1500); await free(t, 'after full screen'); screen('after-full-screen')
}, at1100]

// ---------- a page that crashes

const pages = () => run('ps', '-axo', 'pid=,ppid=,comm=').split('\n').map((l) => l.trim().split(/\s+/)).filter(([, , ...n]) => (mac ? /WebKit\.WebContent/ : /^WebKitWebPro/).test(n.join(' '))).map(([pid]) => +pid)
let before = []
const crash = async (t) => { const mine = await t.wait(() => { const p = pages().filter((p) => !before.includes(p)); return p.length ? p : null }, 'the program that draws the page'); for (const p of mine) process.kill(p, 'SIGKILL') }
const gone = (t) => lines(t, 'the page is gone')

const crashes = ['a page that crashes comes back with its draft', async (t) => {
  await t.say('a draft that has to stay', { send: false }); await sleep(1500)
  await crash(t)
  await t.wait(() => gone(t).length === 1, 'the window notices it'); assert.match(gone(t)[0], /again after Some\(0ns\)/)
  await t.wait(() => lines(t, 'the page is back').length === 1, 'the page is there again', 40_000)
  const reads = async () => { try { return await t.run(`${box}?.value ?? ''`) } catch (e) { return { lost: e.message } } }
  let now; for (const s = Date.now(); Date.now() - s < 15_000; await sleep(300)) { now = await reads(); if (now === 'a draft that has to stay') break }
  screen('after-a-crash')
  // WebKitWebDriver loses a page that crashed, though the window goes on. Then outside.txt and the screen say what happens, and the
  // next start shows what was kept.
  const lost = now?.lost; if (lost) fact(`the driver lost the page after the crash: ${lost.split('\n')[0]}`); else assert.equal(now, 'a draft that has to stay')
  // Three more, quickly: it waits longer each time, and then it stops and says so.
  for (let n = 2; n <= 4; n++) { await sleep(700); await crash(t); await t.wait(() => gone(t).length === n, `crash ${n}`, 30_000); if (n < 4) await t.wait(() => lines(t, 'the page is back').length === n, `back after crash ${n}`, 40_000) }
  assert.match(gone(t)[3], /again after None/)
  // Between two pages WebKit has nothing that can answer.
  if (!lost) await t.wait(async () => { try { return await t.run(`location.pathname === '/stopped.html' && document.body.innerText.includes('The window keeps stopping')`) } catch { return false } }, 'the plain page', 20_000)
  if (!lost) assert.deepEqual(await t.run(`[document.body.innerText.includes('Windows'), document.querySelectorAll('header .x').length]`), [false, mac ? 0 : 1], 'it speaks of this system, with one cross')
  await t.wait(() => pages().some((p) => !before.includes(p)), 'a program for the plain page'); await sleep(2000); screen('the-plain-page')
  await t.w.again(); await t.until(`(${box})?.value === 'a draft that has to stay'`, 'the draft after the next start', 40_000)
}, { seed: () => { before = pages() } }]

// ---------- quitting

const windows = (t) => { const r = spawnSync('pgrep', ['-f', `^${join(t.w.bin, 'savrion').replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}( |$)`], { encoding: 'utf8' }); return (r.stdout ?? '').split('\n').filter(Boolean).map(Number) }
/// What Quit in the Dock sends.
const dockQuit = (t) => run('osascript', '-l', 'JavaScript', '-e', `ObjC.import('AppKit'); $.NSRunningApplication.runningApplicationWithProcessIdentifier(${t.w.pid}).terminate`)

const quits = ['quitting at once keeps the draft', async (t) => {
  await t.say('typed right before it ended', { send: false })
  if (mac) dockQuit(t); else await t.run(`void window.__TAURI_INTERNALS__.invoke('plugin:window|close', { label: 'main' })`)
  await t.wait(() => windows(t).length === 0, 'the window ends', 40_000)
  await t.w.again(); await t.until(`(${box})?.value === 'typed right before it ended'`, 'the draft', 40_000)
// On Linux an ordinary start: openbox has no place for icons, so the last window that closes quits.
}, linux ? { env: { SAVRION_POS: undefined } } : {}]

const busy = ['Quit in the Dock asks when an agent works', async (t) => {
  await t.folder(shop(join(t.top, 'shop')), 'shop'); await t.say('fix the total')
  await t.wait(() => t.events().some((e) => e.type === 'step.started'), 'the agent works', 30_000)
  dockQuit(t)
  await t.wait(() => lines(t, 'quit blocked by active work').length === 1, 'the question', 20_000)
  assert.equal(windows(t).length, 1, 'the window is still there')
  await t.wait(() => t.events().some((e) => e.type === 'turn.done'), 'the agent finishes', 60_000)
  dockQuit(t); await t.wait(() => windows(t).length === 0, 'and then it quits', 30_000)
  // The kit still asks the page for its faults.
  await t.w.again(); await t.until(`!!document.querySelector('.nav.task')`, 'the chat is still there', 40_000)
}, { env: { SAVRION_FAKE_SPEED: '1' } }]

const refused = ['a data folder that others can write in says why', async (t) => {
  const open = mkdtempSync(join(tmpdir(), 'savrion-open-')); run('chmod', '777', open)
  try {
    const r = spawnSync(join(t.w.bin, 'savrion'), ['--fake'], { encoding: 'utf8', timeout: 30_000, env: { ...process.env, SAVRION_DATA: open, SAVRION_POS: '20,20' } })
    assert.equal(r.status, 1); assert.match(r.stderr, /Savrion can't open a private data folder/)
  } finally { rmSync(open, { recursive: true, force: true }) }
}]

/// A press on the bar is remembered for a moment (mac_drag.rs). It's gone before the program is.
const clickQuit = ['quitting right after a click on the bar of a Mac leaves no crash', async (t) => {
  const reports = () => { try { return readdirSync(join(userInfo().homedir, 'Library/Logs/DiagnosticReports')).filter((n) => /^savrion/i.test(n)) } catch { return [] } }, old = reports()
  const [x, y] = place(t), at = [x + 700, y + 20]; hand([[5, ...at, 1], [1, ...at, 1], [2, ...at, 1]]); dockQuit(t)
  await t.wait(() => windows(t).length === 0, 'it ends', 40_000); await sleep(8000)
  assert.deepEqual(reports().filter((n) => !old.includes(n)), [], 'no report of a crash')
  await t.w.again(); await t.until(`!!document.querySelector('.lights')`, 'and it starts again', 40_000)
}, at1100]

export default [...(mac ? [buttons(1100), buttons(620), drags, twices, wholes, clickQuit] : []), ...(mac || linux ? [crashes, quits, refused] : []), ...(mac ? [busy] : [])]
