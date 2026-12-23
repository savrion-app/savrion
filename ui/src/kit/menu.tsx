import { type CSSProperties, type KeyboardEvent as KeyEvent, type ReactNode, useLayoutEffect, useRef, useState } from 'react'
import { useLayer } from '../ui'
import { cx, Icon, type MenuItem, usePop } from './kit'
import { shortcutLabel } from '../command'

/// A menu that opens next to what you pressed. Arrows move, Enter takes, Esc closes, and a letter goes to the next item that starts with it.
/// An item with `into` opens its own few in the same place: Enter or the right arrow goes in, Esc, the left arrow or the line on top back.
export function Menu({ items, close, label, className, style, head, foot }: { items: MenuItem[]; close: () => void; label: string; className?: string; style?: CSSProperties; head?: ReactNode; foot?: ReactNode }) {
  const [at, setAt] = useState<{ name: string; w: number; place: string } | null>(null), from = useRef<string | null>(null), since = useRef(-1000)
  const inner = at && (items.find((m) => m?.into && m.t === at.name)?.into ?? null)
  // The second press of a double click comes when the other list is there already. It takes nothing in it, and next to it it closes nothing.
  const just = () => performance.now() - since.current < 400
  const box = usePop(() => { if (!inner || !just()) close() })
  const back = () => { since.current = performance.now(); from.current = at!.name; setAt(null) }
  useLayer(back, !!inner)
  // It keeps its width and its top, so what you point at doesn't jump. Not when that would put it over the edge.
  useLayoutEffect(() => {
    const el = box.current!; if (!inner || !el.matches('.at')) return
    const was = el.style.translate; el.style.translate = at.place
    const r = el.getBoundingClientRect(); if (r.top < 8 || r.left < 8 || r.bottom > innerHeight - 8 || r.right > innerWidth - 8) el.style.translate = was
  })
  // The keyboard goes along: to the first of the list, and on the way back to where you came from.
  useLayoutEffect(() => {
    const el = box.current!
    if (inner) el.querySelector<HTMLElement>('.mi')?.focus({ preventScroll: true })
    else if (from.current) { [...el.querySelectorAll<HTMLElement>('.mi[aria-haspopup]')].find((x) => x.dataset.into === from.current)?.focus({ preventScroll: true }); from.current = null }
  }, [!!inner])
  // No line at the top, at the bottom or twice in a row, whatever was left out.
  const all = inner ?? items, shown = all.filter((m, i) => m !== null || (i > 0 && all[i - 1] !== null && all.slice(i + 1).some((x) => x !== null)))
  const open = (m: MenuItem) => { if (!m?.into) return; since.current = performance.now(); setAt({ name: String(m.t), w: box.current!.offsetWidth, place: box.current!.style.translate }) }
  const letter = (e: KeyEvent) => {
    if (e.key === 'ArrowLeft' && inner && !(e.target as HTMLElement).matches('input,textarea')) { e.preventDefault(); return back() }
    if (e.key === 'ArrowRight') { const m = shown.find((x) => x?.into && x.t === (e.target as HTMLElement).dataset?.into); if (m) { e.preventDefault(); open(m) } return }
    if (e.key.length !== 1 || e.ctrlKey || e.altKey || e.metaKey || !/\p{L}|\p{N}/u.test(e.key) || (e.target as HTMLElement).matches('input,textarea')) return
    const all = [...box.current!.querySelectorAll<HTMLElement>('.mi')], i = all.indexOf(document.activeElement as HTMLElement), k = e.key.toLowerCase()
    const next = [...all.slice(i + 1), ...all.slice(0, i + 1)].find((x) => x.querySelector('.mi-t b')?.textContent?.trim().toLowerCase().startsWith(k))
    if (next) { e.preventDefault(); next.focus() }
  }
  return (
    <div ref={box} className={cx('menu', className)} style={inner ? { ...style, minWidth: at!.w } : style} role="menu" aria-label={inner ? at!.name : label} onKeyDown={letter}>
      {inner ? <button type="button" role="menuitem" aria-label={`Back from ${at!.name}`} tabIndex={-1} className="menu-h back" onClick={back}><Icon n="arrow-left" z={14} />{at!.name}</button> : head}
      {shown.map((m, i) => m === null ? <hr key={i} role="separator" /> : (
        <button key={i} type="button" role={m.radio ? 'menuitemradio' : 'menuitem'} aria-checked={m.radio ? !!m.on : undefined} aria-disabled={m.off || undefined} aria-keyshortcuts={typeof m.r === 'string' && /^(Ctrl|Alt|Shift|F\d|Del|Enter)/.test(m.r) ? shortcutLabel(m.r).replace('Del', 'Delete').replace('Cmd', 'Meta').replace('Option', 'Alt').replace(/ /g, '+') : undefined} tabIndex={-1} aria-haspopup={m.into ? 'menu' : undefined} data-into={m.into ? String(m.t) : undefined}
          className={cx('mi', !!m.sub && 'two', m.on && 'on', m.red && 'red')} onClick={(e) => { if (e.detail > 1 && just()) return; if (m.into) return open(m); if (m.off && !m.do) return; close(); m.do?.() }}>
          {m.lead ?? (m.icon && <Icon n={m.icon} z={m.sub ? 18 : 16} />)}
          <span className="mi-t"><b title={typeof m.t === 'string' ? m.t : undefined}>{m.t}</b>{m.sub && <small title={typeof m.sub === 'string' ? m.sub : undefined}>{m.sub}</small>}</span>
          {m.r && <span className="mi-r">{typeof m.r === 'string' ? shortcutLabel(m.r) : m.r}</span>}{m.into && <Icon n="chevron-right" z={14} className="mi-in" />}{m.radio && <span className="mi-c">{m.on && <Icon n="check" z={15} />}</span>}
        </button>
      ))}
      {!inner && foot}
    </div>
  )
}

