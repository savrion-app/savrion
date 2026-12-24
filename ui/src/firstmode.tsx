import { type KeyboardEvent, useEffect, useRef, useState } from 'react'
import { choseMode, firstMode } from './first'
import { says } from './first-says'
import { keep, settingName } from './store'
import type { Setting } from './types'

/// The choice of how much agents may decide, at the first start and when bringing chats over. Loaded only then.

const TOLD = 'mode-told'
// The same four, in the same order and words, as Settings, Permissions.
const four = ['plan_first', 'ask_me', 'automatic', 'on_its_own'] as const

/// Before bringing chats over, with the choice itself. `value` and `set` are of the new task.
export function FirstMode({ value, set }: { value?: Setting; set?: (s: Setting) => void }) {
  const [own, setNow] = useState<Setting>(firstMode), now = value ?? own
  const note = useSeen()
  const pick = (s: Setting) => { setNow(s); choseMode(s); set?.(s) }
  const all = `${says[now] ?? 'Agents only read, and show you a plan first.'} You can change this any time.`
  return <div className="first-m"><span className="seg big" role="radiogroup" aria-label="How much may agents decide?" onKeyDown={(e: KeyboardEvent<HTMLElement>) => {
    const d = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0
    if (!d) return
    e.preventDefault()
    const i = (four.findIndex((s) => s === now) + d + four.length) % four.length
    pick(four[i]); (e.currentTarget.children[i] as HTMLElement).focus()
  }}>{four.map((s) => <button key={s} type="button" role="radio" aria-checked={s === now} tabIndex={s === now || (!says[now] && s === four[0]) ? 0 : -1} onClick={() => pick(s)}>{settingName[s]}</button>)}</span>
    <p ref={note} aria-live="polite">{all}</p></div>
}

/// Seen whole once: then Savrion said what Full access means, and the line for who was past the first start stays away.
function useSeen() {
  const note = useRef<HTMLParagraphElement>(null)
  useEffect(() => {
    const seen = new IntersectionObserver(([e]) => {
      if (e.intersectionRatio === 1) { keep.set(TOLD, true); seen.disconnect() }
    }, { threshold: 1 })
    seen.observe(note.current!)
    return () => seen.disconnect()
  }, [])
  return note
}
