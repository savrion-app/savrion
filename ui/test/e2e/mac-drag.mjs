// Whether a person can take a Mac window by our bar: in front, behind another window, slowly and very quickly. A plain window of AppKit
// gets the same mouse first. What that one can't do is a fault of the mouse, and what only ours can't do is a fault of ours.
// Needs a Mac of GitHub, SAVRION_DRIVE_LIBRARY with mac-watch.m in it, and SAVRION_HAND (ui/test/window/mac-hand.m).
//   node test/e2e/run.mjs <programs> --only mac-drag
import { spawn, spawnSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { assert, fact, sleep, str } from './lib.mjs'

const OUT = process.env.E2E_OUT ?? join(import.meta.dirname, 'out'), HAND = process.env.SAVRION_HAND
const file = (name) => join(tmpdir(), `drag-${process.pid}-${name}`)
const read = (path) => { try { return readFileSync(path, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)) } catch { return [] } }
const start = (args, watch) => { const p = spawn(HAND, args.map(String), { stdio: 'ignore', env: { ...process.env, SAVRION_WATCH: watch } }); return p }

/// How the mouse goes: how long it waits before and after, in how many steps, and how long each takes. One frame is 16.7 ms.
const SPEEDS = { slow: { hold: 250, steps: 20, each: 40 }, normal: { hold: 60, steps: 8, each: 20 }, 'two frames': { hold: 4, steps: 3, each: 8 }, 'one frame': { hold: 2, steps: 2, each: 5 } }
const TIMES = 4 // at each of three places, so 12 of each kind
const plan = (at) => [true, false].flatMap((front) => Object.entries(SPEEDS).flatMap(([speed, s]) => Array.from({ length: TIMES }, (_, i) => Object.entries(at).map(([spot, p]) => ({ id: `${front ? 'in front' : 'behind'}, ${speed}, ${spot}, ${i + 1}`, kind: `${front ? 'in front' : 'behind'}, ${speed}`, spot, front, at: p, ...s }))).flat()))

/// Does them all, and says of each what the program, the page and macOS had to do with it.
function measure(name, { pid, other, at, calm, watch, heard = async () => [] }) {
  const drags = plan(at), way = file(`${name.replace(/\W+/g, '-')}.json`); writeFileSync(way, str({ pid, other, calm, otherCalm: [200, 150], drags }))
  return new Promise((ok, no) => {
    const p = spawn(HAND, ['drags', way]); let said = '', wrong = ''; p.stdout.on('data', (d) => (said += d)); p.stderr.on('data', (d) => (wrong += d))
    p.on('close', async (code) => {
      try {
        if (code !== 0 || wrong) fact(`the hand said: ${wrong.trim()} (${code})`)
        const lines = said.split('\n').filter(Boolean).map((l) => JSON.parse(l)), page = await heard(), log = read(watch)
        const all = lines.map((l, i) => {
          const d = drags.find((x) => x.id === l.id), end = lines[i + 1]?.down ?? l.up + 5000, mine = (x) => x.t >= l.down - 3 && x.t < Math.min(end - 900, l.up + 3000)
          const since = (x) => (x ? Math.round((x.t - l.down) * 10) / 10 : null), of = (what) => log.filter((x) => x.what === what && mine(x)), first = of('at')[0], order = of('order')[0], put = of('put')[0], press = of('press')[0]
          const moved = [l.to[0] - l.from[0], l.to[1] - l.from[1]], good = Math.abs(moved[0] - l.mouse[0]) <= 12 && Math.abs(moved[1] - l.mouse[1]) <= 12, any = Math.abs(moved[0]) + Math.abs(moved[1]) > 2
          return { ...l, kind: d.kind, spot: d.spot, moved, good, took: Math.round(l.up - l.down), layer: !any ? 'nothing' : put && (!order || put.t < order.t) ? 'the program put it there' : order ? 'macOS, asked by the program' : 'macOS by itself',
            press: press && { ms: since(press), active: press.active, key: press.key, view: press.view }, web: since(of('web')[0]), page: page.filter(mine).map((x) => ({ ...x, t: since(x) })), order: order && { ms: since(order), event: order.event, held: order.held }, put: since(put), firstMove: since(first), release: since(of('release')[0]) }
        })
        ok(all)
      } catch (e) { no(e) }
    })
  })
}
const EVENTS = { 1: 'press', 2: 'release', 5: 'move', 6: 'drag' }
/// The whole list stays as JSON and as a table; the page of the run gets one line for each kind.
function tell(name, all) {
  mkdirSync(OUT, { recursive: true }); writeFileSync(join(OUT, `drag ${name}.json`), str(all, null, 1))
  const row = (d) => [d.id, d.good ? 'moved' : `NOT (${d.moved})`, `${d.from} > ${d.to}`, `mouse ${d.mouse} in ${d.took} ms`, `front ${d.front}`, `press ${d.press?.ms ?? '-'} active ${d.press?.active ?? '-'} key ${d.press?.key ?? '-'}`, `web ${d.web ?? '-'}`, `page ${d.page.map((p) => `${p.what}/${p.detail}@${p.t}`).join(' ') || '-'}`, `order ${d.order ? `${d.order.ms} by ${EVENTS[d.order.event] ?? d.order.event}${d.order.held ? '' : ', button up'}` : '-'}`, `first move ${d.firstMove ?? '-'}`, d.layer, d.press?.view ?? '-'].join(' | ')
  writeFileSync(join(OUT, `drag ${name}.txt`), all.map(row).join('\n') + '\n')
  const kinds = {}; for (const d of all) (kinds[d.kind] ??= []).push(d)
  const middle = (l) => l.filter((x) => x !== null && x !== undefined).sort((a, b) => a - b)[Math.floor(l.filter((x) => x !== null && x !== undefined).length / 2)] ?? '-'
  for (const [kind, l] of Object.entries(kinds)) fact(`${name}, ${kind}: ${l.filter((d) => d.good).length} of ${l.length} moved with the mouse; missed at ${['left', 'middle', 'right'].map((s) => `${s} ${l.filter((d) => d.spot === s && !d.good).length}`).join(', ')}; really ${l[0].kind.startsWith('in') ? 'in front' : 'behind'} ${l.filter((d) => d.front === l[0].kind.startsWith('in')).length}; the page heard ${l.filter((d) => d.page.length).length}; order after ${middle(l.map((d) => d.order?.ms))} ms, ${l.filter((d) => d.order && !d.order.held).length} with the button up; ${[...new Set(l.map((d) => d.layer))].map((x) => `${x} ${l.filter((d) => d.layer === x).length}`).join(', ')}`)
  return Object.fromEntries(Object.entries(kinds).map(([k, l]) => [k, l.filter((d) => d.good).length]))
}

let zero = null
const watch = { zero: file('zero.log'), 1100: file('1100.log'), 620: file('620.log'), press: file('press.log') }
const beside = () => start(['plain', 'Another program', 1380, 420, 420, 300], file('other.log'))
/// The mouse itself: a plain title bar has nothing of ours.
const plain = ['the mouse drags a plain window of AppKit', async () => {
  const mine = start(['plain', 'Zero line', 20, 40, 1100, 640], watch.zero), other = beside()
  try {
    await sleep(2500)
    const all = await measure('plain window', { pid: mine.pid, other: other.pid, at: { left: [190, 14], middle: [700, 14], right: [1060, 14] }, calm: [900, 560], watch: watch.zero })
    zero = tell('plain window', all)
    for (const kind of ['in front, slow', 'in front, normal']) assert.ok(zero[kind] >= TIMES * 3 - 1, `the mouse of the test can't even drag a plain window (${kind}: ${zero[kind]})`)
  } finally { mine.kill('SIGKILL'); other.kill('SIGKILL') }
}, { limit: 600 }]

/// From here on the page says what it hears, in its first moment, before anything of ours or of Tauri does something with it.
const LISTEN = `void (window.heard = [], ['mousedown', 'mousemove', 'mouseup'].forEach((n) => addEventListener(n, (e) => { if (n === 'mousemove' && !(e.buttons & 1)) return; heard.push({ t: performance.timeOrigin + performance.now(), what: n.slice(5), detail: e.detail, x: e.clientX, y: e.clientY, el: e.target.className?.toString().slice(0, 30) }) }, true)))`
/// The free places of the bar nearest to these, at the height of its middle.
const PLACES = `(() => { const free = (x) => { const e = document.elementFromPoint(x, 20); return ['', 'true'].includes(e?.getAttribute('data-tauri-drag-region') ?? 'no') }, near = (x) => { for (let d = 0; d < 300; d += 4) for (const at of [x + d, x - d]) if (at > 80 && at < innerWidth - 4 && free(at)) return [at, 20]; return null }; return { left: near(150), middle: near(innerWidth / 2), right: near(innerWidth - 24) } })()`

const ours = (width) => [`our bar drags the window, ${width} wide`, async (t) => {
  const other = beside()
  try {
    await sleep(2500); await t.run(LISTEN); const at = await t.run(PLACES); fact(`${width} wide, the places in our bar: ${str(at)}`); assert.ok(at.left && at.middle && at.right, 'the bar has room to take it')
    const all = await measure(`Savrion ${width}`, { pid: t.w.pid, other: other.pid, at, calm: [width - 60, 560], watch: watch[width], heard: () => t.run('window.heard') })
    const got = tell(`Savrion ${width}`, all); assert.equal(await t.run('innerWidth'), width, 'its size stayed')
    assert.ok(zero, 'the plain window went first')
    const worse = Object.entries(got).filter(([kind, n]) => n < zero[kind] - 1)
    assert.deepEqual(worse.map(([kind, n]) => `${kind}: ours ${n}, a plain window ${zero[kind]}`), [], 'ours goes with the mouse as a plain window does')
  } finally { other.kill('SIGKILL') }
}, { limit: 600, env: { SAVRION_WATCH: watch[width] }, seed: ({ data }) => { writeFileSync(join(data, 'window.json'), str({ x: 20, y: 40, width, height: 640, maximised: false })) } }]

/// What brings the window forward never presses something in it.
const presses = ['the first click in a window behind another one presses nothing', async (t) => {
  const other = beside(), hand = (...a) => { const r = spawnSync(HAND, a.map(String), { encoding: 'utf8' }); if (r.stderr) fact(`the hand said: ${r.stderr.trim()}`); return r.stdout }
  try {
    await sleep(2500); await t.run(LISTEN)
    const where = () => JSON.parse(hand('where', t.w.pid)), side = () => t.run(`document.querySelectorAll('.side').length + ' ' + (document.querySelector('.side-t')?.checkVisibility() ?? false)`)
    const button = await t.run(`(() => { const r = [...document.querySelectorAll('.side-t button')].at(-1).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
    const place = where(), at = [place[0] + button[0], place[1] + button[1]], before = await side()
    for (let i = 1; i <= 5; i++) {
      hand('click', 1580, 570); await sleep(800); assert.equal(where()[4], false, 'another window is in front')
      hand('click', ...at); await sleep(800); assert.equal(where()[4], true, `click ${i} brings the window forward`)
      assert.equal(await side(), before, `click ${i} pressed the button of a window behind`)
    }
    hand('click', ...at); await sleep(800); assert.notEqual(await side(), before, 'and in front the same click does press it')
    fact('the first click behind pressed nothing, five times; the one after it did')
  } finally { other.kill('SIGKILL') }
}, { env: { SAVRION_WATCH: watch.press }, seed: ({ data }) => { writeFileSync(join(data, 'window.json'), str({ x: 20, y: 40, width: 1100, height: 640, maximised: false })) } }]

export default process.platform === 'darwin' ? [plain, ours(1100), ours(620), presses] : []
