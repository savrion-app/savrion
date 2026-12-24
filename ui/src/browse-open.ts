import { type At, known, sWeb } from './browse'
import { shell } from './store'
import type { Id, Task } from './types'
import { openTab, view } from './ui'

/// Which links open in the browser tab, and whether a task has something for it. Asked by a chat; browse.ts still gives these on.

/// On this computer. The window judges it again and lets nothing else in.
export function isLocal(url: string): boolean {
  try {
    const u = new URL(url), h = u.hostname
    return /^https?:$/.test(u.protocol) && !u.username && !u.password && (h === 'localhost' || h.endsWith('.localhost') || h === '[::1]' || /^127(\.\d+){3}$/.test(h))
  } catch { return false }
}
/// A program that listens everywhere says 0.0.0.0, which is no address to go to.
const tidy = (url: string) => url.replace(/^(https?:\/\/)(0\.0\.0\.0|\[::\])(?=[:/]|$)/i, '$1localhost')

/// Asked from outside the tab, such as by a link in the chat.
export const wanted = new Map<Id, At & { n: number }>()
export const lastAt = (task: Id): At | undefined => known()[task]
/// Opens it in the browser tab next to the open chat. False: it doesn't belong there, or there is no such tab here.
export function openHere(at: string | { path: string }): boolean {
  const v = view(), what = typeof at === 'string' ? { url: tidy(at) } : at
  if (!('task' in v) || !shell()?.browser || ('url' in what && !isLocal(what.url))) return false
  wanted.set(v.task, { ...what, n: performance.now() }); sWeb.fire(); openTab('web'); return true
}
/// A website: one of this computer in the browser tab, any other one in the user's own browser.
export const openLink = (url: string) => { if (!openHere(url)) shell()?.openUrl(tidy(url)) }

/// The html files that a project has and the website in it, once they were looked up.
export const sites = new Map<Id, string[]>()
/// Whether there is something to show: a website that runs or ran, a page that was open here, or an html file.
export const hasSite = (t: Task) => !!shell()?.browser && (wanted.has(t.id) || !!lastAt(t.id) || !!t.programs?.some((p) => p.address) || !!sites.get(t.id)?.length)
