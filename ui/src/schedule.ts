import type { Hold } from './prompt'
// With .ts: the test reads this file without the bundler.
import { hourOptions } from './times.ts'
import type { AgentInfo, Queued, Task } from './types'

// Date picks the first occurrence of a repeated hour. Look for its other offset too.
function repeated(d: Date, direction: number) {
  const other = new Date(+d + direction * 86400000).getTimezoneOffset()
  const shift = other - d.getTimezoneOffset()
  if (!shift) return null
  const second = new Date(+d + shift * 60000)
  return second.getTimezoneOffset() === other ? second : null
}

export function nextLocal(hm: string, now = Date.now()) {
  if (!/^([01]\d|2[0-3]):[0-5]\d$/.test(hm)) return null
  const [h, m] = hm.split(':').map(Number), today = new Date(now)
  for (const days of [0, 1]) {
    const d = new Date(today.getFullYear(), today.getMonth(), today.getDate() + days, h, m)
    if (d.getDay() !== (today.getDay() + days) % 7 || d.getHours() !== h || d.getMinutes() !== m) {
      if (days || h * 60 + m > today.getHours() * 60 + today.getMinutes()) return null
      continue
    }
    if (+d > now) return d
    const second = repeated(d, 1)
    if (second && +second > now) return second
  }
  return null
}

// Use the laptop's current zone. Add an offset only where the same time occurs twice.
export function localTime(d: Date, date?: 'medium' | 'full') {
  const offset = repeated(d, 1) || repeated(d, -1) ? 'shortOffset' : undefined
  const showDay = date || d.toDateString() !== new Date().toDateString()
  return d.toLocaleString(undefined, {
    weekday: date === 'full' ? 'long' : undefined, year: date ? 'numeric' : undefined,
    month: showDay ? 'short' : undefined, day: showDay ? 'numeric' : undefined,
    ...hourOptions(), timeZoneName: offset,
  })
}
export function holdLabel(hold: Hold) {
  if (!hold.until || hold.limit || !Number.isFinite(Date.parse(hold.until))) return hold.t
  return (hold.t.startsWith('Review') ? 'Review at ' : 'Goes at ') + localTime(new Date(hold.until))
}
export function reviewState(state: Task['state'], review: boolean) {
  if (state === 'working' || state === 'starting' || state === 'question') return 'busy'
  return review && (state === 'stopped' || state === 'failed') ? 'uncertain' : 'normal'
}

// An empty catalog belongs to that account too. Only the usual account uses agent.models.
export const accountInfo = (agent: AgentInfo | undefined, account: string) =>
  account ? agent?.accounts?.find(a => a.id === account) : agent

export function firstModel(agent: AgentInfo | undefined, account: string, selected: string | null, fallback: string | null) {
  const models = accountInfo(agent, account)?.models ?? []
  const pick = (id: string | null) => models.find(m => id ? m.id === id : m.default)
  return pick(selected) ?? pick(fallback) ?? pick(null)
}

// A clock time chosen in a chat is independent of an account's usage limits.
export const forLimit = (q: Queued, name: string) => !q.schedule && !!q.until && q.limit === name
// Settings add chat events but leave the initial state timestamp unchanged.
// Imported chats may also have identical dates, even after an answer.
export const unanswered = (t: Task) => t.state === 'answered' && !t.put?.from &&
  (t.seq === 0 || (!!t.created && t.since === t.created))
export const firstSchedule = (t: Task) => t.state === 'answered' ? t.queue.find(q => q.schedule)?.schedule : undefined
export const firstTime = (t: Task) => firstSchedule(t)?.at ?? null

export const scheduleLabel = (review: boolean, due: boolean, time: string) =>
  due ? review ? 'Review needed' : 'Still waiting' : (review ? 'Review at ' : 'Goes at ') + time

export type Draft = { helper?: import('./helper-model').Helper; text: string; files: string[]; texts: Record<string, string>; born: string | null }
type Storage = { get<T>(key: string, fallback: T): T; set(key: string, value: unknown): boolean }
const key = 'draft:scheduled-new', legacy = ['', ':files', ':texts', ':born', ':hold'].map(s => 'draft:new' + s)
type Saved = { draft: Draft; hold: Hold | null; moving?: Record<string, unknown> }
const unreadable = { draft: null, hold: null, moving: undefined }
// keep.get treats a read error as an absent key. Here that could overwrite an existing draft.
export const scheduledStorage = {
  get<T>(k: string, fallback: T): T {
    const raw = localStorage.getItem(k)
    if (raw === null) return fallback
    const value = JSON.parse(raw)
    if (value === null) throw Error('Empty draft record')
    return value
  },
  set(k: string, value: unknown) {
    try { if (value === null) localStorage.removeItem(k); else localStorage.setItem(k, JSON.stringify(value)); return true } catch { return false }
  },
}
// Keep the words and time together. An older window reads draft:new as an immediate send.
export function scheduledDraft(keep: Storage) {
  try {
    const saved = keep.get<Saved | null>(key, null)
    if (saved === null) return null
    const { draft: d, hold, moving } = saved
    if (!d || typeof d.text !== 'string' || !Array.isArray(d.files) || d.files.some(f => typeof f !== 'string') ||
      !d.texts || typeof d.texts !== 'object' || Array.isArray(d.texts) || Object.values(d.texts).some(t => typeof t !== 'string') ||
      d.helper !== undefined && (typeof d.helper?.id !== 'string' || !d.helper.id.trim() ||
        typeof d.helper.version !== 'string' || !d.helper.version.trim()) ||
      d.born !== null && typeof d.born !== 'string' || hold !== null && (typeof hold?.until !== 'string' || typeof hold.t !== 'string') ||
      moving !== undefined && (!moving || typeof moving !== 'object' || Array.isArray(moving) || Object.keys(moving).some(k => !legacy.includes(k)))) return unreadable
    return saved
  } catch { return unreadable }
}
// The words of a record this version can't read, or the raw record when no words are found.
export function damagedWords(raw: string) {
  try {
    const d = JSON.parse(raw)?.draft
    const text = typeof d?.text === 'string' ? d.text : ''
    const files: string[] = Array.isArray(d?.files) ? d.files.filter((f: unknown) => typeof f === 'string') : []
    if (text.trim() || files.length) return { text, files }
  } catch { /* keep the raw record below */ }
  return { text: raw, files: [] }
}
// A damaged record refuses every save, so New task could never save again.
// Hand its words to `rescue` first, then clear only that exact record.
// A storage read error is not damage: then nothing is moved or cleared.
export function setAsideDamaged(rescue: (words: { text: string; files: string[] }) => boolean, store: Pick<globalThis.Storage, 'getItem' | 'removeItem'> = localStorage) {
  try {
    const raw = store.getItem(key)
    if (raw === null) return true
    const readable = scheduledDraft({ get: () => { const v = JSON.parse(raw); if (v === null) throw Error(); return v }, set: () => false })
    if (readable?.draft) return true
    if (!rescue(damagedWords(raw))) return false
    if (store.getItem(key) === raw) store.removeItem(key)
    return store.getItem(key) !== raw
  } catch { return false }
}
export function saveScheduled(keep: Storage, draft: Draft, hold: Hold | null) {
  const saved = scheduledDraft(keep)
  if (saved && !saved.draft) return false
  if (!saved && !hold) return false
  const write = (moving?: Saved['moving']) => keep.set(key, { draft, hold, moving }) || keep.set(key, { draft: { ...draft, texts: {} }, hold, moving })
  try {
    let moving = saved?.moving
    if (!saved) {
      moving = {}
      for (const k of legacy) {
        const value = keep.get<unknown>(k, null)
        if (value !== null) moving[k] = value
      }
      if (Object.keys(moving).length && !write(moving)) return false
    }
    // Retry an interrupted migration. Do not remove anything a different window has since changed.
    if (moving) for (const [k, old] of Object.entries(moving)) {
      const current = keep.get(k, null)
      if (current !== null && JSON.stringify(current) === JSON.stringify(old) && !keep.set(k, null)) return false
    }
    if (!hold && !draft.text && !draft.files.length) return keep.set(key, null)
    return write()
  } catch { return false }
}
