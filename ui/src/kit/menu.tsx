import { type CSSProperties, type KeyboardEvent as KeyEvent, type ReactNode } from 'react'
import { cx, Icon, type MenuItem, usePop } from './kit'
import { shortcutLabel } from '../command'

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
        <button key={i} type="button" role={m.radio ? 'menuitemradio' : 'menuitem'} aria-checked={m.radio ? !!m.on : undefined} aria-disabled={m.off || undefined} aria-keyshortcuts={typeof m.r === 'string' && /^(Ctrl|Alt|Shift|F\d|Del|Enter)/.test(m.r) ? shortcutLabel(m.r).replace('Del', 'Delete').replace('Cmd', 'Meta').replace('Option', 'Alt').replace(/ /g, '+') : undefined} tabIndex={-1}
          className={cx('mi', !!m.sub && 'two', m.on && 'on', m.red && 'red')} onClick={() => { if (m.off && !m.do) return; close(); m.do?.() }}>
          {m.lead ?? (m.icon && <Icon n={m.icon} z={m.sub ? 18 : 16} />)}
          <span className="mi-t"><b title={typeof m.t === 'string' ? m.t : undefined}>{m.t}</b>{m.sub && <small title={typeof m.sub === 'string' ? m.sub : undefined}>{m.sub}</small>}</span>
          {m.r && <span className="mi-r">{typeof m.r === 'string' ? shortcutLabel(m.r) : m.r}</span>}{m.radio && <span className="mi-c">{m.on && <Icon n="check" z={15} />}</span>}
        </button>
      ))}
      {foot}
    </div>
  )
}

