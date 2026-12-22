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
/// The same time in a box you can change: always as 9:05 PM or 21:05, so that it can be read back whatever your language is.
export const timeInBox = (minutes: number) => make(hourOptions(), hoursNow() === '12' ? 'en-US' : 'en-GB').format(new Date(2000, 0, 1, 0, minutes)).replace(/\s/g, ' ')
/// The words a language has for the parts of a day, with the hours each stands for, and what else it writes around a time.
const words = new Map<string, { day: [string, number[]][]; rest: string[] }>()
function wordsOf(l: string) {
  const day = new Map<string, number[]>(), rest = new Set<string>()
  for (const hourCycle of ['h12', 'h23'] as const) for (let h = 0; h < 24; h++) for (const p of make({ hour: 'numeric', minute: '2-digit', hourCycle }, l).formatToParts(new Date(2000, 0, 1, h))) {
    const v = plain(p.value).trim()
    if (p.type === 'dayPeriod') day.set(v, [...day.get(v) ?? [], h]); else if (p.type === 'literal' && /\p{L}/u.test(v)) rest.add(v)
  }
  return { day: [...day].sort(([a], [b]) => b.length - a.length), rest: [...rest] }
}
/// Digits of every script as ours, without the marks that only set the direction.
const plain = (s: string) => s.normalize('NFKC').toLowerCase().replace(/\p{Cf}/gu, '').replace(/\p{Nd}/gu, (c) => { const n = c.codePointAt(0)!; let d = 0; while (/\p{Nd}/u.test(String.fromCodePoint(n - d - 1))) d++; return String(d % 10) })
/// What somebody typed as a time: 9, 9:30, 930, 21.30, 9:30 pm, and the way their own language writes it. In minutes after midnight, or null.
export function readTime(typed: string, l = lang ?? 'en'): number | null {
  let s = plain(typed), hours: number[] | undefined
  const own = words.get(l) ?? words.set(l, wordsOf(l)).get(l)!
  for (const [w, h] of own.day) if (w && s.includes(w)) { s = s.replace(w, ' '); hours = h; break }
  for (const w of own.rest) s = s.replace(w, ' ')
  const m = /^\s*(\d{1,2})(?:\s*[:.h]?\s*(\d{2}))?\s*(?:([ap])\.?\s?m?\.?)?\s*$/.exec(s)
  if (!m) return null
  if (m[3]) hours = Array.from({ length: 12 }, (_, i) => i + (m[3] === 'p' ? 12 : 0))
  // 9 in the evening is 21. More than 12 says it by itself.
  const n = +m[1], h = !hours || n > 12 ? n : n ? hours.find((x) => x % 12 === n % 12) : undefined, min = +(m[2] ?? 0)
  return h !== undefined && h < 24 && min < 60 ? h * 60 + min : null
}
