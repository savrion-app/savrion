import { composing, mac, system, terminalShortcut } from './command.ts'

/// What a key does in the terminal. Only read with the terminal; command.ts still gives it on.
export function terminalAction(e: KeyboardEvent, selected: boolean, platform = system()) {
  if (terminalShortcut(e, platform)) return 'host'
  if (e.defaultPrevented || composing(e) || e.altKey) return 'shell'
  // The app's layout translation skips terminals. Resolve local shortcuts without changing shell input.
  const letter = /^Key([A-Z])$/.exec(e.code)?.[1]
  const other = letter && (e.key === 'Unidentified' || (/^\p{L}+$/u.test(e.key) && !/\p{Script=Latin}/u.test(e.key)))
  const k = (other ? (e.keyCode >= 65 && e.keyCode <= 90 ? String.fromCharCode(e.keyCode) : letter) : e.key).toLowerCase()
  if (mac(platform)) {
    if (!e.metaKey || e.ctrlKey || e.shiftKey) return 'shell'
    return k === 'c' ? 'copy' : k === 'v' ? 'paste' : k === 'f' ? 'find' : 'shell'
  }
  if (e.metaKey) return 'shell'
  if (e.ctrlKey && k === 'c' && (e.shiftKey || selected)) return 'copy'
  if ((e.ctrlKey && k === 'v') || (e.shiftKey && k === 'insert')) return 'paste'
  if (e.ctrlKey && !e.shiftKey && k === 'insert') return 'copy'
  if (e.ctrlKey && !e.shiftKey && k === 'f') return 'find'
  return 'shell'
}
