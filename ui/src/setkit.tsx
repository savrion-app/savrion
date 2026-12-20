import { type KeyboardEvent as Key, type ReactElement, type ReactNode, type Ref, useState } from 'react'
import { Pic, type Picture } from './colour'
import type { IconName } from './kit/icons'
import { B, Icon, Menu } from './kit/kit'
import { change, type Settings as Chosen, settings, useSettings } from './theme'

/// What every page of the settings is made of.

export const PaletteIcon = () => <svg aria-hidden className="i" width="16rem" height="16rem" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z" /><circle cx="13.5" cy="6.5" r=".5" /><circle cx="17.5" cy="10.5" r=".5" /><circle cx="6.5" cy="12.5" r=".5" /><circle cx="8.5" cy="7.5" r=".5" /></svg>

/// The arrows move through a group of choices, and what you land on is chosen.
export const roam = (e: Key<HTMLElement>) => {
  const d = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0
  const all = [...e.currentTarget.querySelectorAll<HTMLElement>('[role=radio],[role=tab]')], i = all.indexOf(e.target as HTMLElement)
  if (!d || i < 0 || e.altKey || e.ctrlKey) return
  e.preventDefault()
  const n = all[(i + d + all.length) % all.length]
  n.focus(); n.click()
}
export const Seg = <T extends string>({ label, value, of, set, tabs }: { label: string; value: T; of: [T, string][]; set: (v: T) => void; tabs?: boolean }) => (
  <span className="seg big" role={tabs ? 'tablist' : 'radiogroup'} aria-label={label} onKeyDown={roam}>{of.map(([v, t]) => (
    <button key={v} type="button" role={tabs ? 'tab' : 'radio'} {...{ [tabs ? 'aria-selected' : 'aria-checked']: v === value }} tabIndex={v === value ? 0 : -1} onClick={() => set(v)}>{t}</button>))}</span>
)
export const Switch = ({ label, on, set, describedBy, ref }: {
  label: string; on: boolean; set: (on: boolean) => void; describedBy?: string; ref?: Ref<HTMLButtonElement>
}) => <button ref={ref} type="button" className="tog" role="switch" aria-checked={on} aria-label={label} aria-describedby={describedBy} onClick={() => set(!on)}><i /></button>
export function Select<T extends string | number>({ label, value, of, set }: { label: string; value: T; of: () => [T, ReactNode][]; set: (v: T) => void }) {
  const [on, setOn] = useState(false)
  return <span className="drop down"><B k="gho" aria-label={`${label}, ${value}`} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setOn(!on)}>{value}</B>
    {on && <Menu className="end" label={label} close={() => setOn(false)} items={of().map(([v, t]) => ({ t, radio: true, on: v === value, do: () => set(v) }))} />}</span>
}
/// Puts everything on a page back. One more click brings your own choice back.
export function Reset({ children, icon, to }: { children: string; icon?: IconName; to: Partial<Chosen> }) {
  const s = useSettings(), [was, setWas] = useState<{ from: Chosen; to: Chosen } | null>(null), undo = was?.to === s
  const same = (Object.keys(to) as (keyof Chosen)[]).every((k) => JSON.stringify(s[k]) === JSON.stringify(to[k]))
  return <B k="gho" icon={icon} off={same && !undo} onClick={() => { if (undo) return change(was.from); const from = settings; change(to); setWas({ from, to: settings }) }}>{undo ? 'Undo' : children}</B>
}
/// The word you searched for gets a ground of your colour.
export const Found = ({ t, q }: { t: string; q?: string }) => {
  const i = q ? t.toLowerCase().indexOf(q.toLowerCase()) : -1
  return i < 0 ? <>{t}</> : <>{t.slice(0, i)}<mark>{t.slice(i, i + q!.length)}</mark>{t.slice(i + q!.length)}</>
}
/// A group: its name on the left, its rows on the right. The same on every page.
export const Block = ({ t, note, act, children }: { t: string; note?: string; act?: ReactNode; children: ReactNode }) => <section className="block" aria-label={t}><div className="block-h"><h2>{t}</h2>{note && <p>{note}</p>}{act}</div><div>{children}</div></section>
export const Line = ({ r, q }: { r: { t: string; note?: ReactNode; icon: Picture | ReactElement; ui?: ReactNode }; q?: string }) => <div className="ln">{typeof r.icon === 'string' ? <Pic n={r.icon as Picture} /> : r.icon}<span className="ln-t"><b><Found t={r.t} q={q} /></b>{r.note && <span>{typeof r.note === 'string' ? <Found t={r.note} q={q} /> : r.note}</span>}</span>{r.ui}</div>
