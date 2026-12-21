/// WebKit, the window on macOS and Linux, has no requestIdleCallback. main.tsx calls it while it starts, so without this the
/// page stopped there: it drew nothing and never reached the engine. It runs first, before anything else of the page.
type Idle = { requestIdleCallback?: unknown; cancelIdleCallback?: unknown; setTimeout: (f: () => void, ms: number) => unknown; clearTimeout: (id: never) => void }

/// Gives `g` requestIdleCallback and cancelIdleCallback when it has none. True: it had none.
export function ensureIdle(g: Idle = globalThis as unknown as Idle): boolean {
  if (typeof g.requestIdleCallback === 'function') return false
  g.requestIdleCallback = (f: IdleRequestCallback) => {
    const start = Date.now()
    return g.setTimeout(() => f({ didTimeout: false, timeRemaining: () => Math.max(0, 50 - (Date.now() - start)) }), 1)
  }
  if (typeof g.cancelIdleCallback !== 'function') g.cancelIdleCallback = (id: never) => g.clearTimeout(id)
  return true
}
ensureIdle()
