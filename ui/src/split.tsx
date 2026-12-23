import { type PointerEvent, useEffect, useMemo } from 'react'
import './split.css'
import { remove } from './beside'
import { ChatView } from './chat'
import { TaskTitle } from './frame'
import { B, cx } from './kit/kit'
import { Safe } from './safe'
import { drop, useSignal, wins, world } from './store'
import { cols, OnCol, turnTo, useUi, useView } from './ui'
import { shortcutLabel } from './command'

/// Two or more chats next to each other. One of them is the one you work in: it's a little lighter, and the keys go there.

function Col({ id, on, first, last }: { id: string; on: boolean; first: boolean; last: boolean }) {
  const col = useMemo(() => ({ on, first, last, many: true }), [on, first, last])
  // Before the click does its work, so that it already counts for this chat.
  const here = (e: PointerEvent | React.FocusEvent) => { if (!(e.target as Element).closest('[data-col-x]')) turnTo(id) }
  return <OnCol.Provider value={col}><section className={cx('col', on && 'on')} data-col={id} aria-label={world.tasks.get(id)?.title} onPointerDownCapture={here} onFocusCapture={here}>
    <Safe at={id} part="bar" name="bar"><TaskTitle id={id} /></Safe>
    <div className="body"><Safe name="screen"><ChatView id={id} /></Safe></div>
  </section></OnCol.Provider>
}
export function Split() {
  const v = useView(), ids = (useUi(), cols()); useSignal(wins.s)
  // A file goes to the chat it's held over, not to the one you worked in.
  useEffect(() => { drop.at = (x, y) => { const id = document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-col]')?.dataset.col; if (id) turnTo(id) }; return () => { drop.at = undefined } }, [])
  return <main className="cols">{ids.map((id, i) => <Col key={id} id={id} on={'task' in v && v.task === id} first={!i} last={i === ids.length - 1} />)}</main>
}
/// At the end of the title of each one.
export const ColActs = ({ id }: { id: string }) => <span data-col-x><B k="gho" icon="x" lab={`Close this side, ${shortcutLabel('Ctrl W')}. The chat stays in the sidebar`} onClick={() => remove(id)} /></span>
