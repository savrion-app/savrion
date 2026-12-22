import { type KeyboardEvent as Key, type ReactElement, type ReactNode, type Ref, useState } from 'react'
import type { Picture } from './colour'
import type { IconName } from './kit/icons'
import { B, cx, Icon, lineOf, Menu } from './kit/kit'
import { change, type Settings as Chosen, settings, useSettings } from './theme'
import { go, type SetPage } from './ui'

/// What every page of the settings is made of.

export const PaletteIcon = () => <svg aria-hidden className="i" width="18rem" height="18rem" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={lineOf(18)} strokeLinecap="round" strokeLinejoin="round"><path d="M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z" /><circle cx="13.5" cy="6.5" r=".5" /><circle cx="17.5" cy="10.5" r=".5" /><circle cx="6.5" cy="12.5" r=".5" /><circle cx="8.5" cy="7.5" r=".5" /></svg>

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
/// A group: its name, an action on its right, a short line under it when one is needed, then its rows. The same on every page.
export const Block = ({ t, note, act, children }: { t: string; note?: ReactNode; act?: ReactNode; children: ReactNode }) => <section className="block" aria-label={t}><div className="block-h"><h2>{t}</h2>{act}</div>{note && <p className="block-n">{note}</p>}<div className="block-b">{children}</div></section>
/// One setting: its name on the left, its control on the right, in one line. `sub` hangs it under the row above.
/// `tag`: a fact that comes back on more rows, small beside the name. `note`: a grey line under the name, only for what it costs,
/// what can't be undone, what leaves this computer, or how it is now. `hint`: everything else worth knowing. It shows when you
/// point at the name, a screen reader reads it, and a search that finds it shows it.
/// No picture in front of the row: the name says it. `icon` stays for the search index of older pages.
export type Said = { t: string; tag?: ReactNode; note?: ReactNode; hint?: string; hintId?: string; icon?: Picture | ReactElement; ui?: ReactNode; sub?: boolean }
export function Line({ r, q, className }: { r: Said; q?: string; className?: string }) {
  const found = !!q && !!r.hint?.toLowerCase().includes(q.toLowerCase()), note = r.note || (found ? r.hint : undefined)
  return <div className={cx('ln', r.sub && 'sub', className)}><span className="ln-t" title={r.hint}><b><Found t={r.t} q={q} /></b>{r.tag && <small className="ln-g">{r.tag}</small>}
    {note && <span>{typeof note === 'string' ? <Found t={note} q={q} /> : note}</span>}{r.hint && note !== r.hint && <span className="hidden" id={r.hintId}>{r.hint}</span>}</span>{r.ui}</div>
}
/// A page inside a page: one line that opens it. Coming back, the line has the focus again (settings.tsx finds it by `data-into`).
export const Into = ({ page, t, note }: { page: SetPage; t: string; note?: string }) =>
  <button type="button" className="ln to" data-into={page} onClick={() => go({ at: 'settings', page })}><span className="ln-t"><b>{t}</b>{note && <span>{note}</span>}</span><Icon n="chevron-right" z={12} className="dim" /></button>
/// What not everyone needs to read, one click away: a grey line that opens to the words under it. The same on every page.
export const More = ({ t, children, className }: { t: string; children: ReactNode; className?: string }) =>
  <details className={className ? `set-more ${className}` : 'set-more'}><summary><span>{t}</span><Icon n="chevron-right" z={12} className="tw" /></summary><div className="set-more-b">{children}</div></details>
