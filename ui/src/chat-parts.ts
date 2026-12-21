import { createElement, type ReactNode } from 'react'
import type { Opened } from './panel'
import { part, piece } from './part'
import type { Chat } from './store'
import type { Task } from './types'
import { medium, panelWidth, tabs } from './ui'

/// What the first script knows of a chat: where its pieces are, not what is in them. The chat itself (chat.tsx), what reads
/// the panel's files (panel.tsx) and the Markdown (md.tsx) come in files of their own. A chat waits for them before it is
/// drawn (`pieces` in main.tsx). Import those three from here or with `part`, or they are back in the first script.

type P = { task: Task; chat: Chat }
// What chat.tsx and its rows need is asked for with it, instead of after it is read.
export const ChatView = part<{ id: string }>(() => { for (const f of [import('./md'), import('./panel'), import('./kit/more'), import('./rows-read'), import('./pictures'), import('./subagents-open'), import('./pics'), import('./rowview')]) f.catch(() => {}); return import('./chat').then((m) => m.ChatView) })
export const colours = { read: () => import('./md').then((m) => m.colours.read()) }

// Keep the box live on a slow or failed import. Only cache success so retry makes a fresh request.
export const History = {
  list: undefined as typeof import('./chat-history').List | undefined,
  read: () => import('./chat-history').then(m => (History.list = m.List)),
}
// The line of what the agent does, its list of steps, a move that waits and the sheet over the panel.
export const Todo = piece<P>(() => import('./chat-more').then((m) => m.Todo)), Busy = piece<P>(() => import('./chat-more').then((m) => m.Busy))
export const Moving = piece<{ task: Task }>(() => import('./chat-more').then((m) => m.Moving)), Sheet = piece<{ children: ReactNode }>(() => import('./chat-more').then((m) => m.Sheet))
// The messages that wait come in a file of their own, with the other pieces of a chat.
export const Queue = piece<P>(() => import('./queue').then((m) => m.Queue)), Under = piece<{ task: Task }>(() => import('./queue').then((m) => m.Under))
/// The panel itself stands in panelview.tsx. Its place is there before it, so that the chat doesn't become narrower when it comes.
export const Panel = piece<{ task: Task; open: Opened | null; children?: ReactNode }>(() => import('./panelview').then((m) => m.Panel), ({ task }) => (!medium() && (task.lines.files > 0 || tabs.of.has(task.id)) ? createElement('aside', { className: 'panel', style: { width: panelWidth() } }) : null))

// A window handover only copies the composer. Keep dirty rows here until their
// edits are saved, explicitly discarded or recovered after a row replacement.
export const editing = new Map<object, string>()
export const editingQueue = (id: string) => {
  for (const task of editing.values()) if (task === id) return true
  return false
}
