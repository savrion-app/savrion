import { palette, sSettings, type Settings, settings } from './theme'
import { drawBeside } from './still'
import { icon } from './still-draw'
import { withShell } from './store'

/// The icon of Savrion in Windows, in your colour. Windows needs pixels, so it's drawn here in every size and given to
/// the window (icon.rs), which picks the set that fits the taskbar. Your own logo stays inside the app.
export { groundOn } from './still-draw'
export const draw = (c: CanvasRenderingContext2D, z: number, accent: Settings['accent'], ground: Parameters<typeof icon>[3]) => icon(c, z, palette(accent), ground)

let last = '', wait = 0
function send() {
  const key = `${settings.accent} ${settings.icon}`
  if (key === last) return
  // While you drag over the hues only where you stop counts.
  clearTimeout(wait)
  wait = window.setTimeout(() => { last = key; void drawBeside({ icons: [palette(settings.accent), settings.icon] }).then((all) => { if (last === key) withShell((l) => void l.appIcon?.(all).catch(() => { last = '' })) }, () => { last = '' }) }, 120)
}
export function follow() { send(); sSettings.sub(send) }
