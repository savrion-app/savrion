import { keyList, keyOf, type Shortcut, shortcuts } from './theme'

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

/// For the window with all shortcuts: names with the keys they have now.
export const keyTable = () => keyList.map((c) => c.map((p): [string, [string, string][]] => [p.name, p.list.flatMap((s): [string, string][] => (keyOf(s.id) ? [[s.t, keyOf(s.id)]] : []))]))
/// Why these keys can't be used for this, in words. Null: they can.
export function refused(s: Shortcut, k: string): string | null {
  const key = k.split(' ').at(-1)!, strong = /^(Ctrl|Alt) /.test(k) || /^F\d+$/.test(key)
  if (/^Ctrl [ACVXYZ]$/.test(k) || ['Alt F4', 'Alt Tab', 'Alt Space', 'Alt Esc', 'Ctrl Esc', 'Ctrl Shift Esc'].includes(k)) return `Windows uses ${k}`
  if (['Esc', 'Tab', 'Shift Tab', 'Space', 'Shift Enter', '↑', '↓', '←', '→'].includes(k) || /^Alt \d$/.test(k)) return `${k} already has a fixed meaning`
  if (strong || (s.where === 'box' && key === 'Enter') || (s.where === 'review' && key.length === 1)) return null
  return 'Add Ctrl or Alt to it'
}
/// What else these keys do in the same place.
export const sameKeys = (s: Shortcut) => { const k = keyOf(s.id); return k ? shortcuts.filter((o) => o !== s && keyOf(o.id) === k && (o.where === s.where || o.where === 'any' || s.where === 'any')) : [] }
