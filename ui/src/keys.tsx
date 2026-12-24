import { useEffect } from 'react'
import { appShortcut, toComposer } from './command'
import { escStops } from './composer'
import { openKeys, undoLast } from './frame'
import { openSearch, searchKeys } from './nav'
import { aimed, archive, chosen, laterBox, pin } from './putaway'
import { mine, shell, world } from './store'
import { act, closeTop, type Detail, go, lastTask, layerOpen, nextTask, openTab, openTask, part, set, step, tabs, togglePanel, toggleSide, ui, view, zoom } from './ui'

const writing = (e: EventTarget | null) => e instanceof HTMLElement && e.matches('input,textarea') && (e as HTMLInputElement).value !== ''
const parts = ['side', 'chat', 'box', 'panel']
function nextPart(back: boolean) {
  // In the order you see them from left to right, also with the sidebar on the right. The box comes right after its chat.
  const all = (parts.flatMap((p) => [...document.querySelectorAll<HTMLElement>(`[data-part=${p}]`)]).filter((x) => x?.offsetParent != null) as HTMLElement[])
    .map((x) => [x, (x.dataset.part === 'box' ? x.closest<HTMLElement>('[data-part=chat]') ?? x : x).getBoundingClientRect().left + (x.dataset.part === 'box' ? 0.5 : 0)] as const)
    .sort((a, b) => a[1] - b[1]).map(([x]) => x)
  const at = all.findLastIndex((x) => x.contains(document.activeElement)), el = all[(at + (back ? -1 : 1) + all.length) % all.length]
  ;(el?.querySelector<HTMLElement>(el.dataset.part === 'box' ? 'textarea' : el.dataset.part === 'chat' ? '[data-chat],button' : '.on,button') ?? el)?.focus()
}

/// Goes to the terminal, and from there back to your message.
function termKey() { const v = view(); if (document.activeElement?.closest('.sh-all') && act.focus) act.focus(); else if ('task' in v) openTab('term') }

/// Keys that work everywhere. Gives true when the key did something.
function pressed(e: KeyboardEvent): boolean {
  if (!appShortcut(e)) { focusForTyping(e); return false }
  const k = e.key, c = e.ctrlKey && !e.altKey, only = !e.ctrlKey && !e.altKey && !e.shiftKey
  // Held down it repeats. What the first press ended, such as a drag, was all you meant: only a new press stops the agent.
  if (k === 'Escape') { if (!closeTop() && !e.repeat && (part() === 'chat' || part() === 'box')) escStops(); return true }
  // The chats in the sidebar from the top. By the place of the key, and before everything that looks at its sign: on a Czech keyboard
  // the 1 is a +, and on a French one the 6 is a -.
  const n = c && !e.shiftKey && (/^Digit([1-9])$/.exec(e.code)?.[1] ?? /^[1-9]$/.exec(k)?.[0])
  if (n) { if (layerOpen() && document.querySelector('[role=dialog][aria-modal]')) return false; const t = e.repeat ? undefined : world.tasks.get(chosen.order()[+n - 1]); if (t) openTask(t); return true }
  if (c && k === '/') { openKeys(null); return true }
  if (c && (k === '+' || k === '=')) { zoom(0.1); return true }
  if (c && k === '-') { zoom(-0.1); return true }
  if (c && k === '0') { zoom(0); return true }
  if (only && k === 'F11') { shell()?.window.fullScreen(); return true }
  if (layerOpen() && document.querySelector('[role=dialog][aria-modal]')) return false
  if (c && !e.shiftKey) switch (k.toLowerCase()) {
    case ',': go({ at: 'settings', page: 'look' }); return true
    case 'n': go({ at: 'new' }); if (!mine) setTimeout(() => act.focus?.()); return true
    case 'w': void import('./windows').then((m) => m.closeKey()); return true
    case 'j': nextTask(); return true
    case 'u': act.files?.(); return true
    case 'b': toggleSide(); return true
    case 'o': { const all: Detail[] = ['short', 'steps', 'all']; set('detail', all[(all.indexOf(ui.detail) + 1) % 3]); return true }
    case 'tab': lastTask(); return true
    case 'p': if ('task' in view()) openTab('files'); else openSearch(); return true
    // Text you are typing has its own undo.
    case 'z': if (!writing(e.target) && undoLast()) return true; break
    // Where nothing can be found in the text, it finds a setting or a task.
    case 'f': { const s = document.querySelector<HTMLInputElement>('.set-find input'); if (act.find) act.find(); else if (s) { s.focus(); s.select() } else openSearch(); return true }
  }
  // Where this key has another sign on it, the place on the keyboard counts.
  if (c && !e.shiftKey && (k === '`' || e.code === 'Backquote') && 'task' in view()) { termKey(); return true }
  if (e.ctrlKey && e.altKey && k.toLowerCase() === 'b') { togglePanel(); return true }
  if (c && e.shiftKey && /^[pla]$/i.test(k)) {
    const ts = aimed()
    if (!e.repeat && ts.length) { if (k.toLowerCase() === 'p') void pin(ts); else if (k.toLowerCase() === 'a') void archive(ts); else laterBox.open(ts) }
    return true
  }
  if (c && e.shiftKey && k.toLowerCase() === 'f') { if ('task' in view()) { tabs.focus = 'text'; openTab('files', false) } else openSearch(); return true }
  if (c && e.shiftKey && k.toLowerCase() === 't') { if (!e.repeat) void import('./windows').then((m) => m.reopenKey()); return true }
  if (c && e.shiftKey && k.toLowerCase() === 'n') { if (!e.repeat) void import('./windows').then((m) => m.ownKey(aimed()[0])); return true }
  // Held down it repeats, and that starts nothing new.
  const own = c && e.shiftKey && { s: act.speak, e: act.editor }[k.toLowerCase()]
  if (own) { if (!e.repeat) own(); return true }
  if (only && k === 'F2' && act.rename) { act.rename(); return true }
  if (k === 'F6') { nextPart(e.shiftKey); return true }
  if (e.altKey && !e.ctrlKey && !e.shiftKey) {
    if (k === 'ArrowLeft' || k === 'ArrowRight') { step(k === 'ArrowLeft' ? -1 : 1); return true }
    if (k.toLowerCase() === 'm' && act.mode) { if (!e.repeat) act.mode(); return true }
    if (/^[1-9]$/.test(k) && act.answer) { if (!e.repeat) act.answer(+k - 1); return true }
  }
  // Typing or pasting anywhere in a chat goes to the message box. The key itself arrives there too, because the box has the focus by then.
  focusForTyping(e)
  return false
}
function focusForTyping(e: KeyboardEvent) {
  if (toComposer(e) && act.focus && !layerOpen() && !(e.target as Element).closest('input,textarea,[contenteditable]')) act.focus()
}
export function useKeys() {
  useEffect(() => {
    const key = (e: KeyboardEvent) => { if (!e.defaultPrevented && pressed(e)) e.preventDefault() }
    const side = (e: MouseEvent) => { if (e.button === 3 || e.button === 4) { e.preventDefault(); step(e.button === 3 ? -1 : 1) } }
    // A file that misses the box would otherwise open in place of the app.
    const stop = (e: Event) => e.preventDefault()
    const off = searchKeys()
    // The window has no zoom of its own anymore, so Ctrl and the wheel come here.
    let wheel = 0
    const zoomWheel = (e: WheelEvent) => { if (!e.ctrlKey) return; e.preventDefault(); if (Date.now() - wheel < 120) return; wheel = Date.now(); zoom(e.deltaY < 0 ? 0.1 : -0.1) }
    addEventListener('wheel', zoomWheel, { passive: false })
    addEventListener('keydown', key); addEventListener('mouseup', side); addEventListener('dragover', stop); addEventListener('drop', stop)
    return () => { off(); removeEventListener('wheel', zoomWheel); removeEventListener('keydown', key); removeEventListener('mouseup', side); removeEventListener('dragover', stop); removeEventListener('drop', stop) }
  }, [])
}
