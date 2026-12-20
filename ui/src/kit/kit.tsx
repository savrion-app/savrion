import { type ButtonHTMLAttributes, type CSSProperties, type ReactNode, useEffect, useId, useLayoutEffect, useRef } from 'react'
import type { AgentKind, TaskState } from '../types'
import { agentName, presetOf, Signal, useSignal } from '../store'
import { useLayer, useUi } from '../ui'
import { icons, type IconName, logos } from './icons'
import './marks.css'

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

const round = { strokeLinecap: 'round', strokeLinejoin: 'round' } as const
export type Sign = 'ask' | 'warn' | 'ready' | 'work' | 'fail' | 'pause' | 'merged' | 'idle'
/// One family: a round shade in the colour of the state with a glyph on it, so the shape says it as well as the colour.
/// Purple is busy (the Savrion mark), amber needs you, red failed, green went well, grey rests.
const tone: Record<Sign, string> = { work: 'vio', ask: 'amb', warn: 'amb', ready: 'grn', fail: 'red', pause: 'gry', merged: 'gry', idle: 'gry' }
const names: Record<Sign, string> = { work: 'Working', ask: 'Asks you', warn: 'Problem', ready: 'Ready', fail: 'Failed', pause: 'Stopped', merged: 'Merged', idle: 'Answered' }
const glyph = (s: Sign) => {
  switch (s) {
    case 'ask': return <path d="M5.25 5.45a1.75 1.75 0 1 1 2.65 1.5c-.55.33-.9.65-.9 1.25M7 10.15v.05" strokeWidth="1.55" {...round} />
    case 'warn': return <path d="M7 3.9v3.6M7 10.05v.05" strokeWidth="1.7" strokeLinecap="round" />
    case 'ready': return <path d="M4.35 7.2l1.85 1.85 3.5-3.9" strokeWidth="1.6" {...round} />
    case 'fail': return <path d="M5 5l4 4M9 5L5 9" strokeWidth="1.6" strokeLinecap="round" />
    case 'pause': return <path d="M5.6 4.9v4.2M8.4 4.9v4.2" strokeWidth="1.6" strokeLinecap="round" />
    case 'merged': return <><path d="M4.75 10.4V5.9a3.4 3.4 0 0 0 3.4 3.4" strokeWidth="1.4" {...round} /><circle cx="4.75" cy="4.7" r="1.3" className="st-dot" /><circle cx="9.3" cy="9.3" r="1.3" className="st-dot" /></>
    case 'idle': return <path d="M3.9 5.2c0-.75.55-1.3 1.3-1.3h3.6c.75 0 1.3.55 1.3 1.3v2.55c0 .75-.55 1.3-1.3 1.3H6.7L5 10.35V9.05c-.65-.1-1.1-.6-1.1-1.3z" className="st-dot" />
    case 'work': return null
  }
}
/// The Savrion mark: busy. Its light breathes behind it.
const Brand = () => <><defs><radialGradient id="st-g" gradientUnits="userSpaceOnUse" cx="10.5" cy="2.5" r="12.2"><stop offset="0" stopColor="var(--logo-0)" /><stop offset=".28" stopColor="var(--logo-1)" /><stop offset=".62" stopColor="var(--logo-2)" /><stop offset="1" stopColor="var(--logo-3)" /></radialGradient>
  <mask id="st-m"><rect width="14" height="14" fill="#fff" /><path d="M.4 10.85C5.6 10.35 9.95 6.45 10.9.35" fill="none" stroke="#000" strokeWidth="1.45" /></mask></defs>
  <circle cx="7" cy="7" r="6.1" fill="url(#st-g)" mask="url(#st-m)" /></>
const Glyph = ({ s, label, z, className }: { s: Sign; label?: string; z: number; className?: string }) =>
  <svg {...(label ? { role: 'img', 'aria-label': label } : { 'aria-hidden': true })} className={className} width={z + 'rem'} height={z + 'rem'} viewBox="0 0 14 14" fill="none">
    {s === 'work' ? <Brand /> : <><circle cx="7" cy="7" r="7" className="st-bg" /><g className="st-fg">{glyph(s)}</g></>}</svg>
/// What moves only moves where it can be seen: a mark that scrolls away stands still.
let seen: IntersectionObserver | undefined
const watch = (e: HTMLElement | null) => {
  if (!e || typeof IntersectionObserver === 'undefined') return
  seen ??= new IntersectionObserver((l) => { for (const x of l) (x.target as HTMLElement).dataset.off = x.isIntersecting ? '' : '1' })
  seen.observe(e); return () => seen!.unobserve(e)
}
/// Done fades from bright to calm in this time after it finished.
const FRESH = 5200
/// The one mark that says how a task is doing, the same everywhere. `live`: a question pulses, as in the list of tasks.
/// `since`: when the state began, so that a task that just finished shines for a moment.
export const Mark = ({ s, z = 14, live, since }: { s: Sign; z?: number; live?: boolean; since?: string }) => {
  const label = names[s], fresh = s === 'ready' && since ? Date.now() - Date.parse(since) : Infinity
  const glow = s === 'work' || (live && s === 'ask'), shine = fresh >= 0 && fresh < FRESH
  if (!glow && !shine) return <Glyph s={s} label={label} z={z} className={cx('i st', 'st-' + tone[s])} />
  return <i ref={watch} className={cx('i st st-w', 'st-' + tone[s])} style={{ '--z': z + 'rem', ...(shine ? { '--ago': -fresh + 'ms' } : null) } as CSSProperties}>
    {glow && <i className={s === 'work' ? 'st-glow' : 'st-call'} />}<Glyph s={s} label={label} z={z} />{shine && <><i className="st-flash" /><Glyph s={s} z={z} className="st-hi" /></>}</i>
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
/// How much of a plan is used: an arc with a round end on a soft track. Calm in the colour of Savrion while there is room, amber
/// when it gets tight and red when it is gone, shifting smoothly in between. A new number fills in. Null: not known, a grey dash.
export const Gauge = ({ p, z = 16 }: { p: number | null; z?: number }) => {
  const id = 'gt' + useId().replace(/[^\w-]/g, ''), w = z * 0.16, r = (z - w) / 2, c = 2 * Math.PI * r, at = p === null ? 0 : Math.min(100, Math.max(0, p)), h = z / 2
  const warm = Math.min(1, Math.max(0, (at - 60) / 25)) * 100, hot = Math.min(1, Math.max(0, (at - 88) / 12)) * 100
  const tone = `color-mix(in oklch, color-mix(in oklch, var(--ion) ${100 - warm}%, var(--st-amb)) ${100 - hot}%, var(--st-red))`
  return <i className={cx('gauge', p === null && 'g-none')} style={{ '--g': tone } as CSSProperties}><svg aria-hidden width={z + 'rem'} height={z + 'rem'} viewBox={`0 0 ${z} ${z}`}>
    <defs><linearGradient id={id} x1="0" y1="0" x2="1" y2="1"><stop offset="0" className="g-t0" /><stop offset="1" className="g-t1" /></linearGradient></defs>
    <circle className="g-track" cx={h} cy={h} r={r} strokeWidth={w} stroke={p === null ? undefined : `url(#${id})`} />
    {p === null ? <path className="g-dash" d={`M${h - z * 0.14} ${h}h${z * 0.28}`} strokeWidth={w * 0.9} /> : <circle className="g-arc" cx={h} cy={h} r={r} strokeWidth={w} strokeDasharray={`${(c * at) / 100} ${c}`} opacity={at > 0 ? 1 : 0} transform={`rotate(-90 ${h} ${h})`} />}</svg></i>
}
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
/// A menu that opens next to what you pressed. Arrows move, Enter takes, Esc closes.
export function Menu({ items, close, label, className, style, head, foot }: { items: MenuItem[]; close: () => void; label: string; className?: string; style?: CSSProperties; head?: ReactNode; foot?: ReactNode }) {
  const box = usePop(close)
  return (
    <div ref={box} className={cx('menu', className)} style={style} role="menu" aria-label={label}>
      {head}
      {items.map((m, i) => m === null ? <hr key={i} /> : (
        <button key={i} type="button" role={m.radio ? 'menuitemradio' : 'menuitem'} aria-checked={m.radio ? !!m.on : undefined} aria-disabled={m.off || undefined} tabIndex={-1}
          className={cx('mi', !!m.sub && 'two', m.on && 'on')} onClick={() => { if (m.off && !m.do) return; close(); m.do?.() }}>
          {m.lead ?? (m.icon && <Icon n={m.icon} z={m.sub ? 18 : 15} className={m.red ? 'red' : undefined} />)}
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
