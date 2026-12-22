import { type ButtonHTMLAttributes, type CSSProperties, type ReactNode, useEffect, useId, useLayoutEffect, useReducer, useRef } from 'react'
import type { AgentKind, TaskState } from '../types'
import { agentName, presetOf, Signal, useSignal } from '../store'
import { useLayer, useUi } from '../ui'
import { piece } from '../part'
import { type IconName, iconOf, logos, readIcons } from './icons'
export { Card, Over, Ring } from './more'

export const cx = (...a: (string | false | null | undefined)[]) => a.filter(Boolean).join(' ')

/// How thick the lines of an icon are, on its grid of 24. On the screen they look the same at every size: 1.5 px at 18, 1.35 at 14.
/// A tiny arrow only says that something opens, so it stays thinner.
export const lineOf = (z: number, n = '') => (z < 15 && /^(chevron|arrow)/.test(n) ? 2 : Math.round((19.8 / z + 0.9) * 100) / 100)
type IconProps = { n: IconName; z?: number; className?: string; label?: string; s?: Sign }
export const Icon = (p: IconProps) => { const d = iconOf(p.n); return d === undefined ? <LateIcon {...p} /> : lines(p, d) }
/// One that isn't read yet: its place is there at once, and it's drawn as soon as it can.
function LateIcon(p: IconProps) {
  const [, again] = useReducer((n: number) => n + 1, 0)
  useEffect(() => { let on = true; void readIcons().then(() => { if (on) again() }); return () => { on = false } }, [])
  return lines(p, iconOf(p.n) ?? '')
}
const lines = ({ n, z = 16, className, label, s }: IconProps, d: string) => (
  <svg data-s={s} {...(label ? { role: 'img', 'aria-label': label } : { 'aria-hidden': true })} className={cx('i', className)} width={z + 'rem'} height={z + 'rem'} viewBox="0 0 24 24" fill="none" stroke="currentColor"
    strokeWidth={lineOf(z, n)} strokeLinecap="round" strokeLinejoin="round" dangerouslySetInnerHTML={{ __html: d }} />
)
let brands: typeof import('../agent-brands').brands | null = null, loading = false
const sBrands = new Signal()
/// The logo of an agent that Savrion knows by name. The drawings load the first time one is needed; until then a plain one.
/// A drawing with a gradient names it with `$`: each logo on the screen gets its own names.
export const BrandLogo = ({ id, z = 14, label }: { id: string; z?: number; label?: string }) => {
  useSignal(sBrands)
  const own = 'b' + useId().replace(/\W/g, '')
  useEffect(() => { if (!brands && !loading) { loading = true; void import('../agent-brands').then((m) => { brands = m.brands; sBrands.fire() }, () => { loading = false }) } }, [])
  const b = brands?.[id]
  return b ? <svg {...(label ? { role: 'img', 'aria-label': label } : { 'aria-hidden': true })} className="i" width={z + 'rem'} height={z + 'rem'} viewBox="0 0 24 24" fill={b.c ?? 'currentColor'} fillRule="evenodd" data-brand={id}
    dangerouslySetInnerHTML={{ __html: b.d.includes('$') ? b.d.replaceAll('$', own) : b.d }} /> : <Icon n="bot" z={z} label={label} />
}
/// The agents keep the colours of their own logo. Codex shows the OpenAI mark in the colour of the text, as OpenAI does.
export function AgentLogo({ a, z = 14 }: { a: AgentKind; z?: number }) {
  if (a === 'fake' || a.startsWith('acp:')) return a !== 'fake' && presetOf(a) ? <BrandLogo id={presetOf(a)!} z={z} label={agentName(a)} /> : <Icon n="bot" z={z} />
  return <svg role="img" aria-label={agentName(a)} className={'i ' + a} width={z + 'rem'} height={z + 'rem'} viewBox="0 0 24 24" fill={a === 'claude' ? '#D97757' : 'currentColor'} fillRule="evenodd"
    dangerouslySetInnerHTML={{ __html: logos[a as keyof typeof logos] }} />
}
export const Savrion = ({ z = 18 }: { z?: number }) => (
  <svg aria-hidden width={z + 'rem'} height={z + 'rem'} viewBox="0 0 20 20" className="i">
    <defs><radialGradient id={'mk' + z} gradientUnits="userSpaceOnUse" cx="15" cy="3.5" r="17.5"><stop offset="0" stopColor="var(--logo-0)" /><stop offset=".28" stopColor="var(--logo-1)" /><stop offset=".62" stopColor="var(--logo-2)" /><stop offset="1" stopColor="var(--logo-3)" /></radialGradient></defs>
    <mask id={'mm' + z}><rect width="20" height="20" fill="#fff" /><path d="M0.5 15.5C8 14.8 14.2 9.2 15.6 0.5" fill="none" stroke="#000" strokeWidth="2.1" /></mask>
    <circle cx="10" cy="10" r="8.7" fill={`url(#mk${z})`} mask={`url(#mm${z})`} />
  </svg>
)

type BProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, 'type'> & {
  icon?: IconName; k?: 'pri' | 'def' | 'gho'; h?: number; keys?: string; lab?: string; after?: ReactNode; off?: boolean
}
/// Every button. `lab` is needed when there is no text. `off` keeps it in place, grey, with the reason next to it.
export const B = ({ icon, k = 'def', h = 28, keys, lab, after, off, className, children, style, ...p }: BProps) => (
  <button type="button" aria-label={lab} title={lab} aria-disabled={off || undefined} {...p} onClick={off ? undefined : p.onClick}
    className={cx('b', k, !children && 'only', !!icon && !!children && 'has', className)} style={h === 28 ? style : ({ '--h': h, ...style } as CSSProperties)}>
    {icon && <Icon n={icon} z={children ? 14 : 16} />}{children}{keys && <>{' '}<span className="kbd">{keys}</span></>}{after}
  </button>
)
export const Pick = ({ lead, children, ...p }: { lead?: ReactNode } & ButtonHTMLAttributes<HTMLButtonElement>) => (
  <button type="button" title={typeof children === 'string' ? children : undefined} {...p} className={cx('pick', p.className)}>{lead}<span>{children}</span><Icon n="chevron-down" z={12} /></button>
)

const State = ({ s, label, z, className = 'i', children }: { s: Sign; label: string; z: number; className?: string; children: ReactNode }) =>
  <svg data-s={s} role="img" aria-label={label} className={className} width={z + 'rem'} height={z + 'rem'} viewBox="0 0 14 14" fill="none">{children}</svg>
/// What turns is a box around the drawing: a drawing that turns by itself has the page make a new frame 60 times a second, a box leaves it
/// to the graphics card. `data` is a tag that no style names, so rules for a `span` in a row leave it alone.
const Turning = ({ z, children }: { z: number; children: ReactNode }) => <data className="i spin" style={{ '--z': z + 'rem' } as CSSProperties}>{children}</data>
const round = { strokeLinecap: 'round', strokeLinejoin: 'round' } as const
export type Sign = 'ask' | 'warn' | 'ready' | 'work' | 'fail' | 'pause' | 'merged' | 'idle' | 'done' | 'wait'
/// The one mark that says how a task is doing, the same everywhere.
export const Mark = ({ s, z = 14 }: { s: Sign; z?: number }) => {
  switch (s) {
    case 'ask': return <State s={s} label="Asks you" z={z}><circle cx="7" cy="7" r="6" fill="var(--amf)" /><path d="M5.3 5.5a1.7 1.7 0 1 1 2.6 1.5c-.6.35-.9.65-.9 1.2M7 10.3v.1" stroke="var(--ama)" strokeWidth="1.45" {...round} /></State>
    case 'warn': return <State s={s} label="Problem" z={z}><path d="M7 1.9L12.7 11.9H1.3z" fill="var(--amf)" stroke="var(--amf)" strokeWidth="1.9" strokeLinejoin="round" /><path d="M7 5v3.2M7 10.6v.1" stroke="var(--ama)" strokeWidth="1.7" strokeLinecap="round" /></State>
    case 'ready': return <State s={s} label="Ready" z={z}><circle cx="7" cy="7" r="6" fill="var(--grn)" /><path d="M4.4 7.2l1.8 1.8 3.4-3.8" stroke="var(--on)" strokeWidth="1.5" {...round} /></State>
    case 'fail': return <State s={s} label="Failed" z={z}><circle cx="7" cy="7" r="6" fill="var(--red)" /><path d="M4.9 4.9l4.2 4.2M9.1 4.9l-4.2 4.2" stroke="var(--on)" strokeWidth="1.5" strokeLinecap="round" /></State>
    case 'work': return <Turning z={z}><State s={s} label="Working" z={z} className="">{[1, .3, .38, .46, .55, .65, .76, .88].map((o, n) => <path key={n} d="M7 1.3v2.5" transform={`rotate(${n * 45} 7 7)`} stroke="var(--blu)" strokeOpacity={o} strokeWidth="1.5" strokeLinecap="round" />)}</State></Turning>
    // Round like the others, but quiet: nothing went wrong and nothing asks for you.
    case 'pause': return <State s={s} label="Stopped" z={z}><circle cx="7" cy="7" r="6" fill="var(--d)" fillOpacity=".3" /><path d="M5.4 4.9v4.2M8.6 4.9v4.2" stroke="var(--t)" strokeWidth="1.5" strokeLinecap="round" /></State>
    case 'wait': return <Icon n="clock" z={z} className="dim" label="Waits for its agent" s={s} />
    case 'merged': return <Icon n="git-merge" z={z} className="vio" label="Merged" s={s} />
    // What is done looks done, whether there is something to look over or not.
    case 'done': return <State s={s} label="Answered" z={z}><circle cx="7" cy="7" r="6" fill="var(--grn)" /><path d="M4.4 7.2l1.8 1.8 3.4-3.8" stroke="var(--on)" strokeWidth="1.5" {...round} /></State>
    case 'idle': return <Icon n="message-square" z={z} className="dim" label="Answered" s={s} />
  }
}
export const signOf = (s: TaskState): Sign => ({ starting: 'work', working: 'work', question: 'ask', stopped: 'pause', failed: 'fail', ready: 'ready', answered: 'done', done: 'done', merging: 'work', merged: 'merged' } as const)[s]

/// How full something is: a plan, or the memory of a chat. A still arc in one colour on a soft disc, so it never reads as
/// something that loads. It doesn't turn; a new number glides to its place. `children`: the number in the middle, for a large one.
export const Meter = ({ p, z = 16, tone, children }: { p: number; z?: number; tone?: '' | 'soon' | 'full'; children?: ReactNode }) =>
  <i aria-hidden className={cx('meter', tone)} style={{ '--p': p, '--z': z + 'rem' } as CSSProperties}>{children && <b>{children}</b>}</i>
export const Pm = ({ a, d }: { a: number; d: number }) => (a || d) ? <span className="pm" aria-label={`${a} lines added, ${d} removed`}>{a > 0 && <i>+{a}</i>}{d > 0 && <u>−{d}</u>}</span> : null

export type MenuItem = null | { t: ReactNode; sub?: ReactNode; icon?: IconName; lead?: ReactNode; r?: ReactNode; on?: boolean; radio?: boolean; red?: boolean; off?: boolean; do?: () => void }
/// Groups of items, with a quiet line between groups and no empty group. Red items always stand last, in a group of their own.
export const groups = (...g: (MenuItem[] | false | null | undefined)[]): MenuItem[] => {
  const all = g.filter((x): x is MenuItem[] => !!x).map((x) => x.filter((m) => m !== null)), red = all.flatMap((x) => x.filter((m) => m!.red))
  return [...all.map((x) => x.filter((m) => !m!.red)), red].filter((x) => x.length).flatMap((x, i) => (i ? [null, ...x] : x))
}
/// A menu that opens next to what you pressed. It comes in a file of its own (menu.tsx), read right after the first
/// drawing, so that the first script stays small; the very first menu can open a moment later than the others.
export const Menu = piece(() => import('./menu').then((m) => m.Menu))

/// Keyboard, outside click and place for anything that pops up. Gives the focus back when it closes.
export function usePop(close: () => void) {
  const box = useRef<HTMLDivElement>(null), first = useRef(true)
  useLayer(close); useUi()
  // Keep it inside the window, whatever opened it and however the window changes.
  useLayoutEffect(() => {
    const el = box.current!
    el.style.translate = ''
    const a = el.getAnimations(); a.forEach((x) => x.finish())
    // The New task screen cuts off a menu that sticks out, also next to a sidebar on the right.
    const r = el.getBoundingClientRect(), on = el.matches('.menu') ? el.closest('.start')?.getBoundingClientRect() : undefined, dx = Math.max((on?.left ?? 0) + 8 - r.left, Math.min(0, (on?.right ?? innerWidth) - 8 - r.right)), dy = Math.max(8 - r.top, Math.min(0, innerHeight - 8 - r.bottom))
    if (dx || dy) el.style.translate = `${dx}px ${dy}px`
    if (first.current) a.forEach((x) => x.play())
    first.current = false
  })
  useLayoutEffect(() => {
    const el = box.current!, back = document.activeElement as HTMLElement | null
    ;(el.querySelector<HTMLElement>('[aria-checked=true],[aria-selected=true],[data-first]') ?? el.querySelector<HTMLElement>('button,input') ?? el).focus({ preventScroll: true })
    return () => { if (!document.activeElement || document.activeElement === document.body || el.contains(document.activeElement)) back?.focus({ preventScroll: true }) }
  }, [])
  useEffect(() => {
    const el = box.current!
    const key = (e: KeyboardEvent) => {
      const down = e.key === 'ArrowDown', up = e.key === 'ArrowUp'
      if (!down && !up && e.key !== 'Home' && e.key !== 'End' && e.key !== 'Tab') return
      // In a text these keys move the cursor, and between choices of one group they choose.
      if (e.key !== 'Tab' && (e.target as HTMLElement).matches('textarea,select,[type=radio]')) return
      const all = [...el.querySelectorAll<HTMLElement>('button,input,textarea,select,summary,a[href]')].filter((x) => x.offsetParent && !(x as HTMLInputElement).disabled && ((x as HTMLInputElement).type !== 'radio' || (x as HTMLInputElement).checked || x === document.activeElement)), i = all.indexOf(document.activeElement as HTMLElement)
      if (!all.length) return
      e.preventDefault()
      all[e.key === 'Home' ? 0 : e.key === 'End' ? all.length - 1 : (i + (up || (e.key === 'Tab' && e.shiftKey) ? -1 + all.length : 1)) % all.length].focus()
    }
    const out = (e: PointerEvent) => {
      // A question above this window can have a separate root. Its backdrop dismisses only that question.
      const target = e.target as Element, above = target.closest?.('[data-nested-dialog]')
      if (above && !above.contains(el)) return
      if (!el.contains(target) && !target.closest?.('[data-opens=on]')) close()
    }
    el.addEventListener('keydown', key); document.addEventListener('pointerdown', out, true)
    return () => { el.removeEventListener('keydown', key); document.removeEventListener('pointerdown', out, true) }
  })
  return box
}

/// A window in the middle, for the few things that need one.
export function Dialog({ close, label, children, className }: { close: () => void; label: string; children: ReactNode; className?: string }) {
  const box = usePop(close)
  return <div className="scrim"><div ref={box} className={cx('dialog', className)} role="dialog" aria-modal aria-label={label} tabIndex={-1}>{children}</div></div>
}

export { clock } from '../times'
export function took(ms: number) {
  const s = Math.max(1, Math.round(ms / 1000)), m = Math.floor(s / 60)
  return s < 60 ? `${s}s` : m < 60 ? `${m}m${s % 60 ? ` ${s % 60}s` : ''}` : `${Math.floor(m / 60)}h${m % 60 ? ` ${m % 60}m` : ''}`
}
export function ago(at: string) {
  const m = Math.floor((Date.now() - Date.parse(at)) / 60000)
  return m < 1 ? 'now' : m < 60 ? `${m}m` : m < 1440 ? `${Math.floor(m / 60)}h` : `${Math.floor(m / 1440)}d`
}
export const count = (n: number, one: string, many = one + 's') => `${n.toLocaleString('en')} ${n === 1 ? one : many}`
export const fileIcon = (p: string): IconName => p.endsWith('/') ? 'folder' : /\.(png|jpe?g|gif|webp|bmp|svg|ico|avif)$/i.test(p) ? 'image' : /\.(mp4|m4v|webm|mov|mkv|avi)$/i.test(p) ? 'play' : /\.(mp3|m4a|aac|wav|ogg|oga|opus|flac)$/i.test(p) ? 'volume' : /test|spec/.test(p) ? 'flask-conical' : /\.[jt]sx$/.test(p) ? 'component' : /\.sql$/.test(p) ? 'database' : /(^|\/)package.*json$|lock/.test(p) ? 'package' : /\.(docx?|pdf|md|txt|rtf|odt|pptx?)$/i.test(p) ? 'file-text' : /\.(xlsx?|csv|tsv|ods)$/i.test(p) ? 'file-sheet' : 'file-code'
/// A folder has a / at its end, and that one belongs to its name.
const cut = (p: string) => p.slice(0, -1).lastIndexOf('/') + 1
export const base = (p: string) => p.slice(cut(p))
export const dir = (p: string) => p.slice(0, cut(p))

