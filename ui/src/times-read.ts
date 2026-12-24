import { hourOptions, hoursNow, make, shortDay, timeOf } from './times.ts'

/// The times and dates that the first screen doesn't write, and reading one that somebody typed. times.ts still gives them on.

/// The words around a date are English. Its order is that of your language: December 21 for Americans, else 21 December.
const lang = globalThis.navigator?.language || undefined, english = lang?.startsWith('en') ? lang : 'en-GB'
/// The same for a time of day, in minutes after midnight.
export const timeAt = (minutes: number) => timeOf(new Date(2000, 0, 1, 0, minutes))
/// 21 December and Monday 21 December, in the order you know.
let long: Intl.DateTimeFormat | undefined, full: Intl.DateTimeFormat | undefined
export const longDay = (at: Date | number) => (long ??= make({ day: 'numeric', month: 'long' }, english)).format(at)
export const fullDay = (at: Date | number) => (full ??= make({ weekday: 'long', day: 'numeric', month: 'long' }, english)).format(at)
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
