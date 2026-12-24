import { keep, shell, Signal, world } from './store'
import type { Id } from './types'

/// What has to be known of the browser tab before its own file is read: which links open there, and which tasks have one.

/// What a page was last, so that it comes back there: an address, or an html file of the project.
export type At = { url?: string; path?: string }
export const sWeb = new Signal()
export const known = () => keep.get<Record<Id, At>>('web', {})
export const setLast = (task: Id, at: At) => { const all = Object.fromEntries(Object.entries(known()).filter(([id]) => world.tasks.has(id))); keep.set('web', { ...all, [task]: at }) }

/// Tasks whose agent used the page since the window opened. Beside a chat that has nothing else to show, that page stands.
export const agentAt = new Set<Id>()
/// An agent opened a page in the tab of its task, also when nobody ever looked there. From then on the tab is there for you.
export const hearPages = () => shell()?.onBrowser?.((h) => { if (h.is === 'agent') { agentAt.add(h.task); setLast(h.task, h.file ? { path: h.file } : { url: h.url }); sWeb.fire() } })
export { hasSite, isLocal, lastAt, openHere, openLink, sites, wanted } from './browse-open'
