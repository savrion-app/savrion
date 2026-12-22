import { curve, line } from './gamma'

/// The pixels of the glass (glass.ts) and of the icon (appicon.ts). Nothing here knows the page or the settings, so a worker can
/// draw them (draw-worker.ts). On the page this stood between the first picture and the first letter you could type.

type Pen = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D
export type Colours = Record<string, string>
export type Scene = 'planet' | 'aurora' | 'dawn'

// ---------- the glass

export const W = 960, H = 600
/// How bright a pixel may get in a dark theme, and how dark in a light one, as a grey. With this, all text can be read on it.
/// glassGrounds in theme.ts is the same with a chosen row on top, and the test goes through both.
export const MOST = 40, LEAST = 212

const lin = Float32Array.from({ length: 256 }, (_, v) => line(v)), back = Uint8ClampedArray.from({ length: 4097 }, (_, i) => Math.round(curve(i / 4096)))
const lum = (r: number, g: number, b: number) => 0.2126 * r + 0.7152 * g + 0.0722 * b

/// Brings a picture inside those bounds and keeps what can be seen on it: first all of it evenly, then each pixel that still
/// sticks out. Changes `d`, with four numbers per pixel.
export function tame(d: Uint8ClampedArray, day: boolean) {
  const n = d.length / 4, bins = new Uint32Array(1001), edge = day ? 1 - line(LEAST) : line(MOST)
  // How far each pixel is from white (light) or black (dark).
  const far = (i: number) => { const l = lum(lin[d[i]], lin[d[i + 1]], lin[d[i + 2]]); return day ? 1 - l : l }
  for (let i = 0; i < d.length; i += 4) bins[Math.min(1000, Math.round(far(i) * 1000))]++
  let top = 1000
  for (let sum = 0; top > 0 && (sum += bins[top]) < n * 0.03; top--);
  const all = Math.min(1, edge / Math.max(0.001, top / 1000))
  for (let i = 0; i < d.length; i += 4) {
    const f = Math.min(all, edge / Math.max(1e-6, far(i)))
    for (let k = i; k < i + 3; k++) { const v = lin[d[k]]; d[k] = back[Math.floor((day ? 1 - (1 - v) * f : v * f) * 4096)] }
  }
}
/// Lays the picture over the ground of the theme. A little noise keeps long gradients from showing bands.
export function mix(out: Uint8ClampedArray, from: Uint8ClampedArray, ground: [number, number, number], share: number) {
  for (let i = 0, r = 7; i < out.length; i += 4) {
    r = (r * 1103515245 + 12345) & 0x7fffffff
    const n = ((r >> 16) & 255) / 255 - 0.5
    for (let k = 0; k < 3; k++) out[i + k] = ground[k] + (from[i + k] - ground[k]) * share + n
    out[i + 3] = 255
  }
}

// ---------- what can lie behind it

const of = (s: string, o: number) => (s[0] === '#' ? s + Math.round(o * 255).toString(16).padStart(2, '0') : `rgba(${s},${o})`)
/// The built-in ones, drawn here in your colour. Also the small picture in the settings.
export function scene(x: Pen, w: number, h: number, kind: Scene, c: Colours) {
  const k = w / 960
  const glow = (cx: number, cy: number, rx: number, ry: number, col: string, o: number) => {
    x.save(); x.translate(cx * w, cy * h); x.scale(rx * w, ry * h)
    const g = x.createRadialGradient(0, 0, 0, 0, 0, 1); g.addColorStop(0, of(col, o)); g.addColorStop(0.45, of(col, o * 0.42)); g.addColorStop(1, of(col, 0))
    x.fillStyle = g; x.fillRect(-1, -1, 2, 2); x.restore()
  }
  x.fillStyle = '#05050A'; x.fillRect(0, 0, w, h)
  if (kind === 'planet') {
    glow(0.62, 0.42, 0.75, 0.62, c['sun-c'], 0.75); glow(0.3, 0.44, 0.55, 0.5, c['sun-i'], 0.5); glow(0.8, 0.4, 0.4, 0.45, c['sun-m'], 0.4)
    const R = 1150 * k, cx = w * 0.5, cy = h * 0.46 + R
    x.fillStyle = '#05050A'; x.beginPath(); x.arc(cx, cy, R, 0, 7); x.fill()
    const g = x.createLinearGradient(0, 0, w, 0); g.addColorStop(0, of(c['sun-d'], 0)); g.addColorStop(0.3, of(c['sun-b'], 0.8)); g.addColorStop(0.62, '#FFFFFF'); g.addColorStop(0.85, of(c['sun-b'], 0.8)); g.addColorStop(1, of(c['sun-d'], 0))
    x.strokeStyle = g; x.lineWidth = Math.max(1.4, 7 * k); x.beginPath(); x.arc(cx, cy, R, 0, 7); x.stroke()
    glow(0.55, 0.98, 0.7, 0.4, c['sun-d'], 0.35)
  } else if (kind === 'aurora') {
    for (const [a, y, t, o] of [['sun-c', 0.3, 0.34, 0.8], ['sun-i', 0.5, 0.26, 0.55], ['sun-m', 0.66, 0.2, 0.4], ['sun-b', 0.38, 0.12, 0.6]] as const) for (let i = 0; i < 26; i++) {
      const u = i / 25
      glow(u, y + Math.sin(u * 5.2 + y * 9) * 0.13 - u * 0.12, 0.085, t * (0.8 + 0.4 * Math.sin(u * 9 + y * 5)), c[a], o * 0.34)
    }
  } else {
    const g = x.createLinearGradient(0, 0, 0, h); g.addColorStop(0, of(c['sun-e'], 1)); g.addColorStop(0.5, of(c['sun-d'], 1)); g.addColorStop(0.8, of(c['sun-c'], 1)); g.addColorStop(1, of(c['sun-m'], 1))
    x.fillStyle = g; x.fillRect(0, 0, w, h); glow(0.68, 0.96, 0.5, 0.6, c['sun-a'], 0.85); glow(0.15, 0.1, 0.5, 0.5, c['sun-i'], 0.3)
  }
}

/// What glass.ts asks for. `own`: your own picture, otherwise a built-in one.
export type GlassJob = { day: boolean; scene: Scene; colours: Colours; own: ImageBitmap | null; ground: [number, number, number]; share: number }
/// The picture, blurred and tamed, so that moving the slider only mixes. And the first mix of it.
export type GlassDone = { data: Uint8ClampedArray<ArrayBuffer>; out: Uint8ClampedArray<ArrayBuffer> }
export function glass({ day, scene: kind, colours, own, ground, share }: GlassJob): GlassDone {
  const x = new OffscreenCanvas(W, H).getContext('2d', { willReadFrequently: true })!
  // The edge is drawn a little outside the canvas: a blur takes in what lies beyond it.
  // In a light theme a built-in scene is turned to day: its night sky becomes white and its colours stay, as pale tints.
  x.filter = `blur(${own ? 9 : 14}px)${day && !own ? ' invert(1) hue-rotate(180deg)' : ''}`
  if (own) {
    const k = Math.max((W + 60) / own.width, (H + 60) / own.height), w = own.width * k, h = own.height * k
    x.drawImage(own, (W - w) / 2, (H - h) / 2, w, h); own.close()
  } else {
    const s = new OffscreenCanvas(W, H)
    scene(s.getContext('2d', { willReadFrequently: true })!, W, H, kind, colours)
    x.drawImage(s, -30, -20, W + 60, H + 40)
  }
  const { data } = x.getImageData(0, 0, W, H), out = new Uint8ClampedArray(data.length)
  tame(data, day); mix(out, data, ground, share)
  return { data, out }
}

// ---------- the icon

export const iconSizes = [16, 20, 24, 32, 48, 64, 256]
type Ground = 'white' | 'dark' | 'none'
type Choice = Ground | 'auto'
/// What stands behind the planet on a dark and on a light taskbar.
export const groundOn = (bar: 'dark' | 'light', choice: Choice): Ground => (choice !== 'auto' ? choice : bar === 'dark' ? 'white' : 'dark')

/// `z` pixels, from a drawing of 20 by 20. The small ones are drawn a little differently: a larger planet and a wider cut,
/// because otherwise the cut is thinner than a pixel and greys away.
export function icon(c: Pen, z: number, p: Colours, ground: Ground) {
  const small = z <= 24, s = ground === 'none' ? 1 : small ? 0.86 : 0.78, unit = z / 20
  c.clearRect(0, 0, z, z)
  const planet = new OffscreenCanvas(z, z), d = planet.getContext('2d')!
  d.setTransform(unit * s, 0, 0, unit * s, (z - z * s) / 2, (z - z * s) / 2)
  const g = d.createRadialGradient(15, 3.5, 0, 15, 3.5, 17.5)
  g.addColorStop(0, p['logo-0']); g.addColorStop(0.28, p['logo-1']); g.addColorStop(0.62, p['logo-2']); g.addColorStop(1, p['logo-3'])
  d.fillStyle = g; d.beginPath(); d.arc(10, 10, 8.7, 0, 7); d.fill()
  // At least a pixel and a half of cut.
  d.globalCompositeOperation = 'destination-out'; d.lineWidth = Math.max(2.1, 1.6 / (unit * s))
  d.beginPath(); d.moveTo(0.5, 15.5); d.bezierCurveTo(8, 14.8, 14.2, 9.2, 15.6, 0.5); d.stroke()
  if (ground !== 'none') {
    const edge = small ? 0 : 0.6 * unit, b = c.createLinearGradient(0, 0, 0, z)
    b.addColorStop(0, ground === 'dark' ? '#26272D' : '#FFFFFF'); b.addColorStop(1, ground === 'dark' ? '#0E0F12' : '#E9EAF0')
    c.fillStyle = b; c.beginPath(); c.roundRect(edge, edge, z - 2 * edge, z - 2 * edge, 4.4 * unit); c.fill()
  }
  c.drawImage(planet, 0, 0)
}

/// All sizes for a dark taskbar, and then all of them for a light one.
export function icons(p: Colours, choice: Choice): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(2 * 4 * iconSizes.reduce((n, z) => n + z * z, 0))
  let at = 0
  for (const bar of ['dark', 'light'] as const) for (const z of iconSizes) {
    const c = new OffscreenCanvas(z, z).getContext('2d', { willReadFrequently: true })!
    icon(c, z, p, groundOn(bar, choice))
    const { data } = c.getImageData(0, 0, z, z)
    out.set(data, at); at += data.length
  }
  return out
}
