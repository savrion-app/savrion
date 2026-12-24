// What Overview, Search, Review and the questions use, and the first screen doesn't.
/// For 0.6 seconds after a card came up by itself, nothing answers it. A card you opened yourself listens at once.
const GUARD = 600
const guard = { at: 0 }
export const hold = (on = true) => { guard.at = on ? performance.now() : -GUARD }
export const when = (f: () => void) => () => { if (performance.now() - guard.at >= GUARD) f() }
/// For what comes where you just pressed: the second click of a pair, and a key that is held down, were meant for what stood there before.
let held = false
addEventListener('keydown', (e) => { held = e.repeat }, true); addEventListener('keyup', () => { held = false }, true)
export const late = (f: () => void) => (e: { detail: number }) => { if (e.detail ? e.detail < 2 : !held) when(f)() }

/// Small letters without accents. Keeps the length, so that a place in this text is the same place in the real one.
const plain = (c: string) => { const n = c.toLowerCase().normalize('NFD')[0]; return c.length === 1 && n ? n : c }
export const fold = (s: string) => (/[^\x00-\x7f]/.test(s) ? s.replace(/[A-Z]|[^\x00-\x7f]/g, plain) : s.toLowerCase())
/// The lines of one file that you selected as text.
export function selected(): { file: string; a: number; b: number } | null {
  const g = getSelection(), of = (n: Node | null | undefined) => (n instanceof Element ? n : n?.parentElement)?.closest<HTMLElement>('.dl[data-l]'), a = g && !g.isCollapsed ? of(g.anchorNode) : null, b = a && of(g!.focusNode), s = a?.closest<HTMLElement>('.sect')
  return a && b && s && b.closest('.sect') === s ? { file: s.dataset.path!, a: Math.min(+a.dataset.l!, +b.dataset.l!), b: Math.max(+a.dataset.l!, +b.dataset.l!) } : null
}
