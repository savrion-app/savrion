import { useEffect, useRef, useState } from 'react'
import { count, cx, Icon, Mark, took } from './kit/kit'
import type { Item } from './rows'
import { Timer } from './row-tools'
import { shownText } from './shown'
import { Face } from './subagents-planet'
import { doing, flat, nameOf, stateOf, useSubs, works } from './subagents'
import { hideSubs, openOf, showSubs } from './subagents-open'
import type { Subagent, Task } from './types'
import { useUi } from './ui'
import './subagents.css'

/// Above the message box while subagents work. With many of them the words would race, so they change at most every two seconds.
export function SubLine({ task }: { task: Task }) {
  const subs = useSubs(task.id), v = subs.signal.v, [last, setLast] = useState<[string, string, string] | null>(null), at = useRef(0), u = useUi()
  useEffect(() => {
    const pick = () => {
      let s: Subagent | undefined
      for (const x of subs.all.values()) if (works(x) && (!s || (x.asks && !s.asks) || (!!x.asks === !!s.asks && x.seq > s.seq))) s = x
      at.current = Date.now(); setLast((l) => { const n: [string, string, string] | null = s ? [nameOf(s), doing(s), s.id] : null; return l && n && l[0] === n[0] && l[1] === n[1] && l[2] === n[2] ? l : n })
    }
    const left = 2000 - (Date.now() - at.current)
    if (left <= 0 || !last) { pick(); return }
    const t = setTimeout(pick, left); return () => clearTimeout(t)
  }, [v, subs, task.subagents])
  const current = last && subs.all.get(last[2])
  const open = openOf(task.id).list && (u.panel || u.over === 'panel')
  return <div className="subs-l"><button type="button" className="line" aria-expanded={open} onClick={() => (open ? hideSubs(task.id) : showSubs(task.id))}>
    {current && works(current) ? <Face subs={subs} s={current} size={16} /> : <Mark s="work" />}<b>{count(task.subagents, 'subagent')} {task.question && task.asked_by ? 'active' : 'working'}</b>
    {last && <span className="line-t" title={`${last[0]}: ${last[1]}`}><em key={last[0]}>{last[0]}</em>{last[1]}</span>}
    <Icon n="chevron-right" z={14} /></button></div>
}

/// A subagent in the chat. Its state is the one it has now, also when it goes on after the answer. A click opens it in the panel.
export function HelperLine({ it, task }: { it: Extract<Item, { k: 'helper' }>; task: string }) {
  const subs = useSubs(task), s = subs.all.get(it.id), run = s ? works(s) : it.state === 'run', bad = s ? s.state === 'failed' : it.state === 'fail', name = it.title || nameOf(s)
  const says = !s ? '' : run ? doing(s) : s.said ? shownText(flat(s.said)) : ''
  return <div className={cx('step', run && 'run')}><button type="button" className="line" title={says ? `${name}: ${says}` : name} onClick={() => showSubs(task, it.id)}>
    {s ? <Face subs={subs} s={s} size={16} /> : run ? <Mark s="work" /> : bad ? <Mark s="fail" /> : <Icon n="bot" z={14} />}<span className="line-t">{shownText(name)}{says && <small>{says}</small>}</span>
    <span className="line-r">{s && (run || s.state === 'done') && <>{stateOf(s)}{(run || s.ended) && ' · '}</>}{run && s ? <Timer from={s.began} /> : bad ? 'failed' : (s ? s.state === 'stopped' : it.state === 'cut') ? 'stopped' : s?.ended ? took(Date.parse(s.ended) - Date.parse(s.began)) : null}</span><Icon n="chevron-right" z={14} /></button></div>
}
