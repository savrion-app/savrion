import { sToast } from './ui'

/// All small words stand together in this one place, also the work Savrion waits for. It moves to where it is seen best.
let made: HTMLDivElement | null = null
export const toastPlace = () => made ??= (() => {
  const a = document.createElement('div'); a.className = 'toast-a'; a.setAttribute('role', 'status'); new ResizeObserver(fit).observe(a); return a
})()
/// In a chat that place is right above the message box, in line with it: the chat gets shorter instead of being covered.
export const slots = new Set<HTMLElement>()
const slot = (el: HTMLElement | null) => { if (!el) return; slots.add(el); sToast.fire(); return () => { slots.delete(el); el.style.height = ''; sToast.fire() } }
export const ToastSlot = () => <div className="toast-in" ref={slot} />
/// The slot grows and shrinks with what stands in it, smoothly, so the chat above makes room instead of jumping.
export const fit = () => { const a = toastPlace(), s = a.parentElement; if (s?.matches('.toast-in')) s.style.height = `${a.childElementCount ? a.offsetHeight : 0}px` }
