import { appShortcut } from './command'
export { asked, noPlan, useAnswers } from './answers'
import { cx, Icon, lineOf, Mark } from './kit/kit'
import { autos, keep, mine, sAny, sAutos, shell, Signal, useSignal, useWorld, world } from './store'
import { keyOf } from './theme'
import type { Id } from './types'
import { go, layerOpen, sView, useMarked, view, waitingTasks } from './ui'

// The small parts of Overview, Search and Review that the rest of the window needs at once. Those screens themselves
// come in files of their own, read when they are first needed, so that the window starts sooner.

// Three line icons that the kit doesn't have yet, from Lucide too.
const own = {
  overview: "<rect width='7' height='7' x='3' y='3' rx='2.5'/><rect width='7' height='7' x='3' y='14' rx='2.5'/><path d='M14 4h7M14 9h7M14 15h7M14 20h7'/>",
  filter: "<path d='M3 6h18M7 12h10M10 18h4'/>",
  hidden: "<path d='M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49'/><path d='M14.084 14.158a3 3 0 0 1-4.242-4.242'/><path d='M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143M2 2l20 20'/>",
}
export const OwnIcon = ({ n, z = 16 }: { n: keyof typeof own; z?: number }) => <svg aria-hidden className="i" width={z + 'rem'} height={z + 'rem'} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={lineOf(z)} strokeLinecap="round" strokeLinejoin="round" dangerouslySetInnerHTML={{ __html: own[n] }} />

export const toOverview = () => go({ at: 'overview' })

/// For 0.6 seconds after a card came up by itself, nothing answers it. A card you opened yourself listens at once.
const GUARD = 600
const guard = { at: 0 }
export const hold = (on = true) => { guard.at = on ? performance.now() : -GUARD }
export const when = (f: () => void) => () => { if (performance.now() - guard.at >= GUARD) f() }
/// For what comes where you just pressed: the second click of a pair, and a key that is held down, were meant for what stood there before.
let held = false
addEventListener('keydown', (e) => { held = e.repeat }, true); addEventListener('keyup', () => { held = false }, true)
export const late = (f: () => void) => (e: { detail: number }) => { if (e.detail ? e.detail < 2 : !held) when(f)() }

/// Search and Overview, for the top of the sidebar.
/// Which project the overview shows, also from the sidebar. Null: all of them.
export const ovOnly = { id: null as string | null, s: new Signal(), set(id: string | null) { this.id = id; this.s.fire() } }

export function OverviewNav() {
  useSignal(sAny); useWorld()
  const at = useMarked().at, on = at === 'overview' || at === 'pulls' || at === 'issues' || at === 'pull', n = waitingTasks().length + world.clashes.filter((c) => !c.first).length
  return <>
    <button type="button" className="nav" onClick={openSearch}><Icon n="search" z={18} /><span>Search</span><small>{keyOf('search')}</small></button>
    <button type="button" className={cx('nav', on && 'on')} aria-current={on || undefined} onClick={toOverview}><OwnIcon n="overview" z={18} /><span title="Overview">Overview</span>{n > 0 && <small className="ov-count" title={n > 99 ? `${n.toLocaleString('en')} need you` : undefined} aria-label={n === 1 ? '1 needs you' : `${n.toLocaleString('en')} need you`}>{n > 99 ? '99+' : n}</small>}</button>
    <AutosNav />
  </>
}

/// One that failed, or that Savrion switched off after failures, stands next to the name.
function AutosNav() {
  useSignal(sAutos)
  const on = useMarked().at.startsWith('auto'), n = [...autos.values()].filter((a) => a.paused || (a.on && a.fails > 0)).length
  return <button type="button" className={cx('nav', on && 'on')} aria-current={on || undefined} onClick={() => go({ at: 'autos' })}><Icon n="zap" z={18} /><span title="Automations">Automations</span>{n > 0 && <small className="ov-count au-bad"><Mark s="fail" z={13} />{n} failed</small>}</button>
}

// ---------- Search: whether it's open, and the key for it, which work before its own file is read

export type Recent = { id: Id; at: string }
export const sSearch = new Signal()
/// `text`: words to look for when it opens, such as a message that may have been sent.
export const search: { open: boolean; text?: string } = { open: false }
export const toggle = (on: boolean) => { if (search.open === on) return; search.open = on; sSearch.fire() }
/// A window with one chat has no search. The main one comes forward with it.
export const openSearch = () => { if (mine) void shell()?.windows?.({ do: 'go', task: null, go: { search: true } }); else toggle(true) }
/// Search with these words. When it is open already, they take the place of what is typed there. A window with one chat
/// opens the main one's search, without the words, so they can't turn up there later.
export const searchFor = (text: string) => { if (mine) return openSearch(); search.text = text; if (search.open) sSearch.fire(); else toggle(true) }
/// Ctrl K, and which tasks you opened last. Belongs once in the window.
export function searchKeys() {
  const key = (e: KeyboardEvent) => {
    if (!appShortcut(e) || !e.ctrlKey || e.altKey || e.shiftKey || e.key.toLowerCase() !== 'k' || (e.target as Element).closest?.('[data-keys]')) return
    e.preventDefault(); e.stopPropagation()
    if (search.open) toggle(false); else if (!(layerOpen() && document.querySelector('[role=dialog][aria-modal]'))) openSearch()
  }
  const note = () => { const v = view(); if ('task' in v && v.task && world.tasks.has(v.task)) keep.set('recent', [{ id: v.task, at: new Date().toISOString() }, ...keep.get<Recent[]>('recent', []).filter((x) => x.id !== v.task)].slice(0, 8)) }
  addEventListener('keydown', key, true); note(); const off = sView.sub(note)
  return () => { removeEventListener('keydown', key, true); off() }
}

/// Small letters without accents. Keeps the length, so that a place in this text is the same place in the real one.
const plain = (c: string) => { const n = c.toLowerCase().normalize('NFD')[0]; return c.length === 1 && n ? n : c }
export const fold = (s: string) => (/[^\x00-\x7f]/.test(s) ? s.replace(/[A-Z]|[^\x00-\x7f]/g, plain) : s.toLowerCase())

/// The lines of one file that you selected as text.
export function selected(): { file: string; a: number; b: number } | null {
  const g = getSelection(), of = (n: Node | null | undefined) => (n instanceof Element ? n : n?.parentElement)?.closest<HTMLElement>('.dl[data-l]'), a = g && !g.isCollapsed ? of(g.anchorNode) : null, b = a && of(g!.focusNode), s = a?.closest<HTMLElement>('.sect')
  return a && b && s && b.closest('.sect') === s ? { file: s.dataset.path!, a: Math.min(+a.dataset.l!, +b.dataset.l!), b: Math.max(+a.dataset.l!, +b.dataset.l!) } : null
}
