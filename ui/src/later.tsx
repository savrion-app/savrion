import { type KeyboardEvent as Key, useEffect, useLayoutEffect, useRef, useState } from 'react'
import './later.css'
import { useOnce } from './ask'
import { AgentLogo, B, Dialog, Icon } from './kit/kit'
import type { IconName } from './kit/icons'
import { openSearch } from './nav'
import { archive, comeBack, laterBox, putAway, shelf } from './putaway'
import { shownText } from './shown'
import { agentName, sAny, stoppable, useSignal, useWorld, world } from './store'
import type { LaterUntil, Task } from './types'
import { fullest } from './usage'
import { openTask } from './ui'
import { placeName } from './works'

/// Put away until, and Later: the one quiet list of everything that is out of the way.

const FEW = 50
const hm = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit' })
const weekday = new Intl.DateTimeFormat('en', { weekday: 'long' }), month = new Intl.DateTimeFormat('en', { month: 'long' })
const days = (a: Date, b: Date) => Math.round((new Date(a).setHours(0, 0, 0, 0) - new Date(b).setHours(0, 0, 0, 0)) / 864e5)
/// A day the way you say it: today, tomorrow, Friday, or 21 December.
export function dayOf(at: Date, now = new Date()) {
  const n = days(at, now), year = at.getFullYear() === now.getFullYear() ? '' : ` ${at.getFullYear()}`
  return n === 0 ? 'today' : n === 1 ? 'tomorrow' : n === -1 ? 'yesterday' : n > 1 && n < 7 ? weekday.format(at) : `${at.getDate()} ${month.format(at)}${year}`
}
const moment = (at: string) => { const d = new Date(at); return `${dayOf(d)} at ${hm.format(d)}` }
const big = (s: string) => s[0].toUpperCase() + s.slice(1)
/// When it comes back, or since when it is in the archive.
export function backWhen(t: Task): string {
  const l = t.put.later
  if (t.put.archived) return `Archived ${/^\d|^[A-Z]/.test(dayOf(new Date(t.put.archived))) ? 'on ' : ''}${dayOf(new Date(t.put.archived))}`
  if (!l) return ''
  if (l.ci) return 'When CI is done'
  if (l.limit) return `When ${agentName(t.agent)} starts again${l.until ? `, ${moment(l.until).replace('today ', '')}` : ''}`
  return l.until ? big(moment(l.until)) : 'No date'
}
const signs = (t: Task): IconName => (t.put.archived ? 'archive' : t.put.later?.ci ? 'list-checks' : t.put.later?.limit ? 'refresh-cw' : t.put.later?.until ? 'clock' : 'hand')

type Way = { t: string; says: string; icon: IconName; do: () => void }
function ways(ts: Task[], pickDay: () => void, put: (l: LaterUntil, said: string) => void, done: () => void): Way[] {
  const t = ts[0], one = ts.length === 1, tomorrow = new Date(); tomorrow.setDate(tomorrow.getDate() + 1); tomorrow.setHours(9, 0, 0, 0)
  const same = ts.every((x) => x.agent === t.agent && (x.account ?? '') === (t.account ?? ''))
  const a = same ? world.agents.find((x) => x.kind === t.agent) : undefined
  const account = t.account ? a?.accounts?.find((x) => x.id === t.account) : a
  const l = account && fullest(account), resets = l?.resets
  const runs = ts.filter(stoppable).length
  return [
    ...(one && t.github?.pull && !t.github.merged ? [{ t: 'Until CI is done', says: `of pull request #${t.github.pull}`, icon: 'list-checks', do: () => put({ ci: true }, 'until CI is done') } as const] : []),
    ...(a && l && resets ? [{ t: `Until ${agentName(a.kind)} starts again`, says: moment(resets), icon: 'refresh-cw', do: () => put({ limit: l.name }, `until ${agentName(a.kind)} starts again`) } as const] : []),
    { t: 'Until tomorrow', says: `${weekday.format(tomorrow)} at ${hm.format(tomorrow)}`, icon: 'moon', do: () => put({ until: tomorrow.toISOString() }, 'until tomorrow') },
    { t: 'Until a day you pick', says: 'opens a calendar', icon: 'clock', do: pickDay },
    { t: 'Until you bring it back', says: 'no date', icon: 'hand', do: () => put({}, 'until you bring it back') },
    { t: runs ? 'Stop and archive' : 'Archive', says: runs ? 'it stops working now. Its chat and code stay' : 'its chat and code stay', icon: 'archive', do: () => { void archive(ts); done() } },
  ]
}

/// One month. The arrows go from day to day, also into the next month.
export function Calendar({ take, back }: { take: (at: Date) => void; back: () => void }) {
  const now = new Date(), [at, setAt] = useState(() => { const d = new Date(); d.setDate(d.getDate() + 1); return d }), [time, setTime] = useState('09:00'), grid = useRef<HTMLDivElement>(null), moved = useRef(true)
  const first = new Date(at.getFullYear(), at.getMonth(), 1), lead = (first.getDay() + 6) % 7, n = new Date(at.getFullYear(), at.getMonth() + 1, 0).getDate()
  const when = new Date(at); { const [h, m] = (time || '09:00').split(':').map(Number); when.setHours(h, m, 0, 0) }
  const past = when.getTime() <= Date.now()
  const to = (d: Date, focus = true) => { if (days(d, now) < 0) d = new Date(); moved.current = focus; setAt(d) }
  const by = (n: number) => { const d = new Date(at); d.setDate(d.getDate() + n); to(d) }
  const months = (n: number, focus = true) => { const d = new Date(at.getFullYear(), at.getMonth() + n, 1); d.setDate(Math.min(at.getDate(), new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate())); to(d, focus) }
  useLayoutEffect(() => { if (moved.current) { moved.current = false; grid.current?.querySelector<HTMLElement>('[aria-selected=true]')?.focus() } })
  const key = (e: Key) => {
    const d = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[e.key]
    if (d) by(d); else if (e.key === 'PageUp' || e.key === 'PageDown') months(e.key === 'PageUp' ? -1 : 1)
    else if (e.key === 'Enter') { if (!past && !e.repeat) take(when) } else return
    e.preventDefault(); e.stopPropagation(); e.nativeEvent.stopImmediatePropagation()
  }
  return <form className="cal" onSubmit={(e) => { e.preventDefault(); if (!past) take(when) }}>
    <div className="cal-h"><span aria-live="polite">{month.format(at)} {at.getFullYear()}</span><B k="gho" icon="arrow-left" lab="The month before" off={first <= now} onClick={() => months(-1, false)} /><B k="gho" icon="arrow-right" lab="The next month" onClick={() => months(1, false)} /></div>
    <div className="cal-g" ref={grid} role="listbox" aria-label="Day" onKeyDown={key}>{['Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa', 'Su'].map((d) => <i key={d} aria-hidden>{d}</i>)}{Array.from({ length: n }, (_, i) => {
      const d = new Date(at.getFullYear(), at.getMonth(), i + 1), on = i + 1 === at.getDate()
      return <button key={i} type="button" role="option" aria-selected={on} aria-label={`${weekday.format(d)} ${i + 1} ${month.format(d)}`} className={days(d, now) ? undefined : 'now'} tabIndex={on ? 0 : -1} disabled={days(d, now) < 0} style={i ? undefined : { gridColumnStart: lead + 1 }} onClick={() => to(d)} onDoubleClick={() => { if (!past) take(when) }}>{i + 1}</button>
    })}</div>
    <div className="cal-f"><label>At<input type="time" aria-label="Time" value={time} onChange={(e) => setTime(e.target.value)} /></label><B k="gho" h={32} onClick={back}>Back</B><B k="pri" h={32} off={past} onClick={() => take(when)}>{past ? 'That has passed' : `Until ${dayOf(when)}`}</B></div>
  </form>
}

function Row({ t, close }: { t: Task; close: () => void }) {
  const [busy, once] = useOnce(), when = backWhen(t)
  return <div className="later-t" data-later={t.id}><Icon n={signs(t)} z={15} />
    <button type="button" className="later-n" title={t.title} onClick={() => { close(); openTask(t) }}><span dir="auto">{t.title}</span><small>{shownText(placeName(t))}</small></button>
    <small title={when}>{when}</small><B k="gho" h={28} off={busy} aria-label={`Bring back ${t.title}`} onClick={() => once(() => comeBack([t]))}>Bring back</B></div>
}

export default function Later() {
  useWorld(); useSignal(sAny)
  const [day, setDay] = useState(false), [more, setMore] = useState(FEW), [busy, once] = useOnce(), body = useRef<HTMLDivElement>(null), close = () => laterBox.close()
  const ts = (laterBox.of ?? []).flatMap((id) => { const t = world.tasks.get(id); return t && !t.deleted ? [t] : [] }), list = shelf(), only = !laterBox.of?.length
  const put = (l: LaterUntil, said: string) => once(async () => { if (await putAway(ts, l, said)) close() })
  const all = ts.length ? ways(ts, () => setDay(true), put, close) : []
  useEffect(() => { if (!only && !ts.length) close() })
  // The button that was pressed goes with its row, and then the next one has the focus.
  const at = useRef(0)
  useLayoutEffect(() => {
    const b = body.current!, rows = [...b.querySelectorAll<HTMLElement>('.later-t > .b')], f = rows.indexOf(document.activeElement as HTMLElement)
    if (f >= 0) at.current = f; else if (document.activeElement === document.body) (rows[Math.min(at.current, rows.length - 1)] ?? b.closest<HTMLElement>('.dialog'))?.focus()
  })
  const now = useRef(all); now.current = day ? [] : all
  useEffect(() => {
    const key = (e: KeyboardEvent) => { const w = /^[1-9]$/.test(e.key) && !e.ctrlKey && !e.altKey ? now.current[+e.key - 1] : undefined; if (w && !e.repeat) { e.preventDefault(); e.stopPropagation(); w.do() } }
    addEventListener('keydown', key, true); return () => removeEventListener('keydown', key, true)
  }, [])
  return <Dialog label={only ? 'Later' : 'Put away until'} close={close} className={day ? 'later day' : 'later'}>
    <div className="later-h"><div><h2 title={only || ts.length > 1 ? undefined : ts[0]?.title}>{only ? 'Later' : ts.length > 1 ? `Put away ${ts.length} tasks` : `Put away “${ts[0]?.title ?? ''}”`}</h2>
      <p>{only ? list.length ? 'Out of your way until then. A task here goes on working, and comes back sooner if it fails or has a question.' : 'A task you put away stands here until its time comes. It goes on working, and comes back sooner if it fails or has a question.' : `${ts.length > 1 ? 'They leave the lists and go' : 'It leaves the lists and goes'} on working. ${ts.length > 1 ? 'Each comes' : 'It comes'} back sooner if it fails or has a question.`}</p></div><B k="gho" h={28} icon="x" lab="Close, Esc" onClick={close} /></div>
    <div className="later-b" ref={body}>
      {day && ts.length > 0 ? <Calendar back={() => setDay(false)} take={(d) => put({ until: d.toISOString() }, `until ${dayOf(d)}`)} /> : all.length > 0 && <div className="later-o">{all.map((w, i) => <div key={w.icon + i}>{i === all.length - 1 && <hr />}<button type="button" className="later-w" data-first={i ? undefined : ''} aria-disabled={busy || undefined} onClick={w.do}><Icon n={w.icon} z={16} /><b>{w.t}</b><small>{w.says}</small><kbd>{i + 1}</kbd></button></div>)}</div>}
      {!day && list.length > 0 && <>{!only && <h3>Later<em>{list.length}</em>{list.length > 8 && <B k="gho" h={26} icon="search" onClick={() => { close(); openSearch() }}>Search</B>}</h3>}
        {list.slice(0, more).map((t) => <Row key={t.id} t={t} close={close} />)}
        {list.length > more && <B k="gho" h={30} onClick={() => setMore(more + FEW)}>{list.length - more > FEW ? `Show ${FEW} more, ${(list.length - more).toLocaleString('en')} are left` : `Show ${list.length - more} more`}</B>}</>}
      {only && !list.length && <p className="later-none">Nothing is put away. Right click a task to put it here.</p>}
    </div>
  </Dialog>
}

/// Above the message box: why this task isn't in the lists, or where the chat came from.
export function PutLine({ task }: { task: Task }) {
  useSignal(sAny)
  const [busy, once] = useOnce(), { archived, later, from } = task.put, when = backWhen(task)
  if (archived || later) return <div className="put-l" role="note"><Icon n={signs(task)} z={14} /><span>{archived ? `${when}. Write something and it’s back` : later?.until || later?.ci ? `Put away until ${later.ci ? 'CI is done' : later.limit ? `${agentName(task.agent)} starts again` : moment(later.until!)}` : 'Put away until you bring it back'}</span><B k="gho" h={26} off={busy} onClick={() => once(() => comeBack([task]))}>Bring back</B></div>
  if (!from || from.on) return null
  const name = from.agent === 'claude' ? 'Claude Code' : agentName(from.agent)
  return <div className="put-l" role="note"><AgentLogo a={from.agent} z={14} /><span>From {name}, last used {dayOf(new Date(task.since))}. You can go on here. The chat in {name} stays as it is.</span></div>
}
/// The end of the list in the overview.
export function LaterFold() {
  useSignal(sAny); useWorld()
  const list = shelf(), next = list.find((t) => t.put.later?.until)
  return list.length ? <button type="button" className="ov-fold" data-row=":later" aria-haspopup="dialog" onClick={() => laterBox.open([])}><Icon n="chevron-right" z={14} className="tw" /><b data-n>Later<em>{list.length}</em></b><span className="ov-q">{next ? `The next one is back ${moment(next.put.later!.until!)}` : 'Put away, and out of your way'}</span><span className="ov-time" /></button> : null
}
