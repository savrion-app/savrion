import { type KeyboardEvent, useEffect, useRef, useState } from 'react'
import type { Choice } from './composer'
import { B } from './kit/kit'
import { keep, settingName } from './store'
import type { Setting } from './types'
import { act } from './ui'

/// What new tasks begin with, and the one time that Savrion says what that means.

const MODE = 'mode', WORK = 'mode-work', TOLD = 'mode-told'
/// The last one you chose yourself. Until then it's Full access. Before this version nothing else could be chosen than Plan first
/// and Ask me, and Ask me was how it came, so that one doesn't count as a choice.
export const firstMode = (): Setting => keep.get<Setting | null>(MODE, null) ?? (keep.get<Choice | null>('choice', null)?.setting === 'plan_first' ? 'plan_first' : 'on_its_own')
export const choseMode = (s: Setting) => { keep.set(MODE, s); if (s !== 'plan_first') keep.set(WORK, s); keep.set(TOLD, true) }
/// What an approved plan goes on with, when the task begins with Plan first: what the project has, or else what you chose last.
export const afterPlan = (own?: Setting): Setting => {
  const last = firstMode()
  return own && own !== 'plan_first' ? own : last !== 'plan_first' ? last : keep.get<Setting>(WORK, 'on_its_own')
}
/// The last choice for a new task, with what you chose for how much it may decide.
export const lastChoice = (agent: Choice['agent']): Choice => ({ ...(keep.get<Choice | null>('choice', null) ?? { agent, model: null, effort: null }), setting: firstMode() })

const says: Partial<Record<Setting, string>> = { on_its_own: 'Agents can run anything on this computer without asking.', automatic: 'Agents ask before something risky or outside their folder.', ask_me: 'Agents ask before every edit and every command.' }
const three = ['on_its_own', 'automatic', 'ask_me'] as const

/// In the first start, with the choice itself.
/// Next to the box it says the same as the box: `value` and `set` are of the new task.
export function FirstMode({ value, set }: { value?: Setting; set?: (s: Setting) => void }) {
  const [own, setNow] = useState<Setting>(firstMode), now = value ?? own
  const note = useRef<HTMLParagraphElement>(null)
  useEffect(() => {
    const seen = new IntersectionObserver(([e]) => {
      if (e.intersectionRatio === 1) { keep.set(TOLD, true); seen.disconnect() }
    }, { threshold: 1 })
    seen.observe(note.current!)
    return () => seen.disconnect()
  }, [])
  const pick = (s: Setting) => { setNow(s); choseMode(s); set?.(s) }
  return <div className="first-m"><span className="seg big" role="radiogroup" aria-label="How much may agents decide?" onKeyDown={(e: KeyboardEvent<HTMLElement>) => {
    const d = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0
    if (!d) return
    e.preventDefault()
    const i = (three.findIndex((s) => s === now) + d + three.length) % three.length
    pick(three[i]); (e.currentTarget.children[i] as HTMLElement).focus()
  }}>{three.map((s) => <button key={s} type="button" role="radio" aria-checked={s === now} tabIndex={s === now || (!says[now] && s === three[0]) ? 0 : -1} onClick={() => pick(s)}>{settingName[s]}</button>)}</span>
    <p ref={note} aria-live="polite">{says[now] ?? 'Agents only read, and show you a plan first.'} You can change this any time.</p></div>
}

/// Once above the box, for who was past the first start already. It's in nobody's way: you can type and send.
export function ModeLine({ setting }: { setting: Setting }) {
  const [told, setTold] = useState(() => keep.get(TOLD, false) || keep.get<Setting | null>(MODE, null) !== null)
  if (told || setting !== 'on_its_own') return null
  const ok = () => { setTold(true); keep.set(TOLD, true); act.focus?.() }
  return <div className="mode-l" role="note"><span>{says.on_its_own} You can change this any time.</span><B k="gho" h={26} onClick={() => act.mode?.()}>Change</B><B h={26} onClick={ok}>OK</B></div>
}
