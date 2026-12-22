/// Every time and date in the app is written here, so that all of them agree.
/// Whether it is 21:52 or 9:52 PM is yours to choose. Automatic does as this computer does, which can differ from its language:
/// an English Windows in the Netherlands says 21:52. Nothing of the screen is here, so that a test can read it.
export type Hours = 'auto' | '12' | '24'
export type Told = '12' | '24' | null

const lang = globalThis.navigator?.language || undefined
/// The words around a date are English. Its order is that of your language: December 21 for Americans, else 21 December.
const english = lang?.startsWith('en') ? lang : 'en-GB'
const make = (o: Intl.DateTimeFormatOptions, l?: string) => new Intl.DateTimeFormat(l, o)
let chosen: Hours = 'auto', told: Told = null
const byLanguage = (): '12' | '24' => (/^h1/.test(make({ hour: 'numeric' }).resolvedOptions().hourCycle ?? '') ? '12' : '24')
export const hoursNow = (): '12' | '24' => (chosen === '12' || chosen === '24' ? chosen : told ?? byLanguage())
/// For a format with more in it. `h23`: with only "24 hours" an American midnight becomes 24:00.
export const hourOptions = (): Intl.DateTimeFormatOptions => (hoursNow() === '12' ? { hour: 'numeric', minute: '2-digit', hourCycle: 'h12' } : { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })
let hm = make(hourOptions())
const short = make({ day: 'numeric', month: 'short' }), long = make({ day: 'numeric', month: 'long' }, english), full = make({ weekday: 'long', day: 'numeric', month: 'long' }, english)
/// What you chose in the settings, and what this computer says. theme.ts calls both, and draws again.
export function setHours(c: Hours, t: Told) { chosen = c; told = t; hm = make(hourOptions()) }

/// Only the time.
export const timeOf = (at: Date | number) => hm.format(at)
/// The same for a time of day, in minutes after midnight.
export const timeAt = (minutes: number) => hm.format(new Date(2000, 0, 1, 0, minutes))
/// 21 Dec, 21 December and Monday 21 December, in the order you know.
export const shortDay = (at: Date | number) => short.format(at)
export const longDay = (at: Date | number) => long.format(at)
export const fullDay = (at: Date | number) => full.format(at)
/// The time, with its day in front when that isn't today.
export const clock = (at: string) => { const d = new Date(at); return d.toDateString() === new Date().toDateString() ? timeOf(d) : `${shortDay(d)}, ${timeOf(d)}` }
/// With the year, for what you see when you point at a time.
export const wholeTime = (at: Date) => at.toLocaleString(undefined, { day: 'numeric', month: 'short', year: 'numeric', ...hourOptions() })
/// The longest time and day this computer writes, such as 12:59 AM and 30 Sept. For a column that has to fit every one of them.
export const longestClock = () => [[0, 12].map((h) => timeOf(new Date(2000, 0, 1, h, 59))), [...Array(12).keys()].map((m) => shortDay(new Date(2000, m, 28)))]
  .map((l) => l.reduce((a, b) => (b.length > a.length ? b : a)))
/// What somebody typed as a time: 9, 9:30, 930, 21.30, 9:30 pm. In minutes after midnight, or null.
export function readTime(s: string): number | null {
  const m = /^\s*(\d{1,2})(?:\s*[:.h]?\s*(\d{2}))?\s*(?:([ap])\.?\s?m?\.?)?\s*$/i.exec(s)
  if (!m) return null
  const half = m[3]?.toLowerCase(), h = half && +m[1] <= 12 ? (+m[1] % 12) + (half === 'p' ? 12 : 0) : +m[1], min = +(m[2] ?? 0)
  return h < 24 && min < 60 && !(half && +m[1] === 0) ? h * 60 + min : null
}
