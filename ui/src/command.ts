// Decide who owns a key before either the capture listeners or the window handler uses it.
// Native Control and translated Command both report ctrlKey, so track the event, not the keyboard.
const translated = new WeakSet<KeyboardEvent>()
const mac = (platform: string) => /^Mac/i.test(platform)
const system = () => globalThis.navigator?.platform ?? ''
export const selectMore = (e: { ctrlKey?: boolean; metaKey?: boolean }, platform = system()) => mac(platform) ? !!e.metaKey : !!e.ctrlKey
const inside = (e: KeyboardEvent, selector: string) => !!(e.target as Element | null)?.closest?.(selector)
// Native browser input keeps its keys. Savrion’s toolbar buttons still use the app shortcuts.
const isolated = (e: KeyboardEvent) => inside(e, '[contenteditable],.cm-editor,.monaco-editor') ||
  (inside(e, '.web') && !inside(e, '.web-h button') && !inside(e, '.web-p'))
const field = (e: KeyboardEvent) => inside(e, 'input,textarea')
const terminal = (e: KeyboardEvent) => inside(e, '.sh-b')
const graph = (e: KeyboardEvent) => !!e.getModifierState?.('AltGraph')
const composing = (e: KeyboardEvent) => e.isComposing || e.keyCode === 229 || ['Process', 'Dead', 'Compose', 'AltGraph'].includes(e.key) || graph(e)
const reserved = (e: KeyboardEvent) => ['Meta', 'Tab', '`', ' '].includes(e.key) || (!e.altKey && !e.shiftKey && /^[qhm]$/i.test(e.key))

// A Command shortcut leaves the native Meta flag in place. Never translate a terminal copy to an interrupt.
export function command(e: KeyboardEvent, platform: string) {
  if (!e.metaKey || e.ctrlKey || !mac(platform) || e.defaultPrevented || composing(e) || reserved(e) || terminal(e) || isolated(e)) return
  translated.add(e)
  // Keep the stored answer and mode chords. Option with a digit or M alone types text on macOS.
  const digit = e.altKey && !e.shiftKey && /^Digit([1-9])$/.exec(e.code)?.[1]
  if (digit) {
    Object.defineProperty(e, 'key', { value: digit, configurable: true })
    return
  }
  if (!e.altKey && e.shiftKey && e.key.toLowerCase() === 'd') {
    Object.defineProperties(e, { key: { value: 'm', configurable: true }, altKey: { value: true }, shiftKey: { value: false } })
    return
  }
  Object.defineProperty(e, 'ctrlKey', { value: true })
  // Option+B can produce ∫ even with Command held. A different letter follows its keyboard layout.
  if (e.altKey && e.code === 'KeyB' && !/^\p{L}$/u.test(e.key)) Object.defineProperty(e, 'key', { value: 'b', configurable: true })
}

// Only the app's documented escape routes take precedence inside the terminal.
export function terminalShortcut(e: KeyboardEvent, platform = system()): boolean {
  if (e.defaultPrevented || composing(e) || e.metaKey) return false
  if (!e.ctrlKey && !e.altKey) return e.key === 'F6' || e.key === 'F11'
  const c = e.ctrlKey && !e.altKey
  if (c && (e.key === 'Tab' || e.key === '`' || e.code === 'Backquote')) return true
  if (mac(platform)) return false
  return (c && e.shiftKey && /^n$/i.test(e.key)) || (c && ['+', '=', '-', '0', ',', '/'].includes(e.key)) ||
    (e.ctrlKey && e.altKey && e.key.toLowerCase() === 'b')
}

/// The chat's own message field, also inside the strip that holds it with its quotes and notes.
const MESSAGE_BOX = '.chat .box > textarea, .chat .box > .box-f > textarea'

export function appShortcut(e: KeyboardEvent, platform = system()): boolean {
  if (e.defaultPrevented || composing(e)) return false
  if (terminal(e)) return terminalShortcut(e, platform)
  if (e.metaKey && !translated.has(e)) return false
  if (isolated(e)) return !e.ctrlKey && !e.altKey && (e.key === 'F6' || e.key === 'F11')
  if (mac(platform)) {
    // Option can be part of an ordinary printable character. Preserve Option+Enter.
    if (e.altKey && !e.ctrlKey && e.key.length === 1 && !translated.has(e)) return false
    if (e.ctrlKey && !translated.has(e)) return !e.altKey && (e.key === 'Tab' || e.key === '`' || e.code === 'Backquote')
  }
  if (field(e)) {
    // On Mac, Option+Arrow belongs to the text editor. Elsewhere the chat has Back and Forward.
    if (e.altKey && /^Arrow/.test(e.key))
      return !mac(platform) && !e.shiftKey && !e.ctrlKey && /^Arrow(Left|Right)$/.test(e.key) && inside(e, MESSAGE_BOX)
    // Undo returns focus to the message box. Only that field owns the chat's Merge shortcut.
    if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'm') return !e.altKey && inside(e, MESSAGE_BOX)
  }
  return true
}

export function remappable(e: KeyboardEvent, platform = system()): boolean {
  if (!appShortcut(e, platform) || inside(e, '[data-keys]') || isolated(e) || terminal(e)) return false
  if (e.ctrlKey && !e.altKey && (e.shiftKey ? /^[cvxyz]$/i : /^[acvxyz]$/i).test(e.key)) return false
  if (!field(e)) return true
  if (!e.ctrlKey && !e.altKey && e.key.length === 1) return false
  return !/^(?:Arrow\w+|Home|End|Backspace|Delete|Insert)$/.test(e.key)
}

// Give only an intentional shortcut remap the same status as the corresponding physical Command key.
export function remapped(e: KeyboardEvent) {
  if (e.ctrlKey || e.altKey) translated.add(e)
  return e
}

export function toComposer(e: KeyboardEvent, platform = system()): boolean {
  if (e.defaultPrevented || terminal(e) || isolated(e) || e.isComposing || e.keyCode === 229) return false
  const k = e.key
  if (e.ctrlKey && !e.altKey && !e.shiftKey && k.toLowerCase() === 'v') return appShortcut(e, platform)
  if (e.metaKey) return false
  if (e.shiftKey && k === 'Insert') return true
  return (k.length === 1 || k === 'Dead' || k === 'Process') && k !== ' ' && ((!e.ctrlKey && !e.altKey) || graph(e))
}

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

export function shortcutLabel(key: string, platform = system()) {
  if (!mac(platform) || key === 'Ctrl Tab' || key === 'Ctrl `') return key
  if (key === 'Alt M') return 'Cmd Shift D'
  if (key === 'Shift Alt C') return 'Cmd C'
  if (/^Ctrl .* to /.test(key)) return key.replaceAll('Ctrl ', 'Cmd ').replaceAll('Alt ', 'Option ')
  if (/^Alt [1-9]/.test(key)) return key.replaceAll('Alt ', 'Cmd Option ')
  if (!/^(Ctrl|Shift|Alt) /.test(key)) return key
  return key.replace(/^Ctrl /, 'Cmd ').replace(/\bAlt /g, 'Option ')
}
