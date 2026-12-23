import type { Call } from './protocol'

// On a new task the window can be idle while waiting for the engine or the list of old chats.
// Leave the first frame for the composer or the import choice. Screens can still load on demand.
export function afterStart(root: HTMLElement, newTask: () => boolean, read: () => void, icon?: () => void, soon?: () => void) {
  const idle = () => {
    // Right after the first screen is on the glass, without waiting for idle time.
    if (soon) requestAnimationFrame(() => setTimeout(soon))
    requestIdleCallback(read, { timeout: 1000 })
    // Windows already has the saved icon. Keep the two sets of canvas readbacks out of startup.
    if (icon) requestIdleCallback(icon, { timeout: 3000 })
  }
  if (!newTask()) { idle(); return }
  const check = () => {
    // Welcome also uses .hello-in for its progress message before the buttons appear.
    if (newTask() && !root.querySelector('.start .box textarea, .hello-in button')) return
    observer.disconnect()
    requestAnimationFrame(idle)
  }
  const observer = new MutationObserver(check)
  observer.observe(root, { childList: true, subtree: true })
  check()
}
/// Tells the engine once that the first picture is there, also when that was before this. Where the browser doesn't say it, the
/// engine doesn't wait long. After an update an older engine can still be at work: it doesn't know this, and nobody has to hear that.
export function sayDrawn(ask: (call: Call) => Promise<unknown>) {
  const say = () => void ask({ cmd: 'window.drawn', args: {} }).catch(() => {})
  try {
    new PerformanceObserver((l, o) => { if (l.getEntriesByName('first-contentful-paint').length) { o.disconnect(); say() } }).observe({ type: 'paint', buffered: true })
  } catch { /* As above. */ }
}
