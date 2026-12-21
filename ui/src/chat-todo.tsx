import { type ReactNode, useLayoutEffect, useRef, useState } from 'react'
import { Icon, Mark, Ring } from './kit/kit'
import { busy, type Chat, useSignal } from './store'
import type { Task } from './types'
import { DUR, move } from './ui'

/// What the agent plans to do, while it works: one line, all steps after a click.
export function Todo({ task, chat }: { task: Task; chat: Chat }) {
  useSignal(chat.signal)
  const [open, setOpen] = useState(false), all = chat.rows.todo, n = all.filter((x) => x.state === 'done').length
  if (!busy(task) || all.length < 2 || n === all.length) return null
  const at = all.find((x) => x.state === 'doing') ?? all.find((x) => x.state === 'open')
  return <div className="todo">
    <button type="button" className="line" aria-expanded={open} title={at?.text} onClick={() => setOpen(!open)}><Ring p={(n / all.length) * 100} /><span className="line-t" dir="auto">{at?.text}</span><span className="line-r">{n} of {all.length} done</span><Icon n="chevron-right" z={14} className="tw" /></button>
    {open && <ol>{all.map((x, i) => <li key={i} className={x.state}>{x.state === 'done' ? <Icon n="check" z={14} /> : x.state === 'doing' ? <Mark s="work" /> : <i />}<span dir="auto">{x.text}</span></li>)}</ol>}
  </div>
}
/// A question over the panel in a medium window.
export function Sheet({ children }: { children: ReactNode }) {
  const el = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => { move(el.current, [{ opacity: 0, transform: 'translateY(24px)' }, {}], DUR.slow) }, [])
  // It starts right under the head of the panel, so that no half line of the changes peeks out above it.
  useLayoutEffect(() => {
    const s = el.current, p = s?.parentElement, h = p?.querySelector<HTMLElement>(':scope > .panel-h')
    if (!s || !h || p!.classList.contains('bare-p')) return
    const fit = () => { s.style.top = `${h.offsetTop + h.offsetHeight + 4}px` }
    fit(); const o = new ResizeObserver(fit); o.observe(h); return () => o.disconnect()
  }, [])
  return <div className="sheet" ref={el}>{children}</div>
}
