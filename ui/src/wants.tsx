import { Fragment, type ReactNode, type MutableRefObject, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { type Inside, langOf, line, paint } from './hl'
import { B, count, cx, Icon, Menu } from './kit/kit'
import { base, Pm } from './kit/more'
import { wished } from './plain'
import { shown, shownName } from './shown'
import { runs } from './shown-more'
import type { Answer, Step } from './types'

// What an agent asks permission for, in full. The chat and the overview use the same block, so that neither of them can hide something.

/// How many lines are still out of sight, and the way to them. Until the end was in view, `blind` is true and nothing may be allowed.
export function useSeen(perm: boolean, hold: () => void) {
  const [hidden, all] = useState(0), [whole, setWhole] = useState(false), page = useRef<(() => void) | null>(null)
  return { hidden, all, whole, page, blind: perm && hidden > 0, showAll: () => { if (whole) page.current?.(); setWhole(true); hold() } }
}
type Seen = ReturnType<typeof useSeen>
/// Stands next to the answers, and Allow is off as long as it's there.
export const MoreLines = ({ seen }: { seen: Seen }) => (seen.blind ? <button type="button" className="more unseen" onClick={seen.showAll}><Icon n="chevron-down" z={14} />{count(seen.hidden, 'more line')}</button> : null)

/// The answers that also count for later, behind the arrow of the first one. They have no key: one that you press by habit must never
/// allow more than this step.
export function FromNowOn({ mid, off, take, h }: { mid: Answer[]; off: boolean; take: (i: number) => void; h?: number }) {
  const [on, set] = useState(false)
  if (!mid.length) return null
  return <><B h={h} off={off} icon="chevron-down" lab="Allow from now on" data-opens={on ? 'on' : undefined} aria-haspopup="menu" aria-expanded={on} onClick={() => set(!on)} />
    {on && <Menu className="from-now" label="Allow from now on" close={() => set(false)} items={mid.map((m, i) => ({ t: shownName(m.label), sub: m.line ?? undefined, do: () => take(i) }))} />}</>
}

/// A path from the top of the project is inside it. Outside, the engine gives the whole path.
export const isOutside = (file: string) => /^([a-z]:|[\\/]|\.\.([\\/]|$))/i.test(file)
/// Said in the first line, before the path. Null when the file is in the project, or when there is no file.
export const whereOf = (s: Pick<Step, 'kind' | 'file'>) => (s.kind === 'page' ? null : s.file !== null ? (isOutside(s.file) ? 'Outside the project' : null) : s.kind === 'edit' || s.kind === 'read' ? 'Maybe outside the project' : null)

export type Change = { sign: '+' | '-' | ' ' | '@'; text: string }
/// A diff as lines to read before you allow it. Everything that isn't plainly Git's own heading for this file stays in view,
/// also what looks like one: the counts after @@ say what belongs to the text of the file.
export function changes(raw: string, file: string): Change[] {
  const out: Change[] = [], all = shown(raw).split('\n'), name = shown(file), old = [`--- a/${name}`, '--- /dev/null'], now = [`+++ b/${name}`, '+++ /dev/null']
  if (all.at(-1) === '') all.pop()
  let a = 0, b = 0, last = 0
  for (let i = 0; i < all.length; i++) {
    const s = all[i], at = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(s)
    if (at) {
      a = +(at[2] ?? 1); b = +(at[4] ?? 1)
      const gap = last ? +at[1] - last : 0
      if (gap > 0) out.push({ sign: '@', text: `${gap.toLocaleString('en')} unchanged ${gap === 1 ? 'line' : 'lines'}` }); else if (out.length) out.push({ sign: '@', text: 'Another place' })
      last = +at[1] + a
    } else if (a <= 0 && b <= 0 && old.includes(s) && now.includes(all[i + 1])) { i++; last = 0 }
    else if (a <= 0 && b <= 0 && (s === `diff --git a/${name} b/${name}` || /^index [0-9a-f]+\.\.[0-9a-f]+( \d+)?$/.test(s))) continue
    else if (s === '\\ No newline at end of file') continue
    else if (s[0] === '+' || s[0] === '-' || s[0] === ' ') { out.push({ sign: s[0], text: s.slice(1) }); if (s[0] !== '+') a--; if (s[0] !== '-') b-- }
    else out.push({ sign: ' ', text: s })
  }
  return out
}

/// As long as you didn't ask for all of it, only so many lines are drawn.
const FIRST = 60, PART = 100
/// With more parts than this, the browser only lays out the ones near the view, and guesses how high the others are.
const LAZY = 10
function Change({ all, file }: { all: Change[]; file: string }) {
  const parts = useMemo(() => {
    // Past this the colours would take longer than you want to wait for a card.
    const lang = langOf(file), plain = all.length > 3000, in2: [Inside, Inside] = ['', ''], out: ReactNode[][] = []
    all.forEach((c, i) => {
      let text: ReactNode = c.text
      if (c.sign === '@') in2[0] = in2[1] = ''
      else if (!plain) {
        const [k, next] = line(c.text, lang, in2[c.sign === '-' ? 0 : 1])
        if (c.sign !== '+') in2[0] = next
        if (c.sign !== '-') in2[1] = next
        text = paint(c.text, k)
      }
      if (i % PART === 0) out.push([])
      out.at(-1)!.push(c.sign === '@' ? <div key={i} className="wl gap">{c.text}</div> : <div key={i} className={cx('wl', c.sign === '+' && 'add', c.sign === '-' && 'del')}><i>{c.sign === '-' ? '−' : c.sign}</i><span>{text || '​'}</span></div>)
    })
    return out
  }, [all, file])
  return <div className="wls">{parts.map((p, i) => <div key={i} style={parts.length > LAZY ? { contentVisibility: 'auto', containIntrinsicHeight: `auto ${p.length * 20}px` } : undefined}>{p}</div>)}</div>
}

/// The block itself: the command or the path, where it is, what goes with it, and the change. `who` is the name of the agent.
/// An edit of several files is one block with all of them, so that one answer is about everything you saw.
export function Wants({ steps, who, seen }: { steps: Step[]; who: string; seen: Seen }) {
  const many = steps.length > 1, all = useMemo(() => steps.map((s) => (s.diff ? changes(s.diff, s.file ?? s.title) : [])), [steps]), total = all.reduce((n, c) => n + c.length, 0)
  const at = useRef<HTMLDivElement>(null), to = useRef(-1), why = [...new Set(steps.flatMap((s) => (s.why ? [s.why] : [])))]
  let left = seen.whole || total <= FIRST + 20 ? total : FIRST
  const now = all.map((c) => { const part = c.slice(0, left); left -= part.length; return part }), drawn = now.reduce((n, c) => n + c.length, 0)
  const show = (i: number) => at.current?.querySelector(`[data-f="${i}"]`)?.scrollIntoView({ block: 'nearest' })
  // Opened by a click on a file: go there. This runs after the block went on where you were reading.
  useLayoutEffect(() => { if (seen.whole && to.current >= 0) { show(to.current); to.current = -1 } }, [seen.whole])
  return <div ref={at} className={many ? 'wants many' : 'wants'}>
    {many && <div className="wfs" role="group" aria-label="The files">{steps.map((s, i) => <button key={i} type="button" title={shownName(s.file ?? s.title)} onClick={() => { if (seen.whole) show(i); else { to.current = i; seen.showAll() } }}>
      <span>{shownName(base(s.file ?? s.title))}</span>{all[i].length > 0 && <Pm a={all[i].filter((c) => c.sign === '+').length} d={all[i].filter((c) => c.sign === '-').length} />}</button>)}</div>}
    <Whole text={steps.map((s) => s.title + s.diff + s.more).join()} rest={total - drawn} guess={drawn > PART * LAZY} seen={seen} className={total ? 'has-c' : undefined}>
      {steps.map((step, i) => { const cmd = step.kind === 'command', where = whereOf(step), inner = <>
        {where && <b className="far-l">{where}</b>}{cmd && <i>$ </i>}{/* A command always whole, never the short line about it. */}{cmd ? runs(shown(step.title)) : !step.file ? runs(shown(wished(step))) : shownName(wished(step))}
        {/* The engine's own words about everything else that goes with it. Each on its own line, and before the change. */}
        {step.more?.map((m, k) => <b key={k} className="also">{shownName(m)}</b>)}
        {now[i].length > 0 && <Change all={now[i]} file={step.file ?? step.title} />}
        {many && now[i].length < all[i].length && <b className="also">{count(all[i].length - now[i].length, 'more line')}</b>}
        {step.kind === 'edit' && !all[i].length && !step.more?.length && <b className="also">Savrion can’t show what changes in it.</b>}
      </>; return many ? <div key={i} className="wf" data-f={i}>{inner}</div> : <Fragment key={i}>{inner}</Fragment> })}
    </Whole>
    {why.map((w) => <p key={w} className="why"><i>{who} says</i>{w}</p>)}
  </div>
}

/// Tells how many lines are out of sight, and 0 once the end was in view. `rest` lines aren't drawn yet.
function Whole({ text, rest, guess, seen, className, children }: { text: string; rest: number; guess: boolean; seen: Seen; className?: string; children: ReactNode }) {
  const el = useRef<HTMLDivElement>(null), end = useRef<HTMLElement>(null), done = useRef(false), edge = useRef(0), open = seen.whole, { all, page }: { all: (n: number) => void; page: MutableRefObject<(() => void) | null> } = seen
  useLayoutEffect(() => {
    let sure = 0
    const look = () => {
      if (done.current) return
      // Both the block itself and the middle of the card can scroll.
      const b = el.current!, card = b.closest('.card-b') ?? b, bottom = Math.min(b.getBoundingClientRect().bottom, card.getBoundingClientRect().bottom, innerHeight), y = end.current!.getBoundingClientRect()
      const hidden = Math.max(0, Math.ceil((y.bottom - bottom - 4) / parseFloat(getComputedStyle(b).lineHeight))) + rest
      // A guessed height can put the end in view too early, so then it has to be there for some frames.
      if (!hidden && guess && ++sure < 4) { requestAnimationFrame(look); return all(1) }
      if (hidden) sure = 0
      if (!hidden && y.height) done.current = true
      edge.current = bottom - b.getBoundingClientRect().top
      all(hidden)
    }
    look()
    // Fonts, the window and text above can still change where the end is.
    const ro = new ResizeObserver(look); ro.observe(el.current!); ro.observe(el.current!.closest('.card-b') ?? el.current!)
    document.addEventListener('scroll', look, true)
    return () => { ro.disconnect(); document.removeEventListener('scroll', look, true) }
  }, [text, rest])
  // Opened: go on reading where it stopped.
  useLayoutEffect(() => {
    const b = el.current!, card = b.closest('.card-b')
    if (open && card) { b.scrollTop = 0; card.scrollTop += b.getBoundingClientRect().top - card.getBoundingClientRect().top + edge.current - 40 }
    const by = card ?? b.closest('.ov')
    page.current = () => by?.scrollBy({ top: by.clientHeight - 60 })
  }, [open])
  return <div ref={el} className={cx('cmd', className, open && 'all')} dir="ltr" tabIndex={0} role="group" aria-label="What it wants to do">{children}<i ref={end} className="cmd-e">&#8203;</i></div>
}
