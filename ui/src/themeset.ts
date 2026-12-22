import { shortcutLabel } from './command'
import { bindings, bindingOf as keyOf, type Binding, holds, settings } from './theme'

/// Only for the pages of Settings and the window with all shortcuts: fonts and keys.

const usual: Record<'chat' | 'code', string[]> = {
  chat: ['Segoe UI', 'Aptos', 'Calibri', 'Verdana', 'Georgia', 'Cambria', 'Inter', 'Atkinson Hyperlegible', 'OpenDyslexic'],
  code: ['Cascadia Code', 'Cascadia Mono', 'Consolas', 'JetBrains Mono', 'Fira Code', 'Source Code Pro', 'Courier New'],
}
/// The fonts of this computer that make sense here. The browser doesn't tell which ones there are, but text in a font
/// that isn't there is exactly as wide as text in the font that takes its place.
export function fonts(kind: 'chat' | 'code'): string[] {
  const c = document.createElement('canvas').getContext('2d')!, wide = (f: string) => { c.font = `40px ${f}`; return c.measureText('mmMwWil10Oo@#').width }
  const plain = ['monospace', 'serif'].map((x) => [x, wide(x)] as const)
  return usual[kind].filter((f) => plain.some(([x, w]) => wide(`'${f}', ${x}`) !== w))
}

export type Shortcut = Binding & { t: string }
const names: Record<string, string> = {
  'next': 'Next task that needs you',
  'new': 'New task',
  'search': 'Search',
  'find': 'Find in the chat or the changes',
  'attach': 'Add photos and files to your message',
  'undo': 'Undo a delete, a merge or an answer',
  'rename': 'Rename the task',
  'pin': 'Pin the task, or take it off the top',
  'later': 'Put the task away until later',
  'archive': 'Archive the task',
  'last': 'Last used task',
  'chats': 'Chat in the sidebar',
  'reopen': 'Open a closed chat again',
  'back': 'Back',
  'forward': 'Forward',
  'settings': 'Settings',
  'keys': 'All shortcuts',
  'answer': 'Choose an answer',
  'take': 'Take the selected answer',
  'other': 'Another answer',
  'send': 'Send, or line up while it works',
  'line': 'New line',
  'now': 'Interrupt and send now',
  'done': 'Send when the task is done',
  'point': 'Point at a file or a folder',
  'menu': 'Everything the box can do, at the start of a message',
  'stop': 'Stop',
  'mode': 'How much may it decide',
  'speak': 'Speak your message: press, or hold while you talk',
  'detail': 'Show steps and thinking',
  'mine': 'Your last message, in an empty box',
  'read': 'Mark file as read',
  'comment': 'Comment',
  'lines': 'Mark more lines for a comment',
  'next-file': 'Next file',
  'prev-file': 'Previous file',
  'next-comment': 'Next comment',
  'next-change': 'Next change',
  'prev-change': 'Previous change',
  'wrap': 'Wrap long lines',
  'send-back': 'Send back',
  'merge': 'Merge, with 10 seconds to undo',
  'undo-merge': 'Undo the merge',
  'side': 'Hide or show the sidebar',
  'panel': 'Hide or show the changes',
  'files': 'Find a file of the task',
  'text': 'Find text in all files of the task',
  'editor': 'Open in editor',
  'term': 'Terminal',
  'own': 'The chat in its own window, or back',
  'close': 'Close the side panel or this chat',
  'part': 'Next part of the window',
  'larger': 'Larger',
  'smaller': 'Smaller',
  'size': 'Normal size',
  'full': 'Full screen',
  'side-fold': 'Fold or open a project',
  'side-more': 'Select more tasks',
  'side-del': 'Delete what is selected',
  'ov-next': 'Next one that needs you',
  'ov-prev': 'The one before',
  'ov-answer': 'Choose an answer',
  'ov-open': 'Open the task',
  'ov-filter': 'Choose which project you see',
  'ov-undo': 'Undo the merge',
}
export const keyList = bindings.map(c => c.map(p => ({ ...p, list: p.list.map((s): Shortcut => ({ ...s, get t() { return s.id === 'done' && settings.enter === 'done' ? 'Send after this step' : names[s.id] } })) })))
export const shortcuts = keyList.flat().flatMap(p => p.list)

/// For the window with all shortcuts: names with the keys they have now.
export const keyTable = () => keyList.map((c) => c.map((p): [string, [string, string][]] => [p.name, p.list.flatMap((s): [string, string][] => (keyOf(s.id) ? [[s.t, keyOf(s.id)]] : []))]))
/// Why these keys can't be used for this, in words. Null: they can.
export function refused(s: Shortcut, k: string, platform = globalThis.navigator?.platform ?? ''): string | null {
  const key = k.split(' ').at(-1)!, strong = /^(Ctrl|Alt) /.test(k) || /^F\d+$/.test(key)
  if (/^Ctrl [ACVXYZ]$/.test(k) || ['Alt F4', 'Alt Tab', 'Alt Space', 'Alt Esc', 'Ctrl Esc', 'Ctrl Shift Esc'].includes(k))
    return /^Win/i.test(platform) ? `Windows uses ${k}` : `Reserved shortcut (${shortcutLabel(k, platform)})`
  if (['Esc', 'Tab', 'Shift Tab', 'Space', 'Shift Enter', '↑', '↓', '←', '→'].includes(k) || /^Alt \d$/.test(k)) return `${shortcutLabel(k, platform)} already has a fixed meaning`
  if (strong || (s.where === 'box' && key === 'Enter') || (s.where === 'review' && key.length === 1)) return null
  return `Add ${shortcutLabel('Ctrl or Alt to it', platform)}`
}
/// What was pressed, as the keys of this shortcut. With one that is for nine numbers, any of them stands for all. Null: it had no number.
export const asKeys = (s: Shortcut, k: string) => !s.k.includes(' to ') ? k : / [1-9]$/.test(k) ? `${k.slice(0, -1)}1 to ${k.slice(0, -1)}9` : null
/// What else these keys do in the same place.
const first = (k: string) => k.split(' to ')[0]
export const sameKeys = (s: Shortcut) => { const k = keyOf(s.id); return k ? shortcuts.filter((o) => o !== s && (holds(keyOf(o.id), first(k)) || holds(k, first(keyOf(o.id)))) && (o.where === s.where || o.where === 'any' || s.where === 'any')) : [] }
