/// Coming back from an installer or a terminal is enough to look again, at most every ten seconds: a look starts the agents.
/// Back sooner than that: it looks when those ten seconds are over. Otherwise an install that was quick stays unseen until you
/// leave once more, and nothing says so. Gives what ends it.
export function onBack(look: () => void) {
  let last = 0, later: ReturnType<typeof setTimeout> | undefined
  const now = () => { later = undefined; last = Date.now(); look() }
  const f = () => { const left = last + 10_000 - Date.now(); if (left <= 0) { clearTimeout(later); now() } else later ??= setTimeout(now, left) }
  addEventListener('focus', f); return () => { removeEventListener('focus', f); clearTimeout(later) }
}
