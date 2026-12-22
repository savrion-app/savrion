import { remappable, remapped, shortcutLabel } from './command'
import { keep, Signal, useSignal } from './store'
import { ago, clock } from './kit/kit'
import { isLight, setTheme, skinOf, type Skin, type Theme, themes, ui } from './ui'
import { type Hours, setHours, type Told } from './times'
import { onWindows } from './startup-label'
import './settings.css'

/// What you chose, and how it reaches the rest of the app: as variables and attributes on the page, and as a translator
/// in front of the keys. So no other screen has to know that there are settings.

export const accentNames = ['violet', 'ocean', 'aurora', 'gold', 'ember', 'rose', 'moon'] as const
export type AccentName = (typeof accentNames)[number]
export type Settings = {
  v: 1
  theme: Theme
  /// A name, or the hue of your own colour.
  accent: AccentName | number
  /// Of normal text, in px.
  text: number
  /// Empty: the font of the app.
  chat: string; code: string
  rows: 'compact' | 'normal' | 'roomy'
  width: 'narrow' | 'normal' | 'full'
  /// Where the planet stands: on the start screen, also in the sidebar, or nowhere.
  planet: 'start' | 'both' | 'off'
  motion: 'full' | 'less' | 'off'
  /// High makes grey text brighter, soft calms the brightest text.
  contrast: 'soft' | 'normal' | 'high'
  corners: 'sharp' | 'normal' | 'round'
  /// In the sidebar and the overview: how long ago, or the time of day.
  times: 'ago' | 'clock'
  /// Colours in code: all of them, only comments and text, or none.
  syntax: 'theme' | 'few' | 'off'
  /// While the agent writes: word by word, or the whole answer once it is done.
  answers: 'words' | 'once'
  /// What Enter does while an agent works: your message goes after the step it's at, or waits until it's done. Alt Enter does the other.
  enter: 'step' | 'done'
  /// 9:52 PM or 21:52, everywhere. Auto: as this computer writes it.
  hours: Hours
  /// Shows what the agent thinks you say next, grey in the empty box. Only when the agent sends that by itself.
  suggest: boolean
  /// The time of day in the title bar.
  clock: 'full' | 'always' | 'off'
  /// Where the sidebar stands. On the right everything that leans on a side leans the other way, except the window buttons.
  sidebar: 'left' | 'right'
  /// How much of the background shows through, in percent. 0: glass is off and costs nothing.
  glass: number
  /// What lies behind the glass. Your own picture is kept apart, in picture.ts.
  back: 'planet' | 'aurora' | 'dawn' | 'own'
  /// Glass goes off while this computer runs on its battery.
  battery: boolean
  /// Your own logo, as a small picture in the settings themselves. Empty: ours. And the name of its file.
  logo: string; logoName: string
  /// What stands behind the planet in the icon of Windows. Auto: white on a dark taskbar and dark on a light one.
  icon: 'auto' | 'white' | 'dark' | 'none'
  /// Only the keys you changed, by the name of the shortcut. Empty: no key.
  keys: Record<string, string>
}
export const sizes = [11, 12, 13, 14, 15, 16, 18, 20]
export const standard: Settings = { v: 1, theme: 'system', accent: 'violet', text: 13, chat: '', code: '', rows: 'normal', width: 'normal', planet: 'start', motion: 'full', contrast: 'normal', corners: 'normal', times: 'ago', syntax: 'theme', answers: 'words', suggest: true, enter: 'step', clock: 'full', hours: 'auto', sidebar: 'left', glass: 10, back: 'aurora', battery: true, logo: '', logoName: '', icon: 'auto', keys: {} }

/// Takes anything, also from an older version or a file somebody changed by hand, and keeps what makes sense.
export function clean(x: unknown): Settings {
  const o = (x && typeof x === 'object' ? x : {}) as Record<string, unknown>, s = standard
  const one = <T,>(v: unknown, of: readonly T[], or: T) => (of.includes(v as T) ? (v as T) : or)
  const font = (v: unknown) => (typeof v === 'string' && /^[\p{L}\p{N} _-]{1,60}$/u.test(v) ? v : '')
  const keys = o.keys && typeof o.keys === 'object' ? Object.entries(o.keys).filter(([id, k]) => typeof k === 'string' && shortcuts.some((c) => c.id === id && !c.fixed && c.k !== k)) : []
  return {
    v: 1, theme: one(o.theme, themes, s.theme),
    accent: typeof o.accent === 'number' && Number.isFinite(o.accent) ? turn(o.accent) : one(o.accent as AccentName, accentNames, 'violet'),
    text: one(o.text, sizes, s.text), chat: font(o.chat), code: font(o.code),
    rows: one(o.rows, ['compact', 'normal', 'roomy'], s.rows), width: one(o.width, ['narrow', 'normal', 'full'], s.width),
    planet: o.planet === false ? 'off' : one(o.planet, ['start', 'both', 'off'], s.planet), motion: one(o.motion, ['full', 'less', 'off'], s.motion),
    contrast: one(o.contrast, ['soft', 'normal', 'high'], s.contrast), corners: one(o.corners, ['sharp', 'normal', 'round'], s.corners), hours: one(o.hours, ['auto', '12', '24'], s.hours), times: one(o.times, ['ago', 'clock'], s.times), syntax: one(o.syntax, ['theme', 'few', 'off'], s.syntax), answers: one(o.answers, ['words', 'once'], s.answers), suggest: o.suggest !== false, enter: one(o.enter, ['step', 'done'], s.enter), clock: one(o.clock, ['full', 'always', 'off'], s.clock), sidebar: one(o.sidebar, ['left', 'right'], s.sidebar),
    glass: typeof o.glass === 'number' && o.glass >= 0 && o.glass <= 100 ? Math.round(o.glass) : s.glass, back: one(o.back, ['planet', 'aurora', 'dawn', 'own'], s.back), battery: o.battery !== false,
    ...(typeof o.logo === 'string' && o.logo.length < 300_000 && /^data:image\/(webp|png);base64,[\w+/=]+$/.test(o.logo) ? { logo: o.logo, logoName: typeof o.logoName === 'string' ? o.logoName.slice(0, 200) : '' } : { logo: '', logoName: '' }),
    icon: one(o.icon, ['auto', 'white', 'dark', 'none'], s.icon), keys: Object.fromEntries(keys) as Record<string, string>,
  }
}

/// Where the settings stay. For now this computer, later the engine.
export interface Storage { read(): unknown; write(s: Settings): void }
export const here: Storage = { read: () => keep.get('settings', null), write: (s) => keep.set('settings', s) }

export let settings = standard
export const sSettings = new Signal()
export const useSettings = () => { useSignal(sSettings); return settings }
let storage = here
/// Call it before the first drawing, so that nothing is drawn in the wrong colours first.
export function begin(from: Storage = here) {
  const was = keep.get<unknown>('hours', null)
  told = was === '12' || was === '24' ? was : null
  storage = from; settings = clean(from.read()); show()
  matchMedia('(prefers-color-scheme: light)').addEventListener('change', show)
  addEventListener('keydown', translate, true)
}
/// Another window changed them.
export function reread() { settings = clean(storage.read()); show(); sSettings.fire() }
/// The sidebar stands on the right. Its screens then put it last in the page, so that Tab goes the way you see.
export const onRight = () => settings.sidebar === 'right'
export function change(c: Partial<Settings>) { settings = { ...settings, ...c }; storage.write(settings); show(); sSettings.fire() }

// ---------- colours

type Rgb = [number, number, number]
const turn = (h: number) => ((h % 360) + 360) % 360
const rgb = (s: string): Rgb => (s[0] === '#' ? [1, 3, 5].map((i) => parseInt(s.slice(i, i + 2), 16)) : s.split(',').map(Number)) as Rgb
const hex = (c: Rgb) => '#' + c.map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')
export const line = (v: number) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
export const curve = (v: number) => 255 * (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055)
const light = (c: string) => { const [r, g, b] = rgb(c).map(line); return 0.2126 * r + 0.7152 * g + 0.0722 * b }
/// How well two colours can be told apart, from 1 to 21. Text needs 4.5.
export const contrast = (a: string, b: string) => { const x = light(a), y = light(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05) }
/// `a` laid over `b`, as the browser does it.
export const over = (a: string, share: number, b: string) => { const x = rgb(a), y = rgb(b); return hex(x.map((v, i) => v * share + y[i] * (1 - share)) as Rgb) }

/// OKLCH: how light, how strong, which hue. There a colour can get lighter without becoming another colour.
export function lch(c: string): Rgb {
  const [r, g, b] = rgb(c).map(line)
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
  const x = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, y = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, Math.hypot(x, y), turn((Math.atan2(y, x) * 180) / Math.PI)]
}
export function ofLch([L, C, h]: Rgb): string {
  for (let c = C; ; c -= 0.004) {
    const x = Math.max(0, c) * Math.cos((h * Math.PI) / 180), y = Math.max(0, c) * Math.sin((h * Math.PI) / 180)
    const l = (L + 0.3963377774 * x + 0.2158037573 * y) ** 3, m = (L - 0.1055613458 * x - 0.0638541728 * y) ** 3, s = (L - 0.0894841775 * x - 1.291485548 * y) ** 3
    const v = [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s]
    // Stronger than a screen can show: a little less, until it fits.
    if (c <= 0 || v.every((n) => n > -0.0005 && n < 1.0005)) return hex(v.map((n) => Math.min(255, Math.max(0, curve(Math.max(0, n))))) as Rgb)
  }
}

/// Every colour that follows the accent. sun: from the hot edge to the far glow, the cool and the warm side. logo: four steps.
const parts = ['sun-a', 'sun-b', 'sun-c', 'sun-d', 'sun-e', 'sun-limb', 'sun-i', 'sun-m', 'logo-0', 'logo-1', 'logo-2', 'logo-3', 'ion', 'on-0', 'on-1'] as const
type Palette = Record<(typeof parts)[number], string>
const named = (s: string) => Object.fromEntries(s.split(' ').map((c, i) => [parts[i], c])) as Palette
const palettes: Record<AccentName, Palette> = {
  violet: named('214,200,255 150,116,255 104,68,236 62,38,168 38,24,110 50,28,124 58,84,232 226,92,222 #F1EBFF #B8A0FF #7A4DFF #2E1590 #A996FF #5B3FD6 #9F88FF'),
  ocean: named('196,228,255 86,170,255 32,112,236 18,66,160 12,40,104 14,48,110 40,200,220 122,116,255 #EAF6FF #8CCBFF #2280F5 #0B2F86 #7CB8FF #1F62D6 #5FADFF'),
  aurora: named('204,252,246 64,208,194 18,146,142 10,88,96 8,52,60 8,60,62 60,120,230 130,236,170 #E9FFFB #86EADB #17A096 #07434A #68DCCB #0F7C78 #3FC7B8'),
  gold: named('255,246,226 232,208,158 172,142,92 108,86,54 70,56,38 72,60,42 196,120,96 255,238,196 #FFFCF3 #F3E0B4 #C2A162 #55421F #E8D3A2 #8A7040 #D6BC86'),
  ember: named('255,228,210 240,158,116 188,98,64 122,56,42 80,36,32 86,42,34 170,60,110 255,200,130 #FFF4EB #F8C3A0 #CC7448 #5E2815 #F0AE88 #9C5230 #E39B72'),
  rose: named('255,216,236 250,120,190 214,58,146 134,30,104 84,20,76 94,22,74 130,74,226 255,156,130 #FFF0F8 #FFA6D4 #EC4A9C #7A1350 #FF96CB #B82F79 #FA7FBC'),
  moon: named('236,241,252 172,182,204 112,122,146 66,72,92 40,44,58 42,46,60 110,142,194 196,186,206 #FFFFFF #D6DAE3 #858C9B #2B2F38 #C9CFDB #5E6675 #A3ABBA'),
}
const lime = named('236,252,206 182,214,96 122,152,40 74,98,24 46,62,18 50,66,20 70,170,120 236,240,140 #FBFFEA #D6EC9C #8FAE36 #3A4A0E #C4DC86 #66801F #A9C75A')
export const LIME = Math.round(lch(lime['sun-b'])[2])
/// Your own colour. Violet and lime are drawn by hand, and every hue in between takes what it needs from both:
/// yellow has to be light to look good, and blue has to be deep.
function own(h: number): Palette {
  const near = (1 + Math.cos(((h - LIME) * Math.PI) / 180)) / 2, side = (d: number) => ((d + 540) % 360) - 180
  return Object.fromEntries(parts.map((k) => {
    const a = lch(palettes.violet[k]), b = lch(lime[k]), mix = (x: number, y: number) => x * (1 - near) + y * near
    return [k, ofLch([mix(a[0], b[0]), mix(a[1], b[1]), h + mix(side(a[2] - lch(palettes.violet['sun-b'])[2]), side(b[2] - LIME))])]
  })) as Palette
}
export const palette = (a: Settings['accent']) => (typeof a === 'number' ? own(a) : palettes[a])

/// On a light ground the planet turns around: white, with the colour behind it. Drawn for violet, turned for the others.
const day = { hot: '#5B34F2', a: '112,78,246', b: '128,92,255', c: '146,118,255', d: '170,148,255', e: '210,200,255', body: '#FBFAFF', limb: '212,200,255', i: '110,165,255', m: '255,140,220' }
const dayIon = '#6A4FE8'

/// The grounds that text stands on, the same as in tokens.css, where the test compares them.
export const grounds: Record<Skin, Record<'p' | 'bg' | 'r' | 'h' | 'qa' | 'f' | 't' | 's', string>> = {
  dark: { p: '#131416', bg: '#0B0C0E', r: '#1C1D20', h: '#1E2023', qa: '#212327', f: '#2B2D32', t: '#EDEEF0', s: '#CDD0D6' },
  light: { p: '#FFFFFF', bg: '#F3F4F5', r: '#F3F4F5', h: '#E8E9EB', qa: '#F3F4F5', f: '#E6E7EA', t: '#16171A', s: '#4C5058' },
  black: { p: '#050506', bg: '#000000', r: '#111214', h: '#151619', qa: '#17181B', f: '#222428', t: '#EDEEF0', s: '#CDD0D6' },
  nebula: { p: '#151122', bg: '#0C0916', r: '#211B34', h: '#241E39', qa: '#272140', f: '#31294D', t: '#EDEEF0', s: '#B1ABC4' },
  fjord: { p: '#0F1B22', bg: '#091217', r: '#182A33', h: '#1A2D37', qa: '#1C303A', f: '#243B47', t: '#EDEEF0', s: '#A9B7BF' },
  moss: { p: '#131A14', bg: '#0C110D', r: '#1E2920', h: '#202C23', qa: '#232F26', f: '#2B3A2F', t: '#EDEEF0', s: '#ABB6AD' },
  paper: { p: '#FAF7F0', bg: '#EFEBE3', r: '#F0ECE4', h: '#E7E2D8', qa: '#F0ECE4', f: '#E3DED3', t: '#1C1A16', s: '#4F4B44' },
}
/// The worst that can lie under text on glass: the brightest (or in a light theme the darkest) the background may get, with
/// a chosen row on top. glass.ts keeps every pixel inside it.
export const glassGrounds = { dark: '#3E3E3E', light: '#BEBEBE' }
/// Colours of code: keywords, text, numbers, calls, types and keys. Comments take the dim grey of the theme.
/// Each can be read on every ground that code stands on, also on the green and red of a diff (the test checks it).
export const syntax = {
  dark: { k: '#C3A6FF', s: '#8BD5A0', n: '#F2A65A', f: '#7CB7FF', t: '#E8C574', p: '#6FD3E3' },
  light: { k: '#6B3BC4', s: '#18703F', n: '#9A4700', f: '#1A5BBE', t: '#7E5300', p: '#0A6676' },
}
export const codeGrounds = { dark: ['#192622', '#2B1E1F', '#0B0C0E'], light: ['#EDF8F3', '#FDF1F0', '#FFFFFF'] }
/// Makes a colour lighter or darker until it can be read on all of these grounds.
export function readable(c: string, on: string[], up: boolean, need = 4.5): string {
  const [L, C, h] = lch(c)
  for (let l = L; l >= 0 && l <= 1; l += up ? 0.005 : -0.005) { const x = ofLch([l, C, h]); if (on.every((g) => contrast(x, g) >= need)) return x }
  return up ? '#FFFFFF' : '#000000'
}

/// All colours of one accent in one theme. Pure, so that the test can go through every one.
export function colours(accent: Settings['accent'], isDay: boolean, skin: Skin = isDay ? 'light' : 'dark', glass = false): Record<string, string> {
  const a = palette(accent), g = grounds[skin], under = [g.p, g.bg, g.r, g.h, g.qa, g.f, ...(glass ? [glassGrounds[isDay ? 'light' : 'dark']] : [])]
  const from = lch(palettes.violet['sun-b']), to = lch(a['sun-b']), strong = Math.min(1.05, to[1] / from[1])
  const turned = (c: string) => { const [L, C, h] = lch(c); return ofLch([L, C * strong, h + to[2] - from[2]]) }
  const asDay = (c: string) => (accent === 'violet' ? c : turned(c)), three = (c: string) => rgb(c).join(', ')
  const ion = readable(isDay ? asDay(dayIon) : a.ion, under, !isDay)
  // Selected words keep their own colour, so the ground under them may only take as much colour as they can stand.
  let sel = 0.34
  while (sel > 0.1 && ![g.p, g.bg, g.r, g.qa].every((x) => contrast(g.t, over(ion, sel, x)) >= 4.5 && contrast(g.s, over(ion, sel, x)) >= 4.5)) sel -= 0.02
  const sun = isDay ? Object.entries(day).map(([k, c]) => [k, asDay(c)]) : [['hot', '#FFFFFF'], ['body', '#060609'], ...parts.slice(0, 8).map((k) => [k.slice(4), a[k]])]
  return {
    ...Object.fromEntries(sun.map(([k, c]) => ['--sun-' + k, k === 'hot' || k === 'body' ? c : three(c)])),
    '--logo-0': a['logo-0'], '--logo-1': a['logo-1'], '--logo-2': a['logo-2'], '--logo-3': a['logo-3'], '--on-0': a['on-0'], '--on-1': a['on-1'],
    '--ion': ion, '--sel': `rgba(${three(ion)}, ${sel.toFixed(2)})`,
    // The arrow on the send button.
    '--ink': contrast('#FFFFFF', a['logo-2']) < 3 ? '#17130A' : '#FFFFFF',
  }
}

/// A time in the sidebar and the overview, as you chose it.
export const listTime = (at: string) => (settings.times === 'clock' ? clock(at) : ago(at))

// ---------- on the page

const stack = { chat: "Geist, 'Segoe UI', system-ui, sans-serif", code: "'Geist Mono', Consolas, monospace" }
let drawn = 13
/// Glass is a file of its own, read only when someone wants glass.
let glass: typeof import('./glass') | null = null
export const glassy = () => document.documentElement.dataset.glass !== undefined
/// What the clock setting of this computer says. It is kept, so that the first picture of the next start is right too.
let told: Told = null
export function toldHours(t: Told) { if (t === told) return; told = t; keep.set('hours', t); show(); sSettings.fire() }
export function show() {
  setHours(settings.hours, told)
  const root = document.documentElement, s = settings, was = skinOf()
  if (ui.theme !== s.theme) setTheme(s.theme)
  for (const [k, v] of Object.entries(colours(s.accent, isLight(), skinOf(), glassy()))) root.style.setProperty(k, v)
  for (const [k, v] of Object.entries(syntax[isLight() ? 'light' : 'dark'])) root.style.setProperty('--h' + k, v)
  root.style.setProperty('--chat', s.chat ? `'${s.chat}', ${stack.chat}` : stack.chat)
  root.style.setProperty('--mono', s.code ? `'${s.code}', ${stack.code}` : stack.code)
  // WebKit makes a size in % at least 9 px, and with it every length in rem 9 times too large. It leaves a size in px alone.
  root.style.fontSize = !onWindows() ? `${s.text / 13}px` : s.text === 13 ? '' : `${(6.25 * s.text) / 13}%`
  const put = (k: string, v: string, usual: string) => { if (v === usual) delete root.dataset[k]; else root.dataset[k] = v }
  put('rows', s.rows, 'normal'); put('width', s.width, 'normal'); put('planet', s.planet, 'start'); put('motion', s.motion, 'full'); put('contrast', s.contrast, 'normal'); put('corners', s.corners, 'normal'); put('syntax', s.syntax, 'theme'); put('side', s.sidebar, 'left')
  if (glass) glass.update(); else if (s.glass) void import('./glass').then((m) => { glass = m; m.begin() })
  // Buttons fade from one colour to the next. When everything changes at once, that looks like a flicker.
  if (was !== skinOf()) { root.dataset.still = ''; void root.offsetWidth; delete root.dataset.still }
  // The window measures its text to choose a layout.
  if (s.text !== drawn) { drawn = s.text; dispatchEvent(new Event('resize')) }
}

// ---------- keys

/// Where a key works. The same key can do two things in two places.
type Where = 'any' | 'ask' | 'box' | 'review' | 'overview' | 'side'
export type Binding = { id: string; k: string; where: Where; fixed?: boolean }
const part = (name: string, where: Where, list: [id: string, k: string, fixed?: 1][]) => ({ name, list: list.map(([id, k, fixed]): Binding => ({ id, k, where: where === 'box' && !k.includes('Enter') ? 'any' : where, fixed: !!fixed })) })
/// The one list of keys, in three columns. The names load with Settings in themeset.ts.
export const bindings = [
  [part('Anywhere', 'any', [['next', 'Ctrl J'], ['new', 'Ctrl N'], ['search', 'Ctrl K'], ['find', 'Ctrl F'], ['attach', 'Ctrl U'], ['undo', 'Ctrl Z', 1], ['rename', 'F2'], ['pin', 'Ctrl Shift P'], ['later', 'Ctrl Shift L'], ['archive', 'Ctrl Shift A'], ['last', 'Ctrl Tab'], ['chats', 'Ctrl 1 to Ctrl 9'], ['reopen', 'Ctrl Shift T'], ['back', 'Alt ←'], ['forward', 'Alt →'], ['settings', 'Ctrl ,'], ['keys', 'Ctrl /']]),
    part('When an agent asks', 'ask', [['answer', 'Alt 1 to Alt 4', 1], ['take', 'Enter', 1], ['other', '↑ or ↓', 1]])],
  [part('In a chat', 'box', [['send', 'Enter'], ['line', 'Shift Enter', 1], ['now', 'Ctrl Enter'], ['done', 'Alt Enter'], ['point', '@', 1], ['menu', '/', 1], ['stop', 'Esc', 1], ['mode', 'Alt M'], ['speak', 'Ctrl Shift S'], ['detail', 'Ctrl O'], ['mine', '↑', 1]]),
    part('In the changes', 'review', [['read', 'E'], ['comment', 'C'], ['lines', 'Shift ↓', 1], ['next-file', 'J'], ['prev-file', 'K'], ['next-change', 'N'], ['prev-change', 'P'], ['next-comment', 'Shift N'], ['wrap', 'W'], ['send-back', 'S'], ['merge', 'Ctrl Shift M'], ['undo-merge', 'Z']])],
  [part('Window', 'any', [['side', 'Ctrl B'], ['panel', 'Ctrl Alt B'], ['files', 'Ctrl P'], ['text', 'Ctrl Shift F'], ['editor', 'Ctrl Shift E'], ['term', 'Ctrl `'], ['own', 'Ctrl Shift N'], ['close', 'Ctrl W'], ['part', 'F6'], ['larger', 'Ctrl +'], ['smaller', 'Ctrl −'], ['size', 'Ctrl 0'], ['full', 'F11']]),
    part('In the sidebar', 'side', [['side-fold', '← or →', 1], ['side-more', 'Shift ↓', 1], ['side-del', 'Del', 1]]),
    part('In the overview', 'overview', [['ov-next', 'J', 1], ['ov-prev', 'K', 1], ['ov-answer', '1 to 9', 1], ['ov-open', 'Enter', 1], ['ov-filter', 'F', 1], ['ov-undo', 'Z', 1]])],
]
const shortcuts = bindings.flat().flatMap((p) => p.list)
export const bindingOf = (id: string) => settings.keys[id] ?? shortcuts.find((s) => s.id === id)!.k
export const keyOf = (id: string) => shortcutLabel(bindingOf(id))
/// Whether `k` is one of these keys. "Ctrl 1 to Ctrl 9" is one shortcut for nine of them, which change together.
export const holds = (keys: string, k: string) => { const [a, b] = keys.split(' to '); return keys === k || (!!b && /\d$/.test(k) && k.slice(0, -1) === a.slice(0, -1) && k >= a && k <= b) }
const names: Record<string, string> = { ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓', Escape: 'Esc', ' ': 'Space', '-': '−', '=': '+' }
/// What was pressed, as the words on the keys: "Ctrl Shift M". Empty while only Ctrl, Alt or Shift is down.
export function pressedKeys(e: Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'altKey' | 'shiftKey'>): string {
  if (['Control', 'Alt', 'Shift', 'Meta', 'AltGraph', 'Dead', 'Process', 'Unidentified', 'CapsLock'].includes(e.key)) return ''
  const digit = /^Digit(\d)$/.exec(e.code ?? '')?.[1], k = digit && (e.ctrlKey || e.altKey) ? digit : names[e.key] ?? (e.key.length === 1 ? e.key.toUpperCase() : e.key)
  // Shift is already in a sign such as ? or +.
  const shift = e.shiftKey && (k.length > 1 || !!digit || /[\p{L}←→↑↓]/u.test(k))
  return [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', shift && 'Shift', k].filter(Boolean).join(' ')
}
/// Every screen listens for its own standard keys. When you changed one, your key becomes the standard one before any
/// screen sees it, and the old one does nothing anymore.
function translate(e: KeyboardEvent) {
  if (!e.isTrusted || !Object.keys(settings.keys).length || !remappable(e)) return
  const at = e.target as HTMLElement, box = at.closest?.('.box'), typing = at.closest?.('input,textarea')
  const works = (s: Binding) => s.where === 'any' || (s.where === 'review' && !!document.querySelector('.review') && (!typing || /^(Ctrl|Alt|F\d)/.test(k)))
    // In an empty box Enter takes the selected answer, and that stays so.
    || (s.where === 'box' && !!box && at.tagName === 'TEXTAREA' && ((at as HTMLTextAreaElement).value.trim() !== '' || !!box.querySelector('.chips')))
  const k = pressedKeys(e), all = k ? shortcuts.filter((s) => !s.fixed && works(s)) : []
  const now = all.find((s) => s.id in settings.keys && holds(settings.keys[s.id], k))
  if (!now && (!all.some((s) => holds(s.k, k) && s.id in settings.keys) || all.some((s) => holds(s.k, k) && !(s.id in settings.keys)))) return
  e.stopImmediatePropagation()
  // A freed Enter makes a new line and a freed letter types itself. The rest would reach the browser below the app.
  if (now || /^(Ctrl|Alt) |^F\d/.test(k)) e.preventDefault()
  if (now) {
    const range = now.k.includes(' to '), p = now.k.split(' to ')[0].split(' '), key = range ? k.at(-1)! : p.at(-1)!, was = Object.entries(names).find(([, n]) => n === key && n !== '+')?.[0] ?? (key.length === 1 && !p.includes('Shift') ? key.toLowerCase() : key)
    at.dispatchEvent(remapped(new KeyboardEvent('keydown', { key: was, ctrlKey: p.includes('Ctrl'), altKey: p.includes('Alt'), shiftKey: p.includes('Shift'), repeat: e.repeat, bubbles: true, cancelable: true })))
  }
}
