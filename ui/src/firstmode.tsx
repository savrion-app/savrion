import { type KeyboardEvent, useEffect, useRef, useState } from 'react'
import { choseMode, firstMode, says } from './first'
import { B } from './kit/kit'
import { keep, settingName } from './store'
import type { Setting } from './types'
import { act } from './ui'

/// The choice of how much agents may decide, at the first start and when bringing chats over. Loaded only then.

const TOLD = 'mode-told'
/// The same, short, for the first start: one quiet line under the box. The whole sentence is its title.
const brief: Partial<Record<Setting, string>> = { on_its_own: 'Agents run anything without asking', automatic: 'Agents ask before risky steps', ask_me: 'Agents ask before every edit and command' }
const three = ['on_its_own', 'automatic', 'ask_me'] as const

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
    const i = (three.findIndex((s) => s === now) + d + three.length) % three.length
    pick(three[i]); (e.currentTarget.children[i] as HTMLElement).focus()
  }}>{three.map((s) => <button key={s} type="button" role="radio" aria-checked={s === now} tabIndex={s === now || (!says[now] && s === three[0]) ? 0 : -1} onClick={() => pick(s)}>{settingName[s]}</button>)}</span>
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

/// At the very first start, under the box: what the choice in the box means, in one line. The box keeps the one control;
/// Change opens it.
export function FirstLine({ value }: { value: Setting }) {
  const note = useSeen(), all = `${says[value] ?? 'Agents only read, and show you a plan first.'} You can change this any time.`
  return <div className="first-m short" role="note"><p ref={note} aria-live="polite" title={all}>{brief[value] ?? 'Agents only read and show a plan first'}</p>
    <B k="gho" h={24} title={`Change how much agents may decide, now ${settingName[value]}`} onClick={() => act.mode?.()}>Change</B></div>
}

