import { keep, shell, Signal, world } from './store'
import type { Id, Task } from './types'
import { openTab, view } from './ui'

/// What has to be known of the browser tab before its own file is read: which links open there, and which tasks have one.

/// On this computer. The window judges it again and lets nothing else in.
export function isLocal(url: string): boolean {
  try {
    const u = new URL(url), h = u.hostname
    return /^https?:$/.test(u.protocol) && !u.username && !u.password && (h === 'localhost' || h.endsWith('.localhost') || h === '[::1]' || /^127(\.\d+){3}$/.test(h))
  } catch { return false }
}
/// A program that listens everywhere says 0.0.0.0, which is no address to go to.
const tidy = (url: string) => url.replace(/^(https?:\/\/)(0\.0\.0\.0|\[::\])(?=[:/]|$)/i, '$1localhost')

/// What a page was last, so that it comes back there: an address, or an html file of the project.
export type At = { url?: string; path?: string }
/// Asked from outside the tab, such as by a link in the chat.
export const wanted = new Map<Id, At & { n: number }>()
export const sWeb = new Signal()
const known = () => keep.get<Record<Id, At>>('web', {})
export const lastAt = (task: Id): At | undefined => known()[task]
export const setLast = (task: Id, at: At) => { const all = Object.fromEntries(Object.entries(known()).filter(([id]) => world.tasks.has(id))); keep.set('web', { ...all, [task]: at }) }

/// Opens it in the browser tab next to the open chat. False: it doesn't belong there, or there is no such tab here.
export function openHere(at: string | { path: string }): boolean {
  const v = view(), what = typeof at === 'string' ? { url: tidy(at) } : at
  if (!('task' in v) || !shell()?.browser || ('url' in what && !isLocal(what.url))) return false
  wanted.set(v.task, { ...what, n: performance.now() }); sWeb.fire(); openTab('web'); return true
}
/// A website: one of this computer in the browser tab, any other one in the user's own browser.
export const openLink = (url: string) => { if (!openHere(url)) shell()?.openUrl(tidy(url)) }

/// Tasks whose agent used the page since the window opened. Beside a chat that has nothing else to show, that page stands.
export const agentAt = new Set<Id>()
/// An agent opened a page in the tab of its task, also when nobody ever looked there. From then on the tab is there for you.
export const hearPages = () => shell()?.onBrowser?.((h) => { if (h.is === 'agent') { agentAt.add(h.task); setLast(h.task, h.file ? { path: h.file } : { url: h.url }); sWeb.fire() } })

/// The html files that a project has and the website in it, once they were looked up.
export const sites = new Map<Id, string[]>()
/// Whether there is something to show: a website that runs or ran, a page that was open here, or an html file.
export const hasSite = (t: Task) => !!shell()?.browser && (wanted.has(t.id) || !!lastAt(t.id) || !!t.programs?.some((p) => p.address) || !!sites.get(t.id)?.length)
