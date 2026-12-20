import { type ButtonHTMLAttributes, type CSSProperties, type KeyboardEvent as KeyEvent, type ReactNode, useEffect, useId, useLayoutEffect, useRef } from 'react'
import type { AgentKind, TaskState } from '../types'
import { agentName, presetOf, Signal, useSignal } from '../store'
import { useLayer, useUi } from '../ui'
import { icons, type IconName, logos } from './icons'

export const cx = (...a: (string | false | null | undefined)[]) => a.filter(Boolean).join(' ')

export const Icon = ({ n, z = 16, className, label }: { n: IconName; z?: number; className?: string; label?: string }) => (
  <svg {...(label ? { role: 'img', 'aria-label': label } : { 'aria-hidden': true })} className={cx('i', className)} width={z + 'rem'} height={z + 'rem'} viewBox="0 0 24 24" fill="none" stroke="currentColor"
    strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" dangerouslySetInnerHTML={{ __html: icons[n] }} />
)
let brands: typeof import('../agent-brands').brands | null = null, loading = false
const sBrands = new Signal()
/// The logo of an agent that Savrion knows by name. The drawings load the first time one is needed; until then a plain one.
export const BrandLogo = ({ id, z = 14, label }: { id: string; z?: number; label?: string }) => {
  useSignal(sBrands)
  useEffect(() => { if (!brands && !loading) { loading = true; void import('../agent-brands').then((m) => { brands = m.brands; sBrands.fire() }, () => { loading = false }) } }, [])
  const b = brands?.[id]
  return b ? <svg {...(label ? { role: 'img', 'aria-label': label } : { 'aria-hidden': true })} className="i" width={z + 'rem'} height={z + 'rem'} viewBox="0 0 24 24" fill={b.c ?? 'currentColor'} fillRule="evenodd" data-brand={id}
    dangerouslySetInnerHTML={{ __html: b.d }} /> : <Icon n="bot" z={z} label={label} />
}
/// The agents keep the colours of their own logo. Codex: its mark in its own gradient, light violet to deep blue.
export function AgentLogo({ a, z = 14 }: { a: AgentKind; z?: number }) {
  const id = 'g' + useId().replace(/\W/g, '')
  if (a === 'fake' || a.startsWith('acp:')) return a !== 'fake' && presetOf(a) ? <BrandLogo id={presetOf(a)!} z={z} label={agentName(a)} /> : <Icon n="bot" z={z} />
  const codex = a === 'codex'
  return <svg role="img" aria-label={agentName(a)} className={'i ' + a} width={z + 'rem'} height={z + 'rem'} viewBox="0 0 24 24" fill={a === 'claude' ? '#D97757' : codex ? `url(#${id})` : 'currentColor'} fillRule="evenodd">
    {codex && <defs><linearGradient id={id} x1="0" x2="0" y1="0" y2="1"><stop stopColor="#B1A7FF" /><stop offset=".5" stopColor="#7A9DFF" /><stop offset="1" stopColor="#3941FF" /></linearGradient></defs>}
    <g dangerouslySetInnerHTML={{ __html: logos[a as keyof typeof logos] }} /></svg>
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

const State = ({ label, z, spin, children }: { label: string; z: number; spin?: boolean; children: ReactNode }) =>
  <svg role="img" aria-label={label} className={cx('i', spin && 'spin')} width={z + 'rem'} height={z + 'rem'} viewBox="0 0 14 14" fill="none">{children}</svg>
const round = { strokeLinecap: 'round', strokeLinejoin: 'round' } as const
export type Sign = 'ask' | 'warn' | 'ready' | 'work' | 'fail' | 'pause' | 'merged' | 'idle'
/// The one mark that says how a task is doing, the same everywhere.
export const Mark = ({ s, z = 14 }: { s: Sign; z?: number }) => {
  switch (s) {
    case 'ask': return <State label="Asks you" z={z}><circle cx="7" cy="7" r="6" fill="var(--amf)" /><path d="M5.3 5.5a1.7 1.7 0 1 1 2.6 1.5c-.6.35-.9.65-.9 1.2M7 10.3v.1" stroke="var(--ama)" strokeWidth="1.45" {...round} /></State>
    case 'warn': return <State label="Problem" z={z}><path d="M7 1.9L12.7 11.9H1.3z" fill="var(--amf)" stroke="var(--amf)" strokeWidth="1.9" strokeLinejoin="round" /><path d="M7 5v3.2M7 10.6v.1" stroke="var(--ama)" strokeWidth="1.7" strokeLinecap="round" /></State>
    case 'ready': return <State label="Ready" z={z}><circle cx="7" cy="7" r="6" fill="var(--grn)" /><path d="M4.4 7.2l1.8 1.8 3.4-3.8" stroke="var(--on)" strokeWidth="1.5" {...round} /></State>
    case 'fail': return <State label="Failed" z={z}><circle cx="7" cy="7" r="6" fill="var(--red)" /><path d="M4.9 4.9l4.2 4.2M9.1 4.9l-4.2 4.2" stroke="var(--on)" strokeWidth="1.5" strokeLinecap="round" /></State>
    case 'work': return <State label="Working" z={z} spin>{[1, .3, .38, .46, .55, .65, .76, .88].map((o, n) => <path key={n} d="M7 1.3v2.5" transform={`rotate(${n * 45} 7 7)`} stroke="var(--blu)" strokeOpacity={o} strokeWidth="1.5" strokeLinecap="round" />)}</State>
    case 'pause': return <Icon n="pause" z={z} className="dim" label="Stopped" />
    case 'merged': return <Icon n="git-merge" z={z} className="vio" label="Merged" />
    case 'idle': return <Icon n="message-square" z={z} className="dim" label="Answered" />
  }
}
export const signOf = (s: TaskState): Sign => ({ starting: 'work', working: 'work', question: 'ask', stopped: 'pause', failed: 'fail', ready: 'ready', answered: 'idle', done: 'idle', merging: 'work', merged: 'merged' } as const)[s]

export const Ring = ({ p, z = 14, w = 2.2, children }: { p: number; z?: number; w?: number; children?: ReactNode }) => {
  const r = (z - w) / 2, c = 2 * Math.PI * r
  return <span className="ring"><svg aria-hidden width={z + 'rem'} height={z + 'rem'} viewBox={`0 0 ${z} ${z}`}><circle cx={z / 2} cy={z / 2} r={r} fill="none" stroke="var(--l2)" strokeWidth={w} />
    <circle className="fill" cx={z / 2} cy={z / 2} r={r} fill="none" stroke="currentColor" strokeWidth={w} strokeDasharray={`${(c * p) / 100} ${c}`} transform={`rotate(-90 ${z / 2} ${z / 2})`} /></svg>{children && <b>{children}</b>}</span>
}
/// How full something is: a plan, or the memory of a chat. A still arc in one colour on a soft disc, so it never reads as
/// something that loads. It doesn't turn; a new number glides to its place. `children`: the number in the middle, for a large one.
export const Meter = ({ p, z = 16, tone, children }: { p: number; z?: number; tone?: '' | 'soon' | 'full'; children?: ReactNode }) =>
  <i aria-hidden className={cx('meter', tone)} style={{ '--p': p, '--z': z + 'rem' } as CSSProperties}>{children && <b>{children}</b>}</i>
/// Goes around what scrolls, for a bar that lies over the content instead of next to it. So a coloured line runs to the edge.
export function Over({ children }: { children: ReactNode }) {
  const el = useRef<HTMLDivElement>(null), inner = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const bar = el.current!.firstElementChild as HTMLElement, box = el.current!.parentElement!
    const size = () => { const h = box.clientHeight, all = box.scrollHeight, t = Math.max(32, (h * h) / all); return { t, way: h - t - 4, far: all - h } }
    const place = () => { const { t, way, far } = size(); bar.style.display = far > 1 ? '' : 'none'; bar.style.height = t + 'px'; bar.style.transform = `translateY(${2 + (way * box.scrollTop) / Math.max(1, far)}px)` }
    const hold = (e: PointerEvent) => {
      const y = e.clientY, from = box.scrollTop, { way, far } = size()
      e.preventDefault(); bar.setPointerCapture(e.pointerId)
      const drag = (m: PointerEvent) => { box.scrollTop = from + ((m.clientY - y) * far) / way }
      bar.addEventListener('pointermove', drag); bar.addEventListener('lostpointercapture', () => bar.removeEventListener('pointermove', drag), { once: true })
    }
    const ro = new ResizeObserver(place)
    place(); ro.observe(box); ro.observe(inner.current!); box.addEventListener('scroll', place, { passive: true }); bar.addEventListener('pointerdown', hold)
    return () => { ro.disconnect(); box.removeEventListener('scroll', place); bar.removeEventListener('pointerdown', hold) }
  }, [])
  return <><div ref={el} className="over-bar" aria-hidden><i /></div><div ref={inner}>{children}</div></>
}
export const Pm = ({ a, d }: { a: number; d: number }) => (a || d) ? <span className="pm" aria-label={`${a} lines added, ${d} removed`}>{a > 0 && <i>+{a}</i>}{d > 0 && <u>−{d}</u>}</span> : null

/// A card for anything that stops an agent: the mark, the question, what it is about, the answers.
export const Card = ({ mark, title, n, children, acts, label }: { mark: ReactNode; title: ReactNode; n?: ReactNode; children?: ReactNode; acts?: ReactNode; label?: string }) => (
  <section className="card" aria-label={label ?? (typeof title === 'string' ? title : undefined)}>
    <div className="card-t">{mark}<h2>{title}</h2>{n && <small>{n}</small>}</div>
    <div className="card-b" tabIndex={-1}>{children}</div>
    {acts && <div className="acts">{acts}</div>}
  </section>
)

export type MenuItem = null | { t: ReactNode; sub?: ReactNode; icon?: IconName; lead?: ReactNode; r?: ReactNode; on?: boolean; radio?: boolean; red?: boolean; off?: boolean; do?: () => void }
/// Groups of items, with a quiet line between groups and no empty group. Red items always stand last, in a group of their own.
export const groups = (...g: (MenuItem[] | false | null | undefined)[]): MenuItem[] => {
  const all = g.filter((x): x is MenuItem[] => !!x).map((x) => x.filter((m) => m !== null)), red = all.flatMap((x) => x.filter((m) => m!.red))
  return [...all.map((x) => x.filter((m) => !m!.red)), red].filter((x) => x.length).flatMap((x, i) => (i ? [null, ...x] : x))
}
/// A menu that opens next to what you pressed. Arrows move, Enter takes, Esc closes, and a letter goes to the next item that starts with it.
export function Menu({ items, close, label, className, style, head, foot }: { items: MenuItem[]; close: () => void; label: string; className?: string; style?: CSSProperties; head?: ReactNode; foot?: ReactNode }) {
  const box = usePop(close)
  // No line at the top, at the bottom or twice in a row, whatever was left out.
  const shown = items.filter((m, i) => m !== null || (i > 0 && items[i - 1] !== null && items.slice(i + 1).some((x) => x !== null)))
  const letter = (e: KeyEvent) => {
    if (e.key.length !== 1 || e.ctrlKey || e.altKey || e.metaKey || !/\p{L}|\p{N}/u.test(e.key) || (e.target as HTMLElement).matches('input,textarea')) return
    const all = [...box.current!.querySelectorAll<HTMLElement>('.mi')], i = all.indexOf(document.activeElement as HTMLElement), k = e.key.toLowerCase()
    const next = [...all.slice(i + 1), ...all.slice(0, i + 1)].find((x) => x.querySelector('.mi-t b')?.textContent?.trim().toLowerCase().startsWith(k))
    if (next) { e.preventDefault(); next.focus() }
  }
  return (
    <div ref={box} className={cx('menu', className)} style={style} role="menu" aria-label={label} onKeyDown={letter}>
      {head}
      {shown.map((m, i) => m === null ? <hr key={i} role="separator" /> : (
        <button key={i} type="button" role={m.radio ? 'menuitemradio' : 'menuitem'} aria-checked={m.radio ? !!m.on : undefined} aria-disabled={m.off || undefined} aria-keyshortcuts={typeof m.r === 'string' && /^(Ctrl|Alt|Shift|F\d|Del|Enter)/.test(m.r) ? m.r.replace('Del', 'Delete').replace(/ /g, '+') : undefined} tabIndex={-1}
          className={cx('mi', !!m.sub && 'two', m.on && 'on', m.red && 'red')} onClick={() => { if (m.off && !m.do) return; close(); m.do?.() }}>
          {m.lead ?? (m.icon && <Icon n={m.icon} z={m.sub ? 18 : 15} />)}
          <span className="mi-t"><b title={typeof m.t === 'string' ? m.t : undefined}>{m.t}</b>{m.sub && <small title={typeof m.sub === 'string' ? m.sub : undefined}>{m.sub}</small>}</span>
          {m.r && <span className="mi-r">{m.r}</span>}{m.radio && <span className="mi-c">{m.on && <Icon n="check" z={15} />}</span>}
        </button>
      ))}
      {foot}
    </div>
  )
}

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

const hm = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit' })
const day = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short' })
export const clock = (at: string) => { const d = new Date(at); return d.toDateString() === new Date().toDateString() ? hm.format(d) : `${day.format(d)}, ${hm.format(d)}` }
export function took(ms: number) {
  const s = Math.max(1, Math.round(ms / 1000)), m = Math.floor(s / 60)
  return s < 60 ? `${s}s` : m < 60 ? `${m}m${s % 60 ? ` ${s % 60}s` : ''}` : `${Math.floor(m / 60)}h${m % 60 ? ` ${m % 60}m` : ''}`
}
export function ago(at: string) {
  const m = Math.floor((Date.now() - Date.parse(at)) / 60000)
  return m < 1 ? 'now' : m < 60 ? `${m}m` : m < 1440 ? `${Math.floor(m / 60)}h` : `${Math.floor(m / 1440)}d`
}
export const count = (n: number, one: string, many = one + 's') => `${n.toLocaleString('en')} ${n === 1 ? one : many}`
export const fileIcon = (p: string): IconName => p.endsWith('/') ? 'folder' : /\.(png|jpe?g|gif|webp|svg|ico|avif)$/i.test(p) ? 'image' : /test|spec/.test(p) ? 'flask-conical' : /\.[jt]sx$/.test(p) ? 'component' : /\.sql$/.test(p) ? 'database' : /(^|\/)package.*json$|lock/.test(p) ? 'package' : /\.(docx?|pdf|md|txt|rtf|odt|pptx?)$/i.test(p) ? 'file-text' : /\.(xlsx?|csv|tsv|ods)$/i.test(p) ? 'file-sheet' : 'file-code'
/// A folder has a / at its end, and that one belongs to its name.
const cut = (p: string) => p.slice(0, -1).lastIndexOf('/') + 1
export const base = (p: string) => p.slice(cut(p))
export const dir = (p: string) => p.slice(0, cut(p))

/// When there is nothing to show: one short title, at most one line of help, and the one thing to do next.
/// `page` fills a whole page and stands in its middle; `low` is a quiet line in a list, such as a search without a result.
export const Empty = ({ t, help, act, k, live }: { t: ReactNode; help?: ReactNode; act?: ReactNode; k?: 'page' | 'low'; live?: boolean }) =>
  <div className={cx('blank', k)} role={live ? 'status' : undefined}><b className="blank-t" dir="auto">{t}</b>{help && <p className="blank-h">{help}</p>}{act && <div className="blank-a">{act}</div>}</div>
