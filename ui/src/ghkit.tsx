import './github.css'
import { type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { useOnce } from './ask'
import { hubs, listOf, issuesOf, person, riskName, shownProjects, type Sort, type Trouble, troublesOf, useHubs } from './github'
import { B, clock, count, cx, Icon, lineOf, Mark, Menu } from './kit/kit'
import { Ring } from './kit/more'
import { ovOnly } from './nav'
import { useOnline } from './firstrun'
import { OfflineRow } from './offline'
import { shownText } from './shown'
import { sAny, shell, useSignal, useWorld } from './store'
import type { Ci, Pull } from './types'
import { go, narrow, tight, useUi, useView, type View } from './ui'
import { connect } from './ghconnect'

/// The small parts that the pages about GitHub share.

// From Lucide, except the logo: that is GitHub's own mark.
const own = {
  pull: "<circle cx='18' cy='18' r='3'/><circle cx='6' cy='6' r='3'/><path d='M13 6h3a2 2 0 0 1 2 2v7M6 9v12'/>",
  issue: "<circle cx='12' cy='12' r='10'/><circle cx='12' cy='12' r='1.2' fill='currentColor'/>",
  wrench: "<path d='M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z'/>",
  off: "<path d='M12 20h.01M8.5 16.43a5 5 0 0 1 7 0M5 12.86a10 10 0 0 1 5.17-2.69M19 12.86a10 10 0 0 0-2-1.52M2 8.82a15 15 0 0 1 4.18-2.64M22 8.82a15 15 0 0 0-11.29-3.76M2 2l20 20'/>",
  clash: "<path d='M3 12h6M6 9l3 3-3 3M21 12h-6M18 9l-3 3 3 3'/>",
  push: "<path d='M12 3.5V15M7 8l4.3-4.3a1 1 0 0 1 1.4 0L17 8M5 21h14'/>",
  log: "<path d='M13.9 2H7a3 3 0 0 0-3 3v14a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3V8.1a3 3 0 0 0-.88-2.12l-3.1-3.1A3 3 0 0 0 13.9 2z'/><path d='M14 2v4a2 2 0 0 0 2 2h4M8 13h8M8 17h5'/>",
  label: "<path d='M12.6 2.6A2 2 0 0 0 11.2 2H4a2 2 0 0 0-2 2v7.2a2 2 0 0 0 .6 1.4l8.7 8.7a2.4 2.4 0 0 0 3.4 0l6.6-6.6a2.4 2.4 0 0 0 0-3.4z'/><circle cx='7.5' cy='7.5' r='.6' fill='currentColor'/>",
}
export const GhIcon = ({ n, z = 16, className }: { n: keyof typeof own; z?: number; className?: string }) => <svg aria-hidden className={cx('i', className)} width={z + 'rem'} height={z + 'rem'} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={lineOf(z)} strokeLinecap="round" strokeLinejoin="round" dangerouslySetInnerHTML={{ __html: own[n] }} />
export const GhLogo = ({ z = 16 }: { z?: number }) => <svg aria-hidden className="i" width={z + 'rem'} height={z + 'rem'} viewBox="0 0 24 24" fill="currentColor"><path d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12" /></svg>

// The same person always has the same colour.
const hues = ['#3F6F91', '#6A51A3', '#8C4A69', '#3C7562', '#86603A', '#4C5FA8', '#7A4F8C', '#5F6F3C']
/// A letter in a circle. Their picture would come from the internet, so it doesn't.
export const Who = ({ who, z = 18 }: { who: string; z?: number }) => {
  let h = 0; for (const c of who.toLowerCase()) h = (h * 31 + c.charCodeAt(0)) >>> 0
  return <span className="who" aria-hidden style={{ width: z + 'rem', height: z + 'rem', background: hues[h % hues.length], fontSize: Math.round(z * 0.55) + 'rem' }}>{[...person(who)][0]?.toUpperCase() ?? '?'}</span>
}
export const Risk = ({ p }: { p: Pull }) => <span className={cx('risk', p.risk)} title={p.risk_why ?? undefined}><i aria-hidden><i /><i /><i /></i>{riskName[p.risk]}</span>
const ciWords = { passed: 'passed', failed: 'failed', running: 'runs', waiting: 'waits', skipped: 'skipped' } as const
/// One small line for each check. With many of them each stands for a few.
export function Segs({ ci }: { ci: Ci[] }) {
  if (!ci.length) return null
  const rank = { failed: 0, running: 1, waiting: 2, passed: 3, skipped: 4 }, all = [...ci].sort((a, b) => rank[b.state] - rank[a.state]), words = (['failed', 'running', 'waiting', 'passed', 'skipped'] as const).flatMap((s) => { const n = ci.filter((c) => c.state === s).length; return n ? [`${n} ${ciWords[s]}`] : [] }).join(', ')
  const step = Math.ceil(all.length / 8), cut = all.length > 8 ? all.filter((c, i) => i % step === 0 || c.state === 'failed').slice(-8) : all
  return <span className="segs-ci" role="img" aria-label={`Checks: ${words}`} title={`Checks: ${words}`}>{cut.map((c, i) => <i key={i} className={c.state} />)}</span>
}
const Svg = ({ label, children }: { label: string; children: ReactNode }) => <svg role="img" aria-label={label} className="i" width="14rem" height="14rem" viewBox="0 0 14 14" fill="none">{children}</svg>
export function PullMark({ s, p }: { s: Sort; p?: Pull }) {
  if (s === 'fail' || s === 'ready' || s === 'ask' || s === 'warn') return <Mark s={s} />
  if (s === 'merging') return p?.merging && !p.merging.started && !p.merging.until ? <Svg label="Waits for CI"><circle cx="7" cy="7" r="5.4" stroke="var(--vio)" strokeWidth="1.3" strokeDasharray="2.6 2" /></Svg> : <Mark s="work" />
  if (s === 'draft') return <Svg label="Draft"><circle cx="7" cy="7" r="5.4" stroke="var(--d)" strokeWidth="1.3" strokeDasharray="2.2 1.9" /></Svg>
  if (s === 'ci') { const n = p?.ci.length ?? 1, part = Math.max(0.06, (p?.ci.filter((c) => c.state !== 'running' && c.state !== 'waiting').length ?? 0) / n); return <span className="pie" role="img" aria-label="CI runs"><Ring p={part * 100} z={14} w={2.4} /></span> }
  return <Svg label="Waits for someone else"><circle cx="7" cy="7" r="5.6" stroke="var(--d)" strokeWidth="1.2" /><path d="M7 3.9V7l2 1.3" stroke="var(--d)" strokeWidth="1.2" strokeLinecap="round" strokeLinejoin="round" /></Svg>
}
export const CiMark = ({ c }: { c: Ci }) => c.state === 'failed' ? <Mark s="fail" /> : c.state === 'passed' ? <Mark s="ready" /> : c.state === 'running' ? <Mark s="work" /> : <Svg label={c.state === 'skipped' ? 'Skipped' : 'Waits'}><circle cx="7" cy="7" r="5.4" stroke="var(--chk)" strokeWidth="1.2" />{c.state === 'skipped' && <path d="M4.6 9.4l4.8-4.8" stroke="var(--chk)" strokeWidth="1.2" strokeLinecap="round" />}</Svg>
export const Open = ({ url, text = 'Open on GitHub', lab, h }: { url: string; text?: string; lab?: boolean; h?: number }) => <B k="gho" h={h} icon="external-link" lab={lab ? text : undefined} onClick={() => visit(url)}>{lab ? undefined : text}</B>
/// Only pages of GitHub itself open without a question. The engine gives nothing else, and this makes sure.
export const visit = (url: string) => { if (/^https:\/\/([\w-]+\.)*github\.com\//i.test(url)) shell()?.openUrl(url) }

// ---------- the three views in the title bar

type Hub = 'overview' | 'pulls' | 'issues'
const titles: Record<Hub, string> = { overview: 'Overview', pulls: 'Pull requests', issues: 'Issues' }
const to = (at: Hub): View => ({ at })
/// `chip`: what the list shows when that isn't a project.
export function Views({ on, chip: other, clear = () => ovOnly.set(null) }: { on: Hub; chip?: string; clear?: () => void }) {
  useHubs(); useSignal(sAny); useUi(); const w = useWorld(), all = shownProjects(), [open, setOpen] = useState(false), [need, setNeed] = useState(0), at = useRef<HTMLElement>(null), small = narrow() || need > 0
  useEffect(() => setOpen(false), [small])
  // Large text, a long language or a project beside them: what doesn't fit next to each other becomes one button.
  useLayoutEffect(() => {
    const me = at.current, box = me?.parentElement; if (!me || !box) return
    const fit = () => setNeed((was) => (was ? (box.clientWidth >= was ? 0 : was) : me.matches('.views') && box.scrollWidth > box.clientWidth + 1 ? box.scrollWidth : 0))
    const o = new ResizeObserver(fit); o.observe(box); o.observe(me); fit(); return () => o.disconnect()
  }, [small])
  const n: Record<Hub, number> = { overview: 0, pulls: listOf(all).you.length, issues: issuesOf(all).filter((x) => x.i.mine).length }, p = ovOnly.id ? w.projects.get(ovOnly.id) : undefined
  const words = (v: Hub) => v === 'pulls' ? `${titles[v]}${n[v] ? ` ${n[v]}, waiting for you` : ''}` : `${titles[v]}${n[v] ? ` ${n[v]}, for you` : ''}`
  const chip = (p || other) && !tight() && <span className="ov-chip"><span title={p?.folder}>{other ?? shownText(p!.name)}</span><B k="gho" h={26} icon="x" lab="Show all projects, Esc" onClick={clear} /></span>
  if (small) return <><span ref={at} className="drop down views-s"><h1><button type="button" className="views-b" aria-haspopup="menu" aria-expanded={open} data-opens={open ? 'on' : undefined} title={titles[on]} onClick={() => setOpen(!open)}><span>{titles[on]}</span>{n[on] > 0 && <em>{n[on]}</em>}<Icon n="chevron-down" z={14} /></button></h1>
    {open && <Menu label="Views" close={() => setOpen(false)} items={(['overview', 'pulls', 'issues'] as const).map((v) => ({ t: titles[v], radio: true, on: v === on, r: n[v] || undefined, do: () => go(to(v)) }))} />}</span>{chip}</>
  return <><nav ref={at} className="views" aria-label="Views">{(['overview', 'pulls', 'issues'] as const).map((v) => <span key={v} role={v === on ? 'heading' : undefined} aria-level={v === on ? 1 : undefined}><button type="button" aria-current={v === on ? 'page' : undefined} aria-label={words(v)} onClick={() => go(to(v))}>{titles[v]}{n[v] > 0 && <>{' '}<em key={n[v]}>{n[v]}</em></>}</button></span>)}</nav>{chip}</>
}

// ---------- what stands in the way, with its way out

export function Troubles({ again, at }: { again: () => void; /** When the list was last right. */ at: string | null }) {
  const w = useWorld(), list = troublesOf(shownProjects()), [busy, once] = useOnce(), [, tick] = useState(0)
  // A wait that is over asks again by itself.
  const until = list.find((t) => t.until)?.until ?? null
  useEffect(() => { if (!until) return; const i = setTimeout(() => { tick((n) => n + 1); again() }, Math.min(2 ** 31 - 1, Math.max(1000, Date.parse(until) - Date.now() + 1000))); return () => clearTimeout(i) }, [until])
  const retry = <B k="gho" h={26} off={busy} onClick={() => once(async () => again())}>Try now</B>, kept = at ? `This is how it was at ${clock(at)}` : 'Nothing was read yet'
  // Back online: look again by itself, so the lines are right without a click.
  const on = useOnline(), was = useRef(on)
  useEffect(() => { if (on && !was.current) again(); was.current = on }, [on])
  return <><OfflineRow text={kept} />{list.filter((t) => on || t.kind !== 'offline').map((t) => {
    const name = t.of.length === 1 ? shownText(w.projects.get(t.of[0])?.name ?? '') : count(t.of.length, 'project')
    const [icon, title, text, act] = ({
      missing: [<GhLogo z={14} />, 'GitHub’s own program isn’t installed', `${kept}. Savrion reaches GitHub through it`, <B k="gho" h={26} onClick={connect}>How to get it</B>],
      out: [<GhLogo z={14} />, 'You’re signed out of GitHub', kept, <B k="gho" h={26} onClick={connect}>Sign in</B>],
      offline: [<GhIcon n="off" z={14} />, 'GitHub can’t be reached', kept, retry],
      wait: [<Icon n="clock" z={14} />, 'GitHub asks for a break', `${t.until ? `Until ${clock(t.until)}. ` : ''}${kept}`, null],
      rights: [<Icon n="lock" z={14} />, `No access to ${name}`, t.text, hubs.get(t.of[0])?.url ? <B k="gho" h={26} onClick={() => visit(hubs.get(t.of[0])!.url! + '/')}>Open on GitHub</B> : retry],
      other: [<Mark s="warn" />, t.text, t.detail ?? name, retry],
    } as Record<Trouble['kind'], [ReactNode, string, string, ReactNode]>)[t.kind]
    return <div key={t.kind + t.of[0]} className="ov-strip gh-strip" data-row={':t' + t.kind + t.of[0]} role="status"><span className="dim">{icon}</span><b title={title}>{title}</b><span title={text}>{text}</span>{act}</div>
  })}</>
}
/// A page without a list: the sign, what it means, and what you can do.
export const Nothing = ({ icon, title, text, children }: { icon: ReactNode; title: string; text: string; children?: ReactNode }) => <div className="gh-none" data-row=":none"><span className="gh-none-i">{icon}</span><h2>{title}</h2><p>{text}</p>{children && <div>{children}</div>}</div>
/// The whole page is empty and there is a reason for it that the user can do something about.
export function useGate(busy: boolean, read: (id: string) => boolean): 'connect' | 'missing' | 'none' | 'load' | 'offline' | null {
  useView(); const all = shownProjects(), list = troublesOf(all), some = all.some(read)
  return useMemo(() => {
    if (some) return null
    if (list.some((t) => t.kind === 'missing')) return 'missing'
    if (list.some((t) => t.kind === 'out')) return 'connect'
    if (list.some((t) => t.kind === 'offline')) return 'offline'
    if (all.length && all.every((id) => hubs.get(id)?.problem?.kind === 'github_none')) return 'none'
    return busy || all.some((id) => !hubs.has(id)) ? 'load' : null
  }, [some, busy, JSON.stringify(list), all.join()])
}
/// Grey lines only after a moment, so that a quick answer doesn't flash.
export const Loading = ({ n = 6 }: { n?: number }) => <div className="gh-load" role="status" aria-label="Asking GitHub">{Array.from({ length: n }, (_, i) => <i key={i} style={{ width: `${[62, 48, 71, 55, 66, 43][i % 6]}%` }} />)}</div>
/// A field in the title bar or above a list. Esc empties it first.
export function Find({ value, set, hint, of }: { value: string; set: (v: string) => void; hint: string; of?: { f?: () => void } }) {
  const el = useRef<HTMLInputElement>(null)
  useEffect(() => { if (!of) return; of.f = () => el.current?.focus(); return () => { of.f = undefined } }, [])
  return <label className="gh-find"><Icon n="search" z={15} /><input ref={el} value={value} placeholder={hint} aria-label={hint} spellCheck={false} onChange={(e) => set(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); if (value) set(''); else el.current!.blur() } }} />{value && <B k="gho" h={24} icon="x" lab="Empty the search, Esc" onClick={() => { set(''); el.current?.focus() }} />}</label>
}
