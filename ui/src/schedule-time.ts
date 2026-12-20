import { useEffect, useState } from 'react'

/// Wake once at the deadline, or refresh on return from sleep.
export function usePassed(at?: number) {
  const [, refresh] = useState(0)
  useEffect(() => {
    if (!at) return
    let timer: number
    const check = () => {
      clearTimeout(timer)
      refresh(n => n + 1)
      if (at > Date.now()) timer = window.setTimeout(check, Math.min(2147483647, at - Date.now()))
    }
    check()
    addEventListener('focus', check)
    document.addEventListener('visibilitychange', check)
    return () => { clearTimeout(timer); removeEventListener('focus', check); document.removeEventListener('visibilitychange', check) }
  }, [at])
  return at != null && !(at > Date.now())
}
