import { battery } from './battery'
import { picture } from './picture'
import { curve, grounds, line, palette, settings, show } from './theme'
import { isLight, skinOf } from './ui'
import './glass.css'

/// Glass: your background shows through the app. The picture is blurred and mixed with the ground of the theme once, on one
/// still canvas behind everything. So nothing is blurred while you work or scroll, and a laptop without a graphics card of its
/// own doesn't notice it. Off, there is no canvas at all.

const W = 960, H = 600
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
export function scene(x: CanvasRenderingContext2D, w: number, h: number, kind: 'planet' | 'aurora' | 'dawn', accent = settings.accent) {
  const c = palette(accent), k = w / 960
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

// ---------- on the page

let canvas: HTMLCanvasElement | null = null
/// The picture, blurred and tamed, so that moving the slider only mixes.
let ready: { key: string; data: Uint8ClampedArray } | null = null
let shown = '', asked = 0

export function begin() {
  battery.s.sub(update)
  matchMedia('(forced-colors: active)').addEventListener('change', show)
  update()
}
function off() {
  asked++; shown = ''; ready = null
  if (canvas) { canvas.width = 0; canvas.remove(); canvas = null }
  if (document.documentElement.dataset.glass !== undefined) { delete document.documentElement.dataset.glass; show() }
}
async function prepare(key: string, day: boolean) {
  const own = settings.back === 'own' ? picture.get() : null, c = document.createElement('canvas'), x = c.getContext('2d', { willReadFrequently: true })!
  c.width = W; c.height = H
  // The edge is drawn a little outside the canvas: a blur takes in what lies beyond it.
  // In a light theme a built-in scene is turned to day: its night sky becomes white and its colours stay, as pale tints.
  x.filter = `blur(${own ? 9 : 14}px)${day && !own ? ' invert(1) hue-rotate(180deg)' : ''}`
  if (own) {
    const i = new Image(); i.src = own.data; await i.decode()
    const k = Math.max((W + 60) / i.naturalWidth, (H + 60) / i.naturalHeight), w = i.naturalWidth * k, h = i.naturalHeight * k
    x.drawImage(i, (W - w) / 2, (H - h) / 2, w, h)
  } else {
    const s = document.createElement('canvas'); s.width = W; s.height = H
    scene(s.getContext('2d')!, W, H, settings.back === 'own' ? 'planet' : settings.back)
    x.drawImage(s, -30, -20, W + 60, H + 40); s.width = 0
  }
  const { data } = x.getImageData(0, 0, W, H); c.width = 0
  tame(data, day)
  return { key, data }
}
/// Called after every change of the settings. Only does something when the glass has to look different.
export function update() {
  const s = settings, day = isLight()
  if (!s.glass || (s.battery && battery.on) || matchMedia('(forced-colors: active)').matches) return off()
  const key = [s.back, day, s.back === 'own' ? picture.get()?.data.length + (picture.get()?.name ?? '') : s.accent].join(), now = `${key} ${skinOf()} ${s.glass}`
  if (now === shown) return
  shown = now; const n = ++asked
  const draw = () => {
    if (n !== asked) return
    if (!canvas) { canvas = document.createElement('canvas'); canvas.className = 'behind'; canvas.ariaHidden = 'true'; canvas.width = W; canvas.height = H; document.body.prepend(canvas) }
    const x = canvas.getContext('2d')!, out = x.createImageData(W, H), g = grounds[skinOf()].p
    mix(out.data, ready!.data, [1, 3, 5].map((i) => parseInt(g.slice(i, i + 2), 16)) as [number, number, number], s.glass / 100)
    x.putImageData(out, 0, 0)
    const r = document.documentElement, fresh = r.dataset.glass === undefined
    r.dataset.glass = settings.back === 'own' && picture.get() ? 'own' : ''; if (fresh) show()
  }
  // Moving the slider draws at most once per frame.
  if (ready?.key === key) return void requestAnimationFrame(draw)
  void prepare(key, day).then((r) => { if (n === asked) { ready = r; draw() } }, () => { if (n === asked) off() })
}
