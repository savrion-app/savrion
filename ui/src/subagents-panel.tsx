import { type ComponentType, type KeyboardEvent, memo, type ReactNode, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState, useSyncExternalStore } from 'react'
import { tell } from './ask'
import { B, clock, count, cx, Icon, Mark, Menu, type MenuItem, took } from './kit/kit'
import { useSettings } from './theme'
import { CopyB, Markdown, put } from './md'
import { Ghost } from './panel'
import type { Row } from './rows'
import { Timer } from './row-tools'
import { RowView } from './rowview'
import { shown, shownText } from './shown'
import { agentName, type Chat, modelOf, sWorld, subChat, useSignal } from './store'
import { boss, doing, flat, stateOf, nameOf, type Subs, useSubs, whatOf, workOf, works } from './subagents'
import { openChat, openOf, openRow } from './subagents-open'
import type { Id, Subagent, Task } from './types'
import { act, layerOpen, say, speak, useLayer, useUi } from './ui'
import { Face } from './subagents-planet'
import './subagents.css'

/// The subagents of a task, over the panel: the ones that work first, those that failed, and what is finished folded away.

// A rerouted model can appear in the catalog after the last update for this helper.
// Subscribe only to the name we show, so other tasks and usage refreshes don't redraw the list.
function useHelperModelName(s: Subagent | undefined, t: Task) {
  useSyncExternalStore(sWorld.sub, () => s?.model ? modelOf(s.agent ?? t.agent, s.model)?.name : undefined)
}

/// Stops that were asked for and haven't happened yet.
const stopping = new Set<Id>()
function useStop(task: Task, s: Subagent | undefined) {
  const [, again] = useReducer((n: number) => n + 1, 0), k = `${task.id} ${s?.id}`
  if (s && !works(s)) stopping.delete(k)
  const stop = () => { if (!s || stopping.has(k)) return; stopping.add(k); again(); void tell({ cmd: 'subagent.stop', args: { task: task.id, helper: s.id } }).then((r) => { if (!r) { stopping.delete(k); again() } }) }
  return { stop, stops: stopping.has(k) }
}
const Time = ({ s }: { s: Subagent }) => <>{works(s) ? <Timer from={s.began} /> : s.ended ? took(Math.max(0, Date.parse(s.ended) - Date.parse(s.began))) : null}</>
const answerOf = (chat: Chat) => { const r = chat.rows.list.findLast((r) => r.k === 'say' && !r.live); return r?.k === 'say' ? r.text : '' }
async function copyAnswer(t: Task, id: Id) {
  const c = subChat(t, id); await c.load(); const a = answerOf(c)
  if (!a) return say('It hasn’t answered yet')
  await put(a, true).then(() => say('Its answer is copied'), () => say('Couldn’t copy', { bad: true }))
}

// ---------- one opened: what it was asked, its steps, its answer

/// A long text is cut off after a few lines, until you open it.
function Long({ children, lines }: { children: ReactNode; lines: number }) {
  const el = useRef<HTMLDivElement>(null), [all, setAll] = useState(false), [cut, setCut] = useState(false)
  useLayoutEffect(() => { const b = el.current!, look = () => setCut(b.scrollHeight > b.clientHeight + 4); look(); const o = new ResizeObserver(look); o.observe(b); return () => o.disconnect() }, [all])
  return <><div ref={el} className={cx('sa-long', !all && 'cut', cut && !all && 'more')} style={all ? undefined : { maxHeight: `${lines * 21}rem` }}>{children}</div>
    {(cut || all) && <button type="button" className="more" onClick={() => setAll(!all)}>{all ? 'Show less' : 'Show all of it'}</button>}</>
}
function Opened({ task, s, subs }: { task: Task; s: Subagent; subs: Subs }) {
  const chat = subChat(task, s.id); useSignal(chat.signal)
  const [opens, again] = useReducer((n: number) => n + 1, 0), { stop, stops } = useStop(task, s), openAt = useRef((f: () => void) => { f(); again() }).current
  useEffect(() => { void chat.load() }, [chat])
  const asked = chat.rows.list.findLast((r): r is Row & { k: 'me' } => r.k === 'me')?.text, answer = works(s) ? '' : answerOf(chat)
  // The last pieces of work are enough here. All of it stands in its chat.
  const rows = chat.rows.list.filter((r) => r.k === 'work' || (r.k === 'line' && r.icon !== 'fail')).slice(-3), facts = whatOf(s, task), live = works(s) ? chat.rows.list.findLast((r) => r.k === 'say') : null
  return <div className="sa-o">
    {/* First, because what stands below grows while it works, and a button that moves away is missed. */}
    <div className="acts"><B icon="message-square" onClick={() => openChat(task.id, s.id)}>Open its chat</B>{works(s) && s.can_stop && <B k="gho" off={stops} title={`${s.files ? `Keeps the ${count(s.files, 'file')} it changed. ` : ''}${agentName(task.agent)} goes on without it`} onClick={stop}>{stops ? 'Stopping' : 'Stop this one'}</B>}</div>
    {asked && <div className="sa-asked"><small>What {boss(s, subs, task)} asked it</small><Long lines={5}><p dir="auto">{shown(asked)}</p></Long></div>}
    {chat.problem && chat.state !== 'ready' ? <p className="sa-no">{chat.problem.text} <button type="button" className="more" onClick={() => void chat.load()}>Try again</button></p> : chat.state !== 'ready' ? <Ghost n={2} />
      : rows.length > 0 && <div className="sa-steps">{rows.map((r) => <RowView key={r.key} r={r} chat={chat} last={false} openAt={openAt} opened={opens} />)}</div>}
    {live?.k === 'say' && <div className="sa-says"><Markdown text={live.text} live={live.live} /></div>}
    {s.state === 'failed' && s.said && <p className="sa-no"><Mark s="fail" z={13} /><span dir="auto">{shownText(flat(s.said))}</span></p>}
    {answer && <div className="sa-ans"><small>Its answer<CopyB lab="Copy its answer" text={() => answer} md /></small><Long lines={12}><Markdown text={answer} /></Long></div>}
    {facts.length > 0 && <p className="sa-facts">{facts.map((f) => <span key={f}>{f}</span>)}</p>}
  </div>
}

// ---------- the list

type Line = { s: Subagent; deep: number; more?: never } | { more: Id; deep: number; n: number; open: boolean; s?: never }
type Group = { key: 'needs' | 'work' | 'failed' | 'done'; name: string; lines: Line[]; n: number }
const groupOf = (s: Subagent): Group['key'] => (s.asks ? 'needs' : works(s) ? 'work' : s.state === 'failed' ? 'failed' : 'done')

const Item = memo(({ task, s, subs, mixed, deep, open, on, at, group, pick, menu }: { task: Task; s: Subagent; subs: Subs; mixed: boolean; deep: number; open: boolean; on: boolean; at: boolean; group: string; pick: (id: Id) => void; menu: (s: Subagent, x: number, y: number) => void }) => {
  useSettings()
  const name = nameOf(s), run = works(s), { stop, stops } = useStop(task, s), said = s.said && shownText(flat(s.said))
  const says = run ? doing(s) : s.state === 'done' ? said || `Done at ${clock(s.ended ?? s.began)}` : s.state === 'failed' ? said || 'It couldn’t go on' : said || 'Stopped'
  useHelperModelName(s, task)
  const facts = workOf(s), what = whatOf(s, task)
  return <div className={cx('sa', open && 'open', on && 'on', !!s.asks && 'asks')} style={deep ? { paddingLeft: `${Math.min(deep, 4) * 22}rem` } : undefined}>
    <button type="button" className={cx('sa-h', mixed && 'sa-mixed')} data-sa={s.id} tabIndex={at ? 0 : -1} aria-expanded={on ? undefined : open} aria-current={on || undefined} title={[name, stateOf(s), says, [...facts, ...what].join(', ')].filter(Boolean).join('\n')} onClick={() => pick(s.id)}
      onContextMenu={(e) => { e.preventDefault(); const r = e.currentTarget.getBoundingClientRect(); menu(s, e.clientX || r.left + 40, e.clientY || r.bottom) }}>
      <Face subs={subs} s={s} size={24} mixed={mixed} /><span className="sa-n" dir="auto">{name}</span><span className="sa-t"><Time s={s} /></span>
      <span className="sa-d" dir="auto">{(group !== groupOf(s) || s.state === 'stopped') && says !== stateOf(s) && <small>{stateOf(s)} · </small>}{s.parent && !deep && <small>{boss(s, subs, task)} · </small>}{says}</span>{facts.length > 0 && <span className="sa-w">{facts.join(', ')}</span>}{what.length > 0 && <span className="sa-m">{what.join(', ')}</span>}
    </button>
    {run && s.can_stop && !open && <B k="gho" h={26} icon="stop" className="sa-x" tabIndex={-1} lab={stops ? 'Stopping' : `Stop ${name}`} title={stops ? 'Stopping' : 'Stop this one'} off={stops} onClick={stop} />}
    {open && <Opened task={task} s={s} subs={subs} />}
  </div>
})

export function SubsPanel({ task, close }: { task: Task; close: () => void }) {
  const subs = useSubs(task.id), el = useRef<HTMLDivElement>(null), [q, setQ] = useState(''), [at, setAt] = useState<Id | null>(null), [menu, setMenu] = useState<{ s: Subagent; x: number; y: number } | null>(null), [, again] = useReducer((n: number) => n + 1, 0)
  // Which parts you opened or closed yourself.
  const folds = useRef(new Map<string, boolean>()).current, held = useRef({ on: false, groups: new Map<Id, Group['key']>() }).current
  useUi(); const inChat = openOf(task.id).chat, row = inChat ? null : openOf(task.id).row
  useLayer(close, true, true)
  // A tab above it is another part of the panel, so then this makes way.
  useEffect(() => { const t = el.current?.closest('.panel')?.querySelector('.tabs'); t?.addEventListener('click', close); return () => t?.removeEventListener('click', close) }, [close])
  const all = [...subs.all.values()], n = { needs: 0, work: 0, failed: 0, done: 0 }
  for (const s of all) n[groupOf(s)]++
  // While the mouse is over the list nothing moves away under it: one that ends stays where it is until you leave.
  for (const s of all) if (!held.on || !held.groups.has(s.id) || s.asks || held.groups.get(s.id) === 'needs') held.groups.set(s.id, groupOf(s))
  const want = q.trim().toLowerCase().split(/\s+/).filter(Boolean)
  const groups = useMemo((): Group[] => {
    const of = (s: Subagent) => held.groups.get(s.id)!
    const rank = (s: Subagent) => ({ needs: 0, work: 1, failed: 2, done: 3 }[of(s)]), sort = (l: Subagent[]) => l.sort((a, b) => rank(a) - rank(b) || (of(a) === 'work' ? a.began.localeCompare(b.began) : (b.ended ?? b.began).localeCompare(a.ended ?? a.began)))
    if (want.length) {
      const word = { working: 'working', done: 'done finished', failed: 'failed', stopped: 'stopped' }, hits = sort(all.filter((s) => { const t = `${nameOf(s)} ${stateOf(s)} ${s.role ?? ''} ${doing(s)} ${s.said ?? ''} ${word[s.state]} ${s.model ?? ''}`.toLowerCase(); return want.every((w) => t.includes(w)) }))
      return hits.length ? [{ key: 'work', name: '', n: hits.length, lines: hits.map((s) => ({ s, deep: 0 })) }] : []
    }
    const parents = new Map<Id, Id>(), kids = new Map<Id, Subagent[]>(), tops: Subagent[] = []
    for (const s of all) {
      const parent = s.parent && subs.all.get(s.parent)
      if (parent && of(s) !== 'needs' && of(parent) !== 'needs') parents.set(s.id, parent.id)
    }
    // A chain that meets itself has no top. Break just that link for display.
    const walked = new Map<Id, Id>(), live = new Set<Id>()
    for (const s of all) {
      let id: Id | undefined = s.id
      while (id && !walked.has(id)) { walked.set(id, s.id); id = parents.get(id) }
      if (id && walked.get(id) === s.id) parents.delete(id)
    }
    for (const s of all) {
      const parent = parents.get(s.id)
      if (parent) {
        if (!kids.has(parent)) kids.set(parent, [])
        kids.get(parent)!.push(s)
      } else tops.push(s)
      if (of(s) === 'work') {
        let id: Id | undefined = s.id
        while (id && !live.has(id)) { live.add(id); id = parents.get(id) }
      }
    }
    const alive = (s: Subagent) => live.has(s.id)
    const down = (s: Subagent, deep: number, out: Line[]) => {
      const stack: Line[] = [{ s, deep }]
      while (stack.length) {
        const line = stack.pop()!
        out.push(line)
        if (!line.s) continue
        const own = kids.get(line.s.id)
        if (!own) continue
        const deep = line.deep + 1, over = sort(own).filter(k => !alive(k)), fold = over.length > 2 && alive(line.s)
        if (fold) {
          const open = folds.get(line.s.id) ?? false
          if (open) for (const s of over.reverse()) stack.push({ s, deep })
          stack.push({ more: line.s.id, deep, n: over.length, open })
        }
        for (const s of own.reverse()) if (!fold || alive(s)) stack.push({ s, deep })
      }
    }
    const part = (key: Group['key'], name: string): Group => { const own = sort(tops.filter((s) => (alive(s) ? 'work' : of(s)) === key)), lines: Line[] = []; for (const s of own) down(s, 0, lines); return { key, name, n: lines.filter((l) => l.s && of(l.s) === key).length, lines } }
    return [part('needs', 'Needs you'), part('work', 'Working'), part('failed', 'Failed'), part('done', 'Finished')].filter((g) => g.n)
  }, [subs.signal.v, q, held.on, menu, at, row, folds.size, [...folds].join()])
  const isOpen = (g: Group) => !g.name || (folds.get(g.key) ?? (g.key !== 'done' || groups.length === 1 || (!!(row ?? inChat) && g.lines.some((l) => l.s?.id === (row ?? inChat)) && !folds.has(g.key))))
  const drawn = groups.flatMap((g) => (isOpen(g) ? g.lines.flatMap((l) => (l.s ? [l.s.id] : [])) : [])), cur = at && drawn.includes(at) ? at : inChat && drawn.includes(inChat) ? inChat : row && drawn.includes(row) ? row : drawn[0]
  const put = (k: string, on: boolean) => { folds.set(k, on); again() }
  const fns = useRef({ pick: (id: Id) => { setAt(id); const o = openOf(task.id); if (o.chat) openChat(task.id, id); else openRow(task.id, o.row === id ? null : id) }, menu: (s: Subagent, x: number, y: number) => setMenu({ s, x, y }) }).current
  const find = (id: Id | undefined) => [...(el.current?.querySelectorAll<HTMLElement>('[data-sa]') ?? [])].find((b) => b.dataset.sa === id)
  // Opened from the chat: that one comes into view, and the list has the keys.
  useEffect(() => { if (subs.state !== 'ready') return; const b = find(row ?? cur); if (b && !document.querySelector('.box textarea:focus')?.closest('.box')?.querySelector('textarea')?.value) b.focus({ preventScroll: true }); b?.scrollIntoView({ block: 'nearest' }) }, [subs.state, row])
  const key = (e: KeyboardEvent<HTMLElement>) => {
    const t = e.target as HTMLElement, i = drawn.indexOf(t.dataset.sa ?? ''), field = t.tagName === 'INPUT'
    if (e.key === 'Escape' && field && q) { e.preventDefault(); e.stopPropagation(); e.nativeEvent.stopImmediatePropagation(); setQ(''); return }
    if (e.ctrlKey || e.altKey || e.metaKey || (i < 0 && !field)) return
    const to = (n: number) => { e.preventDefault(); const id = drawn[Math.max(0, Math.min(drawn.length - 1, n))]; setAt(id); const b = find(id); b?.focus(); b?.scrollIntoView({ block: 'nearest' }) }
    if (e.key === 'ArrowDown') to(field ? 0 : i + 1)
    else if (e.key === 'ArrowUp' && !field) { if (i === 0 && el.current?.querySelector('input')) { e.preventDefault(); el.current.querySelector('input')!.focus() } else to(i - 1) }
    else if (field) return
    else if (e.key === 'Home') to(0)
    else if (e.key === 'End') to(drawn.length - 1)
    else if (e.key === 'ArrowRight' && row !== drawn[i] && !inChat) { e.preventDefault(); openRow(task.id, drawn[i]) }
    else if (e.key === 'ArrowLeft' && row === drawn[i]) { e.preventDefault(); openRow(task.id, null) }
    else if (e.key.length === 1 && e.key !== ' ' && el.current?.querySelector('input')) { e.nativeEvent.stopPropagation(); el.current.querySelector('input')!.focus() }
  }
  const told = [n.needs && `Needs you: ${n.needs}`, n.work && (!n.needs && n.work < all.length ? `${n.work} of ${all.length} working` : `${n.work} working`), n.failed && `${n.failed} failed`, !n.work && n.done && `${n.done} finished`].filter(Boolean).join(', ')
  const items = (s: Subagent): MenuItem[] => {
    const now = subs.all.get(s.id) ?? s
    return [{ t: 'Open its chat', icon: 'message-square', do: () => openChat(task.id, s.id) }, { t: 'Copy its answer', icon: 'copy', off: works(now), do: () => void copyAnswer(task, s.id) }, ...(works(now) && now.can_stop ? [null, { t: 'Stop this one', icon: 'stop' as const, do: () => void tell({ cmd: 'subagent.stop', args: { task: task.id, helper: s.id } }) }] : [])]
  }
  return <div className="sa-all" ref={el} onKeyDown={key}>
    <header className="sheet-h"><h2>Subagents</h2><span className="sa-sum" role="status" title={told}>{told}</span><span className="gap" /><small className="esc">Esc</small><B k="gho" h={26} icon="x" lab="Close, Esc" onClick={close} /></header>
    {all.length > 5 && <div className="sa-q"><Icon n="search" z={14} /><input aria-label="Find a subagent" placeholder="Find a subagent" spellCheck={false} autoComplete="off" value={q} onChange={(e) => setQ(e.target.value)} />{q && <B k="gho" h={24} icon="x" lab="Empty" onClick={() => setQ('')} />}</div>}
    <div className="sheet-b scroll" tabIndex={-1} onPointerEnter={(e) => { if (e.pointerType === 'mouse') held.on = true }} onPointerLeave={() => { held.on = false; again() }}>
      {subs.state === 'loading' && !all.length ? <Ghost n={5} /> : subs.state === 'failed' && !all.length ? <div className="empty"><p>{subs.problem?.text ?? 'The list couldn’t be read'}</p><B onClick={() => subs.read()}>Try again</B></div>
        : !all.length ? <p className="sa-none">{agentName(task.agent)} hasn’t started any subagents here. When it hands out work, you see here who does what.</p>
        : !groups.length ? <p className="sa-none">No subagent matches “{q.trim()}”.</p> : null}
      {groups.map((g) => { const open = isOpen(g); return <section key={g.name || 'found'} aria-label={g.name || 'Found'}>
        {g.name && <button type="button" className="sa-g" aria-expanded={open} onClick={() => put(g.key, !open)}><Icon n="chevron-right" z={13} className="tw" />{g.name}<em>{g.n}</em></button>}
        {open && g.lines.map((l) => l.s ? <Item key={l.s.id} task={task} s={l.s} subs={subs} mixed={subs.mixed} deep={l.deep} group={g.name ? g.key : ''} open={row === l.s.id} on={inChat === l.s.id} at={cur === l.s.id} pick={fns.pick} menu={fns.menu} />
          : <button type="button" key={'more' + l.more} className="sa-g sa-in" style={{ marginLeft: `${l.deep * 22}rem` }} aria-expanded={l.open} onClick={() => put(l.more, !l.open)}><Icon n="chevron-right" z={13} className="tw" />{count(l.n, 'finished one')}</button>)}
      </section> })}
    </div>
    {menu && <Menu className="at" label={`More for ${nameOf(menu.s)}`} style={{ left: menu.x, top: menu.y }} items={items(menu.s)} close={() => setMenu(null)} />}
  </div>
}

// ---------- the chat of one

/// What one subagent did, in the place of the chat, with the same rows. You can read it, not write in it.
export function SubView({ task, id, List }: { task: Task; id: Id; List: ComponentType<{ chat: Chat; task: Task }> }) {
  const subs = useSubs(task.id), s = subs.all.get(id), chat = subChat(task, id), { stop, stops } = useStop(task, s), who = agentName(task.agent), box = useRef<HTMLElement>(null)
  useSignal(chat.signal)
  const back = () => { openChat(task.id, null); setTimeout(() => act.focus?.()) }
  useLayer(back, true, true)
  useEffect(() => { void chat.load() }, [chat])
  useEffect(() => { speak(`The chat of ${nameOf(s)}`); if (!layerOpen()) box.current?.querySelector('button')?.focus({ preventScroll: true }) }, [id])
  useHelperModelName(s, task)
  const facts = s ? [...workOf(s), ...whatOf(s, task)].join(', ') : ''
  return <>
    <header className="sv-h" ref={box}><B k="gho" icon="arrow-left" onClick={back}>Back</B>{s && <Face subs={subs} s={s} size={24} />}
      <div className="sv-name"><h2 dir="auto" title={nameOf(s)}>{nameOf(s)}</h2>{s && <small className="sv-state">{stateOf(s)}</small>}</div>
      {facts && <small className="sv-facts" title={facts}>{facts}</small>}<span className="gap" />{s && <small className="sv-t"><Time s={s} /></small>}
      {s && works(s) && s.can_stop && <B k="gho" off={stops} onClick={stop}>{stops ? 'Stopping' : 'Stop this one'}</B>}</header>
    {chat.state === 'ready' ? chat.rows.list.length ? <List chat={chat} task={task} /> : <div className="chat-mid loading"><p className="empty">Nothing yet. Its steps show here as they happen.</p></div>
      : <div className="chat-mid loading">{chat.problem ? <div className="empty"><p>{chat.problem.text}</p><B onClick={() => void chat.load()}>Try again</B></div> : <Ghost n={4} />}</div>}
    <div className="dock" data-part="box"><div className="strip sv-f">{task.question ? <><Mark s="ask" /><span>{s?.asks ? 'It waits for your answer' : `${task.asked_by ? shownText(task.asked_by.title) : who} asks you something`}</span><span className="gap" /><B k="pri" onClick={back}>Answer</B></>
      : <><Icon n="bot" z={15} /><span>You can only read here. {who} passes on what you want to change.</span><span className="gap" /><B onClick={back}>Message {who}</B></>}</div></div>
  </>
}
