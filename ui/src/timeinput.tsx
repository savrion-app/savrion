import { type InputHTMLAttributes, useState } from 'react'
import { hoursNow, readTime, timeAt } from './times'
import { useSettings } from './theme'

const two = (n: number) => String(n).padStart(2, '0')
/// A time you type. The one of the browser follows the language of the window, and then it says 9:00 PM next to an app that says 21:00.
/// `value` and `set` are always as 21:05. Empty: nothing yet, or no time.
export function TimeInput({ value, set, ...p }: { value: string; set: (v: string) => void } & Omit<InputHTMLAttributes<HTMLInputElement>, 'value' | 'onChange' | 'type'>) {
  useSettings()
  const [typed, setTyped] = useState<string | null>(null), at = readTime(value), shown = at === null ? '' : timeAt(at)
  const put = (n: number | null) => set(n === null ? '' : `${two(Math.floor(n / 60))}:${two(n % 60)}`)
  return <input {...p} type="text" size={8} autoComplete="off" spellCheck={false} data-time="" placeholder={hoursNow() === '12' ? '9:00 AM' : '09:00'} value={typed ?? shown}
    aria-invalid={(typed !== null && !!typed.trim() && readTime(typed) === null) || undefined}
    onChange={(e) => { setTyped(e.target.value); put(readTime(e.target.value)) }} onBlur={(e) => { setTyped(null); p.onBlur?.(e) }}
    onKeyDown={(e) => {
      p.onKeyDown?.(e)
      const by = e.key === 'ArrowUp' ? 1 : e.key === 'ArrowDown' ? -1 : 0
      if (!by || e.ctrlKey || e.altKey || e.metaKey) return
      // Before the : an hour, after it five minutes.
      const box = e.currentTarget, hours = (box.selectionStart ?? 0) <= box.value.search(/\D|$/), step = hours ? 60 : 5
      e.preventDefault(); setTyped(null); put((((at ?? 9 * 60 - by * step) + by * step) % 1440 + 1440) % 1440)
      const spot = hours ? 0 : 4; requestAnimationFrame(() => box.setSelectionRange(spot, spot))
    }} />
}
