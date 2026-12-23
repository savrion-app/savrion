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
const FLOOR = TIMES * 3 - 1
const plan = (at) => [true, false].flatMap((front) => Object.entries(SPEEDS).flatMap(([speed, s]) => Array.from({ length: TIMES }, (_, i) => Object.entries(at).map(([spot, p]) => ({ id: `${front ? 'in front' : 'behind'}, ${speed}, ${spot}, ${i + 1}`, kind: `${front ? 'in front' : 'behind'}, ${speed}`, spot, front, at: p, ...s }))).flat()))

/// Does them all, and says of each what the program, the page and macOS had to do with it.
function measure(name, { pid, other, at, calm, watch, heard = async () => [], drags = plan(at) }) {
  const way = file(`${name.replace(/\W+/g, '-')}.json`); writeFileSync(way, str({ pid, other, calm, otherCalm: [200, 150], drags }))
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
const watch = { zero: file('zero.log'), 1100: file('1100.log'), 620: file('620.log'), press: file('press.log'), slow: file('slow.log') }
const beside = () => start(['plain', 'Another program', 1380, 420, 420, 300], file('other.log'))
/// The mouse itself: a plain title bar has nothing of ours.
const plain = ['the mouse drags a plain window of AppKit', async () => {
  const mine = start(['plain', 'Zero line', 20, 40, 1100, 640], watch.zero), other = beside()
  try {
    await sleep(2500)
    const all = await measure('plain window', { pid: mine.pid, other: other.pid, at: { left: [190, 14], middle: [700, 14], right: [1060, 14] }, calm: [900, 560], watch: watch.zero })
    zero = tell('plain window', all)
    for (const kind of ['in front, slow', 'in front, normal', 'behind, slow', 'behind, normal']) assert.ok(zero[kind] >= FLOOR, `the mouse of the test can't even drag a plain window (${kind}: ${zero[kind]})`)
    // Of these it isn't known beforehand whether a Mac does them at all.
    for (const [kind, n] of Object.entries(zero)) if (n < FLOOR) fact(`NOTHING MEASURED for "${kind}": the plain window itself went along ${n} of ${TIMES * 3} times`)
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
    // Ours has to do them all, also what the plain window didn't: equal misses prove nothing.
    const worse = Object.entries(got).filter(([, n]) => n < FLOOR)
    assert.deepEqual(worse.map(([kind, n]) => `${kind}: ours ${n}, a plain window ${zero[kind]}, of ${TIMES * 3}`), [], 'ours goes with the mouse')
    assert.deepEqual(all.filter((d) => !d.front && d.good && !d.frontAfter).map((d) => d.id), [], 'a window that is dragged from behind comes forward')
  } finally { other.kill('SIGKILL') }
}, { limit: 600, env: { SAVRION_WATCH: watch[width] }, seed: ({ data }) => { writeFileSync(join(data, 'window.json'), str({ x: 20, y: 40, width, height: 640, maximised: false })) } }]

/// The answer of a busy page comes after the button is up. A short wait is made good; after a long one the window stays where it is.
const slow = ['a pull that is over before the page answers', async (t) => {
  const other = beside()
  try {
    await sleep(2500); await t.run(LISTEN); const at = await t.run(PLACES)
    await t.run(`void (window.busy = 0, addEventListener('mousedown', () => { for (const end = performance.now() + busy; performance.now() < end;); }, true))`)
    const some = (n) => Array.from({ length: n }, (_, i) => ({ id: `in front, one frame, middle, ${i + 1}`, kind: 'in front, one frame', spot: 'middle', front: true, at: at.middle, ...SPEEDS['one frame'] }))
    const go = async (name, ms, n) => { await t.run(`void (busy = ${ms})`); const all = await measure(name, { pid: t.w.pid, other: other.pid, calm: [1040, 560], watch: watch.slow, heard: () => t.run('window.heard'), drags: some(n) }); tell(name, all); return all }
    const short = await go('page busy for 120 ms', 120, 6), long = await go('page busy for 1500 ms', 1500, 3), after = await go('page free again', 0, 3)
    assert.ok(short.every((d) => d.good && d.layer === 'the program put it there'), 'a short wait is made good, by the program itself')
    assert.ok([...long, after[0]].every((d) => str(d.from) === str(long[0].from)) && long.every((d) => str(d.from) === str(d.to)), 'after a long one it stays, also later'); assert.ok(after.every((d) => d.good), 'and the next pull is as always')
  } finally { other.kill('SIGKILL') }
}, { limit: 300, env: { SAVRION_WATCH: watch.slow }, seed: ({ data }) => { writeFileSync(join(data, 'window.json'), str({ x: 20, y: 40, width: 1100, height: 640, maximised: false })) } }]

/// There a Mac makes a window larger. The bar has nothing to do with it.
const edge = ['the upper edge of a window behind does what it does with a plain one', async (t) => {
  const other = beside(), pull = (pid) => { const way = file(`edge-${pid}.json`); writeFileSync(way, str({ pid, other: other.pid, calm: [1040, 560], otherCalm: [200, 150], drags: [1, 2, 3].map((n) => ({ id: `edge ${n}`, front: false, at: [500, 1], ...SPEEDS.slow })) })); return spawnSync(HAND, ['drags', way], { encoding: 'utf8' }).stdout.split('\n').filter(Boolean).map((l) => JSON.parse(l)).map((d) => ({ across: d.to[0] - d.from[0], higher: d.size[3] - d.size[1] })) }
  try {
    await sleep(2500); const mine = start(['plain', 'Edge', 20, 40, 1100, 612], file('edge.log')); await sleep(2500)
    const want = pull(mine.pid); mine.kill('SIGKILL'); await sleep(800)
    const got = pull(t.w.pid); fact(`the upper edge behind: plain ${str(want)}, ours ${str(got)}`); assert.equal(got.length, 3)
    assert.ok(got.every((d, i) => Math.abs(d.across - want[i].across) <= 12), 'it goes aside only when a plain one does')
  } finally { other.kill('SIGKILL') }
}, { seed: ({ data }) => { writeFileSync(join(data, 'window.json'), str({ x: 20, y: 40, width: 1100, height: 640, maximised: false })) } }]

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
    // A pull that begins on a button isn't one of the window, in front or behind.
    const way = file('button.json'), pulls = [false, true].flatMap((front) => ['slow', 'normal', 'one frame'].map((speed) => ({ id: `${front ? 'in front' : 'behind'}, ${speed}`, front, at: button, ...SPEEDS[speed] })))
    writeFileSync(way, str({ pid: t.w.pid, other: other.pid, calm: [1040, 560], otherCalm: [200, 150], drags: pulls }))
    const pulled = hand('drags', way).split('\n').filter(Boolean).map((l) => JSON.parse(l)); assert.equal(pulled.length, pulls.length, 'every pull was done')
    fact(`pulls that begin on a button: ${pulled.map((d) => `${d.id} ${str(d.to) === str(d.from) ? 'stays' : 'MOVES'}`).join('; ')}`)
    assert.ok(pulled.every((d) => str(d.to) === str(d.from)), 'the window stays'); assert.equal(await side(), before, 'and the button did nothing')
    hand('click', ...at); await sleep(800); assert.notEqual(await side(), before, 'and in front the same click does press it')
    fact('the first click behind pressed nothing, five times; the one after it did')
  } finally { other.kill('SIGKILL') }
}, { env: { SAVRION_WATCH: watch.press }, seed: ({ data }) => { writeFileSync(join(data, 'window.json'), str({ x: 20, y: 40, width: 1100, height: 640, maximised: false })) } }]

export default process.platform === 'darwin' ? [plain, ours(1100), ours(620), slow, edge, presses] : []
