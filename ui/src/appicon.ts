import { palette, sSettings, type Settings, settings } from './theme'
import { withShell } from './store'

/// The icon of Savrion in Windows, in your colour. Windows needs pixels, so it's drawn here in every size and given to
/// the window (icon.rs), which picks the set that fits the taskbar. Your own logo stays inside the app.
export const iconSizes = [16, 20, 24, 32, 48, 64, 256]
type Ground = 'white' | 'dark' | 'none'
/// What stands behind the planet on a dark and on a light taskbar.
export const groundOn = (bar: 'dark' | 'light', choice: Settings['icon']): Ground => (choice !== 'auto' ? choice : bar === 'dark' ? 'white' : 'dark')

/// `z` pixels, from a drawing of 20 by 20. The small ones are drawn a little differently: a larger planet and a wider cut,
/// because otherwise the cut is thinner than a pixel and greys away.
export function draw(c: OffscreenCanvasRenderingContext2D | CanvasRenderingContext2D, z: number, accent: Settings['accent'], ground: Ground) {
  const p = palette(accent), small = z <= 24, s = ground === 'none' ? 1 : small ? 0.86 : 0.78, unit = z / 20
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
export function pixels(s: Pick<Settings, 'accent' | 'icon'>): Uint8Array {
  const out = new Uint8Array(2 * 4 * iconSizes.reduce((n, z) => n + z * z, 0))
  let at = 0
  for (const bar of ['dark', 'light'] as const) for (const z of iconSizes) {
    const c = new OffscreenCanvas(z, z).getContext('2d', { willReadFrequently: true })!
    draw(c, z, s.accent, groundOn(bar, s.icon))
    const { data } = c.getImageData(0, 0, z, z)
    out.set(data, at); at += data.length
  }
  return out
}

let last = '', wait = 0
function send() {
  const key = `${settings.accent} ${settings.icon}`
  if (key === last) return
  // While you drag over the hues only where you stop counts.
  clearTimeout(wait)
  wait = window.setTimeout(() => { last = key; withShell((l) => void l.appIcon?.(pixels(settings)).catch(() => { last = '' })) }, 120)
}
export function follow() { send(); sSettings.sub(send) }
