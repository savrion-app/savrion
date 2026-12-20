import type { AutoPlan, AutoRun, Automation, Every, GitHubNews, Starts } from './types'

/// The words of automations, without anything of the screen, so that a test can read them.

export const DAYS = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'] as const
export const hm = (at: number) => `${String(Math.floor(at / 60)).padStart(2, '0')}:${String(at % 60).padStart(2, '0')}`
export const fromHm = (s: string) => { const m = /^(\d{1,2}):(\d{2})/.exec(s); return m && +m[1] < 24 && +m[2] < 60 ? +m[1] * 60 + +m[2] : null }
export const every = (n: number) => (n % 60 ? `${n} minute${n === 1 ? '' : 's'}` : n === 60 ? 'hour' : `${n / 60} hours`)
const th = (n: number) => `${n}${n % 100 > 10 && n % 100 < 14 ? 'th' : ['th', 'st', 'nd', 'rd'][n % 10] ?? 'th'}`
const list = (l: string[]) => (l.length < 2 ? l.join('') : `${l.slice(0, -1).join(', ')} and ${l.at(-1)}`)
/// Every so often it can start, in minutes. They all fit in a day, so that it starts at the same times each day.
export const OFTEN = [1, 2, 5, 10, 15, 20, 30, 60, 120, 180, 240, 360, 480, 720]

/// What follows "Every": "Monday at 08:00", "15 minutes on weekdays".
export function time(e: Every): string {
  switch (e.is) {
    case 'day': return `day at ${hm(e.at)}`
    case 'weekdays': return `weekday at ${hm(e.at)}`
    case 'week': return `${list([...e.days].sort().map((d) => DAYS[d]))} at ${hm(e.at)}`
    case 'month': return `month on the ${th(e.day)} at ${hm(e.at)}`
    case 'minutes': return every(e.minutes) + (e.weekdays ? ' on weekdays' : '')
  }
}
/// The word before the choice, and the choice itself, so that together they are the beginning of a sentence.
export function starts(s: Starts): [string, string] {
  switch (s.on) {
    case 'hand': return ['When', 'I press Run now']
    case 'time': return ['Every', time(s.every)]
    case 'files': return ['When', s.only ? s.only.includes('*') ? `${s.only} files change` : /\.\w+$/.test(s.only) ? `${s.only} changes` : `something in ${s.only} changes` : 'files change']
    case 'task': return ['When', s.merged ? 'a task is merged' : 'a task is done']
    case 'github': {
      const e = s.event
      return e.is === 'issue' ? ['For every', e.label ? `new issue with the label ${e.label}` : 'new issue'] : e.is === 'pull' ? ['For every', 'new pull request'] : e.is === 'talk' ? ['For every', 'comment or review on my pull requests'] : ['When', `a check fails on ${e.branch ?? 'the main branch'}`]
    }
  }
}
export const whole = (s: Starts) => (s.on === 'hand' ? 'Only by hand' : starts(s).join(' '))

/// "For every new issue with the label bug, …". A label and a branch keep their capitals.
function readGitHub(s: string): Starts | null {
  const on = (event: Extract<Starts, { on: 'github' }>['event']): Starts => ({ on: 'github', event, anyone: false })
  const many = '(?:for |on |when |whenever |after )?(?:every|each|a|an|any)', issue = new RegExp(`\\b${many} (?:new )?issue\\b(.*)`, 'i').exec(s)
  if (issue && /\bnew issue\b|\bissue (?:is|gets) (?:opened|made|created)\b/i.test(s)) return on({ is: 'issue', label: /^ (?:that (?:has|gets) |with )(?:the |a )?label (?:“([^”]+)”|"([^"]+)"|([^\s,.]+))/i.exec(issue[1])?.slice(1).find(Boolean) ?? null })
  if (/\b(?:comment|review)s? (?:or (?:comment|review)s? )?on (?:my|one of my|any of my) pull requests?\b/i.test(s)) return on({ is: 'talk' })
  if (new RegExp(`\\b${many} new pull request\\b|\\bpull request (?:is|gets) (?:opened|made|created)\\b`, 'i').test(s)) return on({ is: 'pull' })
  const ci = /\b(?:when|whenever|every time|each time|after) (?:a check|the checks?|checks|ci|the build) fails?\b(?: on (?:the )?(?:branch )?([\w./-]*\w))?/i.exec(s)
  return ci ? on({ is: 'check', branch: !ci[1] || /^(?:main branch|main|it)$/i.test(ci[1]) ? null : ci[1] }) : null
}

/// What you wrote already says when: "Every Friday at four, write down…". Only clear words count, and you see what came of it
/// before anything is switched on. Null: it says nothing about a time.
export function readStarts(text: string): Starts | null {
  const s = ' ' + text.toLowerCase().replace(/\s+/g, ' ') + ' '
  const numbers = ['zero', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten', 'eleven', 'twelve'], num = (w: string) => (numbers.includes(w) ? numbers.indexOf(w) : +w)
  const often = /\bevery (?:(\d+|[a-z]+) )?(minute|hour)s?\b/.exec(s)
  if (often) {
    const n = often[1] ? num(often[1]) : 1, minutes = n * (often[2] === 'hour' ? 60 : 1)
    return Number.isInteger(minutes) && minutes > 0 && 1440 % minutes === 0 ? { on: 'time', every: { is: 'minutes', minutes, weekdays: /\bweekdays?\b/.test(s) } } : null
  }
  const hub = readGitHub(text.replace(/\s+/g, ' '))
  if (hub) return hub
  if (/\b(when|after|every time|each time) (a|the|any|every|each) task (is|gets) merged\b/.test(s)) return { on: 'task', merged: true }
  if (/\b(when|after|every time|each time) (a|the|any|every|each) task (is (done|ready|finished)|finishes|ends)\b/.test(s)) return { on: 'task', merged: false }
  const clock = / at (\d{1,2}|[a-z]+)(?::(\d{2}))? ?(am|pm|o.clock)?\b/.exec(s)
  let at: number | null = / at (noon|midday)\b/.test(s) ? 720 : / at midnight\b/.test(s) ? 0 : null
  if (at === null && clock) {
    let h = num(clock[1]); const m = +(clock[2] ?? 0)
    // "At four" is in the afternoon for nearly everyone, and 04:00 is written with a zero.
    if (clock[3] === 'pm' ? h < 12 : clock[3] !== 'am' && !clock[1].startsWith('0') && h > 0 && h < 7) h += 12
    if (clock[3] === 'am' && h === 12) h = 0
    if (h < 24 && m < 60) at = h * 60 + m
  }
  const when = at ?? (/\b(evening|end of the day)\b/.test(s) ? 18 * 60 : /\b(night|nightly)\b/.test(s) ? 2 * 60 : /\bafternoon\b/.test(s) ? 14 * 60 : 8 * 60)
  const said = /\b(every|each|on) ([a-z, ]+)/.exec(s)?.[2] ?? '', days = DAYS.flatMap((d, i) => (new RegExp(`\\b${d.toLowerCase()}s\\b`).test(s) || new RegExp(`^([a-z]+days?(, | and |, and ))*${d.toLowerCase()}\\b`).test(said) ? [i] : []))
  if (days.length) return { on: 'time', every: { is: 'week', days, at: when } }
  if (/\b(every|each) (week|work|working )days?\b|\b(on )(week|work)days\b/.test(s)) return { on: 'time', every: { is: 'weekdays', at: when } }
  if (/\b(monthly|every month|each month)\b/.test(s)) return { on: 'time', every: { is: 'month', day: 1, at: when } }
  if (/\b(weekly|every week|each week)\b/.test(s)) return { on: 'time', every: { is: 'week', days: [0], at: when } }
  if (/\b(daily|nightly|(every|each) (day|morning|evening|night|afternoon))\b/.test(s)) return { on: 'time', every: { is: 'day', at: when } }
  return null
}
/// A short name from the instruction, without the part that says when.
export function nameOf(text: string) {
  const line = text.trim().split(/[\n.!?]/)[0].replace(/^\s*(every|each|when|after|on)\b[^,]*,\s*/i, '').trim(), all = line || text.trim().split('\n')[0]
  const cut = all.length > 48 ? all.slice(0, 48).replace(/\s+\S*$/, '') : all
  return cut.charAt(0).toUpperCase() + cut.slice(1)
}

const dayName = new Intl.DateTimeFormat('en', { weekday: 'long' }), date = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'long' }), short = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short' }), clock = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit' })
/// How many days on the calendar lie between them, also when one of those days has 23 or 25 hours.
const apart = (a: Date, b: Date) => Math.round((Date.UTC(b.getFullYear(), b.getMonth(), b.getDate()) - Date.UTC(a.getFullYear(), a.getMonth(), a.getDate())) / 864e5)
export const hour = (at: string) => clock.format(new Date(at))
/// "today", "tomorrow", "Friday", or with the date when it's further away.
export function day(at: string, now = new Date()) {
  const d = new Date(at), n = apart(now, d)
  return n === 0 ? 'today' : n === 1 ? 'tomorrow' : n === -1 ? 'yesterday' : n > 1 && n < 7 ? dayName.format(d) : n > 0 ? `${dayName.format(d)} ${date.format(d)}` : short.format(d)
}
export function far(at: string, now = new Date()) {
  const n = apart(now, new Date(at)), m = Math.round((Date.parse(at) - now.getTime()) / 6e4), h = Math.round(m / 60)
  return n > 1 ? `in ${n} days` : m < 1 ? 'any moment now' : m < 60 ? `in ${m} ${m === 1 ? 'minute' : 'minutes'}` : `in ${h} ${h === 1 ? 'hour' : 'hours'}`
}
/// In a list: today only the time, before that the day too.
export const listed = (at: string, now = new Date()) => { const n = apart(now, new Date(at)); return n === 0 ? hour(at) : n === -1 ? `Yesterday ${hour(at)}` : `${short.format(new Date(at))}, ${hour(at)}` }
/// The next time, as short as it can be.
export const soon = (at: string, now = new Date()) => { const n = apart(now, new Date(at)); return n === 0 ? hour(at) : n === 1 ? 'tomorrow' : short.format(new Date(at)) }

export const limitWords = (p: AutoPlan) => [p.limit.minutes && `${p.limit.minutes} ${p.limit.minutes === 1 ? 'minute' : 'minutes'}`, p.limit.percent && `${p.limit.percent}% of the plan`].filter(Boolean).join(' or ') || 'no limit'
/// Why this run started.
export function whyWords(r: AutoRun) {
  const w = r.why
  if (w.is === 'github') {
    const on = `${w.what === 'issue' ? 'issue' : 'pull request'} #${w.number}, “${w.title}”`
    const what = { issue: `${on}, by ${w.by}`, pull: `${on}, by ${w.by}`, comment: `what ${w.by} wrote on ${on}`, review: `the review of ${w.by} on ${on}`, check: `${w.title}, which failed on ${w.by}` } satisfies Record<GitHubNews, string>
    return `${w.tried ? 'You tried it on' : 'It started because of'} ${what[w.what]}`
  }
  return w.is === 'hand' ? 'You started it' : w.is === 'time' ? 'It started because it was time' : w.is === 'task' ? `It started because “${w.title}” ${w.merged ? 'was merged' : 'was done'}` : `It started because ${w.files[0]}${w.count > 1 ? ` and ${w.count - 1} more` : ''} changed`
}
const small = (s: string) => s.startsWith('Savrion') ? s : s.charAt(0).toLowerCase() + s.slice(1)
export const lateWords = (r: AutoRun) => (r.late ? `late: ${small(r.late.why)}` : '')
export const used = (r: AutoRun) => (r.used === null ? '' : r.used > 0 && r.used < 1 ? '<1%' : `${Math.round(r.used)}%`)
/// It went wrong, and nobody did something about it yet.
export const broken = (a: Automation) => !!a.paused || (a.on && a.fails > 0)
/// What stands in the list behind an automation: what goes on now, or else how the last run went.
/// What its agent couldn't do without you, in a few words. Empty: nothing.
export function leftWords(r?: AutoRun | null) {
  const n = r?.comments.filter((c) => c.state === 'draft' || c.state === 'unsure').length ?? 0
  return [r?.left.length && `${r.left.length} left for you`, n && `${n} ${n === 1 ? 'comment waits' : 'comments wait'}`].filter(Boolean).join(', ')
}
export function state(a: Automation): { sign: 'work' | 'ask' | 'fail' | 'pause' | null; text: string; at: string | null } {
  const r = a.running, last = a.runs.at(-1)
  if (r) return r.state === 'waiting' ? { sign: 'ask', text: r.text || 'Waits for your answer', at: r.began } : { sign: 'work', text: r.state === 'looking' ? 'Looks if there is work' : 'Works', at: r.began }
  if (a.paused) return { sign: 'fail', text: a.paused, at: last?.ended ?? null }
  if (!last) return { sign: null, text: 'No runs yet', at: null }
  return { sign: last.state === 'failed' ? 'fail' : last.state === 'stopped' ? 'pause' : null, text: (a.fails > 1 && last.state === 'failed' ? `Failed ${a.fails} times in a row. ` : '') + last.text, at: last.ended }
}

/// What an automation may do, as the end of "Allowed to …", and the longer words for its tooltip.
export const allowedWords: Record<AutoPlan['setting'], [string, string]> = {
  on_its_own: ['do anything', 'Full access: works without asking, and can run anything on this computer'],
  automatic: ['safe steps', 'Automatic: asks before something risky or outside its folder'],
  ask_me: ['ask, then act', 'Ask me: asks before every edit and command, so a run waits for you'],
  plan_first: ['read and plan', 'Plan first: only reads, then shows you a plan'],
}
/// The Next column. A time when it starts at a time, otherwise what starts it, so that it is never empty.
export function nextWords(a: Automation, now = new Date()): { text: string; title: string } {
  const s = a.plan.starts
  if (a.running) return { text: 'runs now', title: 'It runs now' }
  if (!a.on) return { text: 'off', title: 'It is off. Switch it on and it starts again' }
  if (s.on === 'hand') return { text: 'by hand', title: 'Only when you press Run now' }
  if (s.on === 'time') return a.next ? { text: soon(a.next, now), title: `Starts ${listed(a.next, now)}` } : { text: '', title: '' }
  return { text: 'on change', title: `Starts ${whole(s).replace(/^\w/, (x) => x.toLowerCase())}` }
}
