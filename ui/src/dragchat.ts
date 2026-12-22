import './dragchat.css'
import { place } from './beside'
import { elsewhere, isEarly, shell, world } from './store'
import type { Id } from './types'
import { cols, fits, openTask, speak, view } from './ui'
import { popOut } from './windows'

/// Drags a chat out of the sidebar, or by its title when there are several. On the open chat it lands next to it, or in its place
/// when there is no room. Outside the window it gets a window of its own. Esc leaves everything as it was.

type Land = { r: { left: number; top: number; width: number; height: number }; say: string; do: () => void }

function landing(id: Id, x: number, y: number): Land | 'out' | null {
  if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) return shell()?.windows && !isEarly(id) ? 'out' : null
  const main = document.querySelector<HTMLElement>('.app > main'), t = world.tasks.get(id), v = view()
  if (!main || !t) return null
  const box = (e: Element) => { const { left, top, width, height } = e.getBoundingClientRect(); return { left, top, width, height } }, all = box(main)
  if (x < all.left || x > all.left + all.width) return null
  const now = cols(), here = now.length ? now : v.at === 'chat' ? [v.task] : []
  // No chat is open, so it simply opens.
  if (!here.length) return { r: all, say: 'Open here', do: () => openTask(t) }
  if (here.length === 1 && here[0] === id) return null
  const at = now.length ? [...main.querySelectorAll<HTMLElement>('[data-col]')] : [main]
  const i = Math.max(0, at.findIndex((e) => { const r = e.getBoundingClientRect(); return x >= r.left && x < r.right + 4 })), one = here[i], r = box(at[i]), own = here.includes(id)
  if (one === id) return null
  if (!own && here.length + 1 > fits()) return { r, say: 'In the place of this chat', do: () => place(id, undefined, one) }
  const right = x > r.left + r.width / 2
  return { r: { ...r, left: right ? r.left + r.width / 2 : r.left, width: r.width / 2 }, say: own ? 'Move here' : 'Open beside', do: () => place(id, i + (right ? 1 : 0)) }
}

// Escape can end the drag long before the button comes up. Capture still sends its click to the original chat.
// Ignore only that pointer's click. A cancellation or a fresh press ends the guard even if there was no click.
function ignoreRelease(id: number) {
  const guard = new AbortController(), options = { capture: true, signal: guard.signal }
  const clear = (e: PointerEvent) => { if (e.pointerId === id) guard.abort() }
  addEventListener('pointerdown', clear, options)
  addEventListener('pointercancel', clear, options)
  addEventListener('blur', () => guard.abort(), { signal: guard.signal })
  addEventListener('click', (e) => {
    if (!(e instanceof PointerEvent) || e.pointerId !== id) return
    guard.abort(); e.preventDefault(); e.stopPropagation()
  }, options)
}

export function begin(e: PointerEvent, el: HTMLElement, id: Id) {
  const x0 = e.clientX, y0 = e.clientY, title = world.tasks.get(id)?.title ?? ''
  let held: HTMLElement | null = null, to: HTMLElement | null = null, land: Land | 'out' | null = null
  const move = (m: PointerEvent) => {
    if (m.pointerId !== e.pointerId) return
    if (!held) {
      // Let go before this file was read, the first time. Then nothing is held.
      if (!m.buttons) return end()
      if (Math.hypot(m.clientX - x0, m.clientY - y0) < 7) return
      // From here on the window hears the pointer everywhere, also outside it.
      try { el.setPointerCapture(e.pointerId) } catch { return end() }
      ignoreRelease(e.pointerId)
      held = document.createElement('div'); held.className = 'dc-held'; held.textContent = title; held.dir = 'auto'
      document.querySelector('.app')!.append(held); document.documentElement.classList.add('dc-on'); speak(`${title} is held. Let go on the open chat to put it beside, or press Esc`)
    }
    land = landing(id, m.clientX, m.clientY)
    const w = held.offsetWidth; held.style.transform = `translate(${Math.min(Math.max(m.clientX + 12, 4), innerWidth - w - 4)}px, ${Math.min(Math.max(m.clientY + 10, 4), innerHeight - 40)}px)`
    held.textContent = land === 'out' && !elsewhere(id) ? `${title}: in its own window` : title
    if (!land || land === 'out') { to?.remove(); to = null; return }
    if (!to) { to = document.createElement('div'); to.className = 'dc-to'; to.append(document.createElement('span')); document.querySelector('.app')!.append(to) }
    to.firstElementChild!.textContent = land.say
    Object.assign(to.style, Object.fromEntries(Object.entries(land.r).map(([k, v]) => [k, `${v}px`])))
  }
  const end = () => {
    removeEventListener('pointermove', move); removeEventListener('pointerup', up); removeEventListener('pointercancel', cancel); removeEventListener('blur', end); removeEventListener('keydown', esc, true)
    if (!held) return
    held.remove(); to?.remove(); document.documentElement.classList.remove('dc-on'); held = to = null
  }
  const cancel = (m: PointerEvent) => { if (m.pointerId === e.pointerId) end() }
  const up = (m: PointerEvent) => { if (m.pointerId !== e.pointerId) return; const l = held ? landing(id, m.clientX, m.clientY) : null; end(); if (l === 'out') void popOut(id, true); else l?.do() }
  const esc = (k: KeyboardEvent) => { if (k.key === 'Escape' && held) { k.preventDefault(); k.stopImmediatePropagation(); end(); speak('It stays where it was') } }
  addEventListener('pointermove', move); addEventListener('pointerup', up); addEventListener('pointercancel', cancel); addEventListener('blur', end); addEventListener('keydown', esc, true)
}
