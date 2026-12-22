/// Draws the tiles of `tiles.ts`, and keeps their time. It knows nothing of the page, so it can run beside it, in a worker
/// (tiles-worker.ts): then the waves go on evenly while the page is busy, and the page has no work of it.

type Wave = { at: number; long: number; one: number; d: Float32Array }
/// `k` tiles across; `see`: somebody can see it; `calm`: without motion; `over`: a picture lies under it.
export type Look = { w: number; h: number; k: number; see: boolean; calm: boolean; over: boolean; ink: string }
export type Msg = { id: number } & ({ add: OffscreenCanvas | HTMLCanvasElement; of: string; row: boolean } | { look: Look } | { bits: ImageBitmap } | { gone: true })
type One = { look: Look | null; due: number; ending: () => boolean; set: (l: Look) => void; end: (b: ImageBitmap) => void; step: (ms: number) => void; stop: () => void }

const TAU = Math.PI * 2, cl = (x: number) => Math.min(1, Math.max(0, x)), mix = (a: number, b: number, k: number) => a + (b - a) * k
const soft = (x: number) => { x = cl(x); return x * x * (3 - 2 * x) }, turnOf = (x: number) => { x = cl(x); return x ** 3 * (x * (6 * x - 15) + 10) }
/// Goes a little too far and comes back. After its first top it doesn't get under 1, so no line opens again between two tiles.
const spring = (x: number) => {
  if (x <= 0) return 0
  const w = 8.5, z = 0.62, f = w * Math.sqrt(1 - z * z), v = 1 - Math.exp(-z * w * x) * (Math.cos(f * x) + (z * w / f) * Math.sin(f * x))
  return x > Math.PI / f ? Math.max(1, v) : v
}
/// Seconds until the last tile turns, and how long one takes.
const SPREAD = 0.52, TURN = 0.62

/// Takes what the page says, and says itself which picture has come.
export function engine(came: (id: number) => void) {
  const all = new Map<number, One>(), next = globalThis.requestAnimationFrame?.bind(globalThis) ?? ((f: (now: number) => void) => setTimeout(() => f(performance.now()), 16))
  let waits = false, timer: ReturnType<typeof setTimeout> | undefined, last = 0
  // The waves are slow, so about 30 frames a second are enough and cost half. A picture that comes gets every frame.
  const tick = (now: number) => {
    waits = false
    const on = [...all.values()].filter((x) => x.look?.see && !x.look.calm)
    if (!on.length) { last = 0; return }
    const ms = last ? Math.min(100, now - last) : 16
    last = now
    for (const x of on) { x.due += ms; if (x.ending() || x.due > 24) { x.step(x.due); x.due = 0 } }
    if (on.some((x) => x.ending())) ask(); else timer = setTimeout(ask, Math.max(0, 20 - (performance.now() - now)))
  }
  const ask = () => { clearTimeout(timer); if (!waits) { waits = true; next(tick) } }
  return (m: Msg) => {
    if ('add' in m) return void all.set(m.id, one(m.add, m.of, m.row, () => came(m.id)))
    const x = all.get(m.id)
    if ('look' in m) x?.set(m.look)
    else if ('bits' in m) x ? x.end(m.bits) : m.bits.close()
    else { x?.stop(); all.delete(m.id) }
    ask()
  }
}

/// `of`: two at the same time don't move as one. `row`: one line of small ones, for a sound.
function one(c: OffscreenCanvas | HTMLCanvasElement, of: string, row: boolean, came: () => void): One {
  const x = c.getContext('2d') as CanvasRenderingContext2D
  let s = [...of].reduce((n, ch) => Math.imul(n ^ ch.charCodeAt(0), 16777619), 2166136261) >>> 0
  const rnd = () => { s = (s + 0x6D2B79F5) | 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296 }, any = (a: number, b: number) => mix(a, b, rnd())
  let nx = 0, ny = 0, xs: number[] = [], ys: number[] = [], was = new Int32Array(0), look: Look | null = null, lo = 0, hi = 0, t = 0, next = any(0.1, 0.6), waves: Wave[] = [], bag: number[] = [], before = -1
  let pic: { bits: ImageBitmap; fill: CanvasPattern; order: number[]; d: Float32Array } | null = null, r = 0

  // The ways a wave can go. All of them come by before one comes back, each time with another direction, middle and pace.
  const ways: ((i: number, j: number, q: { a: number; px: number; py: number; way: number }) => number)[] = [
    (i, j, q) => i * Math.cos(q.a) + j * Math.sin(q.a),
    (i, j, q) => Math.hypot(i - q.px, j - q.py),
    (i, j, q) => -Math.hypot(i - q.px, j - q.py),
    (i, j, q) => Math.abs(i * Math.cos(q.a) + j * Math.sin(q.a)) * q.way,
    // Around the middle, like a hand.
    (i, j, q) => ((Math.atan2(j, i) * q.way + q.a + TAU * 2) % TAU) + Math.hypot(i, j) * 0.16,
    // A front that is bent.
    (i, j, q) => i * Math.cos(q.a) + j * Math.sin(q.a) + Math.sin((j * Math.cos(q.a) - i * Math.sin(q.a)) * 0.8) * 1.5,
    // One half first, the other half in between.
    (i, j, q) => i * Math.cos(q.a) + j * Math.sin(q.a) + ((Math.round(i + j + 40) & 1) * (nx + ny)) / 5,
    // Here and there: most stay as they are.
    () => (rnd() < 0.42 ? rnd() : NaN),
  ]
  const wave = (kind: number, a: number, at: number): Wave => {
    const q = { a, px: any(-0.4, 0.4) * nx, py: any(-0.4, 0.4) * ny, way: rnd() < 0.5 ? -1 : 1 }, d = new Float32Array(nx * ny)
    let min = Infinity, max = -Infinity
    for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) { const v = d[j * nx + i] = ways[kind](i + 0.5 - nx / 2, j + 0.5 - ny / 2, q); if (v < min) min = v; if (v > max) max = v }
    for (let k = 0; k < d.length; k++) d[k] = (d[k] - min) / (max - min || 1)
    return { at, long: any(1.05, 1.75), one: any(0.85, 1.15), d }
  }
  const more = () => {
    if (!bag.length) { bag = ways.map((_, i) => i); for (let i = bag.length - 1; i > 0; i--) { const k = Math.floor(rnd() * (i + 1)); [bag[i], bag[k]] = [bag[k], bag[i]] } if (bag[0] === before) bag.push(bag.shift()!) }
    const kind = before < 0 ? 0 : bag.shift()!, w = wave(kind, row ? (rnd() < 0.5 ? 0 : Math.PI) : before < 0 ? (Math.floor(rnd() * 4) + 0.5) * (Math.PI / 2) : rnd() * TAU, next)
    before = kind; waves.push(w)
    // Mostly as the last one leaves, now and then crossing it, and now and then after a breath.
    const p = rnd(); next += w.long * (p < 0.2 ? 0.5 : any(0.85, 1.05)) + (p > 0.82 ? 0.9 : 0.15)
  }

  const set = (l: Look) => {
    const size = !look || look.w !== l.w || look.h !== l.h || look.k !== l.k, all = size || look!.ink !== l.ink || look!.over !== l.over
    look = l; lo = l.over ? 0.05 : 0.072; hi = l.over ? 0.62 : 0.9
    // Somebody scrolled it away, or its size is another one: then the picture is just there.
    if (pic && (size || l.calm || !l.see)) return came()
    if (size) {
      c.width = l.w; c.height = l.h; nx = l.k; ny = row ? 1 : Math.max(2, Math.round(l.h / (l.w / nx)))
      // Whole pixels, so that the pieces fit without a line between them.
      xs = Array.from({ length: nx + 1 }, (_, i) => Math.round((i * l.w) / nx)); ys = Array.from({ length: ny + 1 }, (_, j) => Math.round((j * l.h) / ny))
      was = new Int32Array(nx * ny); waves = []; next = Math.max(next, t)
    }
    if (all) was.fill(-1)
    x.fillStyle = l.ink
    if (l.calm) still(); else if (all) step(0)
  }
  const tile = (cx: number, cy: number, w: number, h: number, a: number) => { x.globalAlpha = a; x.beginPath(); x.roundRect(cx - w / 2, cy - h / 2, w, h, Math.min(w, h * 0.5) * 0.44); x.fill() }
  let b = 0, tilt = 0
  const light = (k: number) => {
    b = tilt = 0
    for (const w of waves) { const q = (t - w.at - w.d[k] * w.long) / w.one; if (q > 0 && q < 1) { b += Math.sin(Math.PI * q) ** 2.6; tilt += Math.sin(TAU * q) * 0.5 } }
    b = Math.min(1, b)
  }
  const big = (k: number) => (row ? 0.42 + 0.3 * k : 0.5 + 0.17 * k)
  const step = (ms: number) => {
    if (!nx) return
    t += ms / 1000
    if (pic) return ending(ms / 1000)
    while (next <= t) more()
    waves = waves.filter((w) => t < w.at + w.long + w.one)
    for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
      const k = j * nx + i; light(k)
      // Only what changed is drawn again.
      const v = Math.round(b * 500) * 1000 + Math.round((tilt + 2) * 100)
      if (v === was[k]) continue
      was[k] = v
      const w = xs[i + 1] - xs[i], h = ys[j + 1] - ys[j], z = Math.min(w, h) * big(b)
      x.clearRect(xs[i], ys[j], w, h); tile((xs[i] + xs[i + 1]) / 2, (ys[j] + ys[j + 1]) / 2, z * Math.cos(tilt), z, mix(lo, hi, b ** 1.6))
    }
    x.globalAlpha = 1
  }
  const ending = (dt: number) => {
    r += dt
    // A tile that lies in its place stays as it is.
    const { order, d, fill } = pic!, open = order.filter((k) => was[k] !== -2)
    for (const k of open) { const i = k % nx, j = (k - i) / nx; x.clearRect(xs[i], ys[j], xs[i + 1] - xs[i], ys[j + 1] - ys[j]) }
    for (const k of open) {
      const i = k % nx, j = (k - i) / nx, X = xs[i], Y = ys[j], w = xs[i + 1] - X, h = ys[j + 1] - Y, cx = X + w / 2, cy = Y + h / 2, e = (r - d[k] * SPREAD) / TURN, a = turnOf(e / 0.72) * Math.PI
      light(k)
      const z = mix(big(b * (1 - turnOf(e / 0.72))), 1, spring((e - 0.3) * 1.15)) * (1 - 0.1 * Math.sin(Math.PI * cl(e / 0.45))), g = mix(mix(lo, hi, b ** 1.6), 0.94, soft(e / 0.3)), flat = Math.max(0.02, e > 0 ? Math.abs(Math.cos(a)) : Math.cos(tilt))
      if (a <= Math.PI / 2) { const m = Math.min(w, h) * z; tile(cx, cy, m * flat, m, g); continue }
      const far = e > 1.6, sx = far ? 1 : flat * z, sy = far ? 1 : z, clear = soft((e - 0.36) / 0.22), rad = far ? 0 : Math.min(w, h) * 0.22 * (1 - soft((e - 0.34) / 0.34))
      x.setTransform(sx, 0, 0, sy, cx - sx * cx, cy - sy * cy); x.beginPath(); x.roundRect(X, Y, w, h, rad)
      x.globalAlpha = 1; x.fillStyle = fill; x.fill(); x.fillStyle = look!.ink
      if (clear < 1) { x.globalAlpha = 0.94 * (1 - clear); x.fill() }
      x.setTransform(1, 0, 0, 1, 0, 0)
      if (far) was[k] = -2
    }
    x.globalAlpha = 1
    if (r > SPREAD + TURN * 1.65) came()
  }
  /// Without motion: one wave that stands still.
  const still = () => {
    if (!nx) return
    x.clearRect(0, 0, c.width, c.height)
    for (let k = 0; k < nx * ny; k++) {
      const i = k % nx, j = (k - i) / nx, v = Math.sin(Math.PI * cl(0.5 + ((i + 0.5) / nx + (j + 0.5) / ny - 1) * 0.8)) ** 3 * 0.6, w = xs[i + 1] - xs[i], h = ys[j + 1] - ys[j], z = Math.min(w, h) * big(v)
      tile(xs[i] + w / 2, ys[j] + h / 2, z, z, mix(lo, hi, v ** 1.6))
    }
    x.globalAlpha = 1; was.fill(-1)
  }
  return {
    get look() { return look }, due: 0, ending: () => !!pic, set, step,
    /// The picture is there, as large as the canvas.
    end: (bits) => {
      if (!nx || !look?.see || look.calm || bits.width !== c.width) { bits.close(); return came() }
      const d = Float32Array.from({ length: nx * ny }, (_, n) => ((n % nx) / nx * 1.5 + Math.floor(n / nx) / ny) / 2.5)
      pic = { bits, fill: x.createPattern(bits, 'no-repeat')!, d, order: [...d.keys()].sort((p, q) => d[q] - d[p]) }
    },
    stop: () => { pic?.bits.close(); pic = null },
  }
}
