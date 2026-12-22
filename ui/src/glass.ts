import { battery } from './battery'
import { picture } from './picture'
import { drawBeside } from './still'
import { H, mix, W } from './still-draw'
import { grounds, palette, settings, show } from './theme'
import { isLight, skinOf } from './ui'
import './glass.css'

/// Glass: your background shows through the app. The picture is blurred and mixed with the ground of the theme once, on one
/// still canvas behind everything. So nothing is blurred while you work or scroll, and a laptop without a graphics card of its
/// own doesn't notice it. Off, there is no canvas at all.

// ---------- on the page

let canvas: HTMLCanvasElement | null = null
/// The picture, blurred and tamed, so that moving the slider only mixes.
let ready: { key: string; data: Uint8ClampedArray<ArrayBuffer> } | null = null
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
async function prepare(key: string, day: boolean, ground: [number, number, number], share: number) {
  const own = settings.back === 'own' ? picture.get() : null, scene = settings.back === 'own' ? 'planet' : settings.back, colours = palette(settings.accent)
  let bits: ImageBitmap | null = null
  if (own) { const i = new Image(); i.src = own.data; await i.decode(); bits = await createImageBitmap(i) }
  const { data, out } = await drawBeside({ glass: { day, scene, colours, own: bits, ground, share } })
  bits?.close()
  return { key, data, out }
}
/// Called after every change of the settings. Only does something when the glass has to look different.
export function update() {
  const s = settings, day = isLight()
  if (!s.glass || (s.battery && battery.on) || matchMedia('(forced-colors: active)').matches) return off()
  const key = [s.back, day, s.back === 'own' ? picture.get()?.data.length + (picture.get()?.name ?? '') : s.accent].join(), now = `${key} ${skinOf()} ${s.glass}`
  if (now === shown) return
  shown = now; const n = ++asked
  const g = grounds[skinOf()].p, ground = [1, 3, 5].map((i) => parseInt(g.slice(i, i + 2), 16)) as [number, number, number], share = s.glass / 100
  const draw = (mixed?: Uint8ClampedArray<ArrayBuffer>) => {
    if (n !== asked) return
    if (!canvas) { canvas = document.createElement('canvas'); canvas.className = 'behind'; canvas.ariaHidden = 'true'; canvas.width = W; canvas.height = H; document.body.prepend(canvas) }
    const all = mixed ?? new Uint8ClampedArray(ready!.data.length)
    if (!mixed) mix(all, ready!.data, ground, share)
    canvas.getContext('2d')!.putImageData(new ImageData(all, W, H), 0, 0)
    const r = document.documentElement, fresh = r.dataset.glass === undefined
    r.dataset.glass = settings.back === 'own' && picture.get() ? 'own' : ''; if (fresh) show()
  }
  // Moving the slider draws at most once per frame.
  if (ready?.key === key) return void requestAnimationFrame(() => draw())
  void prepare(key, day, ground, share).then(({ out, ...r }) => { if (n === asked) { ready = r; draw(out) } }, () => { if (n === asked) off() })
}
