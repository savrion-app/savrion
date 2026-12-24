/// Every time and date in the app is written here, so that all of them agree.
/// Whether it is 21:52 or 9:52 PM is yours to choose. Automatic does as this computer does, which can differ from its language:
/// an English Windows in the Netherlands says 21:52. Nothing of the screen is here, so that a test can read it.
export type Hours = 'auto' | '12' | '24'
export type Told = '12' | '24' | null

export const make = (o: Intl.DateTimeFormatOptions, l?: string) => new Intl.DateTimeFormat(l, o)
let chosen: Hours = 'auto', told: Told = null
const byLanguage = (): '12' | '24' => (/^h1/.test(make({ hour: 'numeric' }).resolvedOptions().hourCycle ?? '') ? '12' : '24')
export const hoursNow = (): '12' | '24' => (chosen === '12' || chosen === '24' ? chosen : told ?? byLanguage())
/// For a format with more in it. `h23`: with only "24 hours" an American midnight becomes 24:00.
export const hourOptions = (): Intl.DateTimeFormatOptions => (hoursNow() === '12' ? { hour: 'numeric', minute: '2-digit', hourCycle: 'h12' } : { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })
let hm = make(hourOptions())
const short = make({ day: 'numeric', month: 'short' })
/// What you chose in the settings, and what this computer says. theme.ts calls both, and draws again.
export function setHours(c: Hours, t: Told) { chosen = c; told = t; hm = make(hourOptions()) }

/// Only the time.
export const timeOf = (at: Date | number) => hm.format(at)
/// 21 Dec, in the order you know.
export const shortDay = (at: Date | number) => short.format(at)
/// The time, with its day in front when that isn't today.
export const clock = (at: string) => { const d = new Date(at); return d.toDateString() === new Date().toDateString() ? timeOf(d) : `${shortDay(d)}, ${timeOf(d)}` }
export { fullDay, longDay, longestClock, readTime, timeAt, timeInBox, wholeTime } from './times-read.ts'
