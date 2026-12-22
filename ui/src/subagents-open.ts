import { type Chat, chatOf, subChat } from './store'
import type { Id, Task } from './types'
import { medium, set, sUi, ui } from './ui'

/// What is open of the subagents. Small, because the chat always needs it; the rest comes when there are any.

/// Per task: whether the list lies over the panel, which one is open in it, and whose chat stands in the place of the main one.
/// `aside`: questions on the side lie over the panel (aside.tsx).
type Open = { list: boolean; aside: boolean; row: Id | null; chat: Id | null }
const none: Open = { list: false, aside: false, row: null, chat: null }, opened = new Map<Id, Open>()
export const openOf = (task: Id) => opened.get(task) ?? none
const put = (task: Id, o: Partial<Open>) => { opened.set(task, { ...openOf(task), ...o }); sUi.fire() }
export function showSubs(task: Id, row?: Id) {
  put(task, { list: true, aside: false, ...(row ? { row } : {}) })
  panel()
}
const panel = () => { if (medium()) set('over', 'panel'); else if (!ui.panel) set('panel', true) }
export function showAside(task: Id, on = true) { put(task, { aside: on, ...(on && { list: false }) }); if (on) panel() }
export const hideSubs = (task: Id) => put(task, { list: false })
export const openRow = (task: Id, row: Id | null) => put(task, { row })
export function openChat(task: Id, chat: Id | null) { put(task, { chat }); if (medium() && ui.over) set('over', null) }
/// The chat that is on the screen: the one of the task, or of one of its subagents.
export const chatShown = (t: Task): Chat => { const c = openOf(t.id).chat; return c ? subChat(t, c) : chatOf(t) }
