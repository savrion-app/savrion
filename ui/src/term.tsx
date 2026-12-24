import { openHere } from './browse'
import { type KeyboardEvent as Key, type ReactNode, useEffect, useLayoutEffect, useReducer, useRef, useState } from 'react'
import { openChecks } from './checks-open'
import { B, count, cx, Dialog, Icon, Mark, Menu, type MenuItem } from './kit/kit'
import { Over } from './kit/more'
import { AskSite, asksFirst, opens } from './md'
import { checkName } from './row-parts'
import { opening } from './interm-go'
import { StepLine } from './rowview'
import { shown, shownName, shownText } from './shown'
import type { Screen } from './shellview'
import { placed } from './term-place'
import { agentName, ask, chatOf, hears, keep, shell, Signal, sTerms, terms, useSignal, useWorld, world } from './store'
import type { CheckList, Id, Problem, Task, TermInfo } from './types'
import { act, bigPanel, medium, say, scale, tabs, useUi } from './ui'
import './term.css'
import { direct } from './works'
import { shortcutLabel } from './command'

/// The Terminal part of the panel: your own terminals in the copy of this task, and a list of the commands the agent ran.
/// A terminal runs as you, so it only opens when you ask for one. The agent can read it when you allow that, and never type in it.

type Lib = typeof import('./shellview')
let lib: Lib | null = null
const load = async () => (lib ??= await import('./shellview'))

/// What is on the screen in each task: the terminals next to each other, or the agent's commands.
type Shown = { panes: Id[]; on: Id | null; agent: boolean }
const shows = new Map<Id, Shown>(), sShows = new Signal(), fresh = new Set<Id>()
const shownOf = (t: Id) => shows.get(t) ?? shows.set(t, { panes: [], on: null, agent: false }).get(t)!
const names = keep.get<Record<Id, string>>('terms', {})
const name = (id: Id, n: string | null) => { if (n) names[id] = n; else delete names[id]; keep.set('terms', Object.fromEntries(Object.entries(names).filter(([k]) => !world.ready || terms.has(k)))); sShows.fire() }
const mine = (t: Id) => [...terms.values()].filter((x) => x.task === t && !x.agent).sort((a, b) => a.began.localeCompare(b.began) || a.id.localeCompare(b.id))
/// Two with the same name get a number.
function labels(l: TermInfo[]) { const n = new Map<string, number>(); return new Map(l.map((x) => { const w = names[x.id] ?? x.shell, k = (n.get(w) ?? 0) + 1; n.set(w, k); return [x.id, k > 1 ? `${w} ${k}` : w] })) }

/// `instead`: takes the place of this one, which ended. The others next to it stay.
type How = { split?: boolean; run?: string; instead?: Id }
async function openOne(task: Task, o: How = {}) {
  const s = shownOf(task.id), k = scale()
  // About what fits; the real size follows as soon as it's drawn.
  const el = document.querySelector('.sh'), cols = Math.max(20, Math.floor(((el?.clientWidth ?? 560) - 36) / (7.5 * k))), rows = Math.max(5, Math.floor(((el?.clientHeight ?? 600) - 20) / (18 * k)))
  try {
    const r = await ask({ cmd: 'term.open', args: { task: task.id, cols, rows, runs: !!o.run } })
    if (r.is !== 'term') return
    const id = r.term.id; fresh.add(id); terms.set(id, r.term); keep.set('termknown', true)
    if (o.run) name(id, o.run.split(/\s+/).slice(0, 3).join(' '))
    s.panes = placed(s.panes, id, o); s.on = id; s.agent = false; tabs.focus = 'term'
    sTerms.fire(); sShows.fire()
    if (o.instead && terms.has(o.instead)) shut(o.instead)
    if (o.run) { const l = await load(); l.screenOf(id, task.id, true).type(o.run + '\r') }
  } catch (e) { const p = e as Problem; say(p.text ?? 'The terminal didn’t open', { bad: true }) }
}
function shut(id: Id) { ask({ cmd: 'term.close', args: { term: id } }).catch((e: Problem) => say(e.text, { bad: true })) }
hears.add((c) => { if (c?.is === 'term_gone') for (const [task, s] of shows) if (s.panes.includes(c.id)) { const i = s.panes.indexOf(c.id); s.panes = s.panes.filter((x) => x !== c.id); if (s.on === c.id) { s.on = s.panes[Math.max(0, i - 1)] ?? null
  // The keyboard goes to the one that is left. When there is none, no new one opens by itself.
  if (mine(task).length) tabs.focus = 'term' } sShows.fire() } })

export default function Term({ task }: { task: Task }) {
  useSignal(sTerms); useSignal(sShows); useUi(); useWorld()
  const s = shownOf(task.id), all = mine(task.id), label = labels(all), here = all.map((x) => x.id), [menu, setMenu] = useState(false), [edit, setEdit] = useState<Id | null>(null), [busy, setBusy] = useState(false), who = agentName(task.agent), none = task.works === 'alone' && !task.folder, panel = useRef<HTMLDivElement>(null)
  s.panes = s.panes.filter((x) => here.includes(x)); if (!s.panes.length && here.length) { s.panes = [here.at(-1)!]; s.on = s.panes[0] }
  if (!s.on || !s.panes.includes(s.on)) s.on = s.panes[0] ?? null
  const open = (o?: How) => { if (busy) return; setBusy(true); void openOne(task, o).finally(() => setBusy(false)) }
  // Once you know what it is, the key and a click on Terminal open one at once.
  // The first Enter after opening the panel belongs to its button, even before paint.
  useLayoutEffect(() => { if (tabs.focus !== 'term') return; if (none) tabs.focus = null; else if (!here.length && !s.agent && !task.deleted) { if (keep.get('termknown', false)) { tabs.focus = null; open() } else { tabs.focus = null; panel.current!.querySelector<HTMLElement>('.sh-none .b')?.focus() } } })
  const pick = (id: Id) => { if (!s.panes.includes(id)) s.panes = [id]; s.on = id; s.agent = false; tabs.focus = 'term'; sShows.fire() }
  const tab = (id: Id) => {
    const t = terms.get(id)!, on = !s.agent && s.panes.includes(id), n = label.get(id)!
    if (edit === id) return <input key={id} className="rename" aria-label="Name of the terminal" defaultValue={n} autoFocus onFocus={(e) => e.currentTarget.select()} onBlur={(e) => { const v = e.currentTarget.value.trim(); if (v !== n) name(id, v || null); setEdit(null) }}
      onKeyDown={(e) => { e.stopPropagation(); if (e.key === 'Enter') e.currentTarget.blur(); if (e.key === 'Escape') { e.currentTarget.value = n; e.currentTarget.blur() } }} />
    return <span key={id} className={cx('sh-t', on && 'on', id === s.on && 'at', !t.alive && 'off')} onAuxClick={(e) => { if (e.button === 1) { e.preventDefault(); shut(id) } }}>
      <button type="button" role="tab" aria-selected={on} title={`${shownText(n)}${t.alive ? '' : ', ended'}`} onClick={() => pick(id)} onDoubleClick={() => setEdit(id)} onKeyDown={(e) => { if (e.key === 'F2') { e.preventDefault(); e.stopPropagation(); setEdit(id) } if (e.key === 'Delete') { e.preventDefault(); shut(id) } }}>{shownText(n)}</button>
      <button type="button" className="chip-x" aria-label={`Close ${shownText(n)}`} title="Close" onClick={() => shut(id)}><Icon n="x" z={12} /></button></span>
  }
  const arrows = (e: Key) => { const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0; if (!d || e.defaultPrevented) return; const l = [...e.currentTarget.querySelectorAll<HTMLElement>('[role=tab]')], i = l.indexOf(document.activeElement as HTMLElement); if (i < 0) return; e.preventDefault(); l[(i + d + l.length) % l.length].focus() }
  // The tool of the browser tab reads it too, see engine rules.rs. With Full access nothing asks first.
  const sees = task.setting === 'on_its_own' ? `With Full access ${who} can read what it shows, without asking.` : `${who} can only read it when you allow that.`
  const agent = <button type="button" role="tab" className={cx('sh-a', s.agent && 'on')} aria-selected={s.agent} onClick={() => { s.agent = true; sShows.fire() }}>{who}’s commands</button>
  return <div ref={panel} className="sh-all">
    <div className="sh-h"><div className="sh-l" role="tablist" aria-label="Terminals" onKeyDown={arrows}>{here.map(tab)}{agent}</div>
      <span className="add down"><B k="gho" h={26} icon="plus" lab="New terminal" off={none || task.deleted !== null} aria-haspopup="menu" data-opens={menu ? 'on' : undefined} onClick={() => setMenu(!menu)} />{menu && <New task={task} close={() => setMenu(false)} open={open} />}</span>
      {!medium() && <B k="gho" h={26} icon={tabs.big ? 'minimize' : 'maximize'} lab={tabs.big ? 'Back next to the chat' : 'Larger'} onClick={() => bigPanel(!tabs.big)} />}</div>
    {s.agent ? <Commands task={task} /> : here.length ? <div className="sh">{s.panes.map((id) => <Pane key={id} id={id} task={task} on={id === s.on} several={s.panes.length > 1} split={() => open({ split: true })} again={() => open({ instead: id })} rename={() => setEdit(id)} />)}</div>
      : <div className="sh sh-none"><Icon n="square-terminal" z={22} /><h3>{task.works === 'folder' ? 'A terminal in this folder' : task.works === 'alone' ? 'A terminal for this chat' : 'A terminal in this task’s copy'}</h3><p>{none ? 'It opens in the folder of this chat, which is there as soon as the chat makes a file.' : 'Run a command yourself, next to the chat.'} It runs on this computer with everything you may do. {sees}</p><B k="pri" h={32} off={busy || none || task.deleted !== null} onClick={() => open()}>Open a terminal</B></div>}
  </div>
}

/// What + opens: an empty terminal, or one that runs a command of this project at once.
function New({ task, close, open }: { task: Task; close: () => void; open: (o?: { run?: string }) => void }) {
  const [list, setList] = useState<CheckList | null>(null), project = world.projects.get(task.project)
  useEffect(() => { let on = true; if (task.project) ask({ cmd: 'project.checks', args: { project: task.project } }).then((r) => { if (on && r.is === 'checks') setList(r.saved ?? r.suggested) }, () => {}); return () => { on = false } }, [])
  const items: MenuItem[] = [{ t: 'New terminal', icon: 'square-terminal', do: () => open() }, ...(project ? [null] : []), ...(list?.checks.map((c): MenuItem => ({ t: <code>{shown(c.command)}</code>, r: checkName[c.kind], icon: 'play', do: () => open({ run: c.command }) })) ?? []), ...(project ? [{ t: 'Change the commands', icon: 'settings', do: () => openChecks(task.project) } as const] : [])]
  return <Menu className="end sh-new" label="New terminal" items={items} close={close} head={undefined} foot={project ? <p className="menu-f">A command runs in a new terminal, in {direct(task) ? 'this folder' : 'this task’s copy'}.</p> : undefined} />
}

type Ask = { web: string } | { paste: string } | null
/// `own`: the chat itself goes on in it (interm.tsx). There is one, it isn't yours to name or split, and what you paste is a message.
export function Pane({ id, task, on, several, split, again, rename, own }: { id: Id; task: Task; on: boolean; several: boolean; split?: () => void; again?: () => void; rename?: () => void; own?: boolean }) {
  const isFresh = () => fresh.delete(id) || (!!own && opening.delete(task.id)), box = useRef<HTMLDivElement>(null), [s, setS] = useState<Screen | null>(lib ? () => lib!.screenOf(id, task.id, isFresh()) : null), [finding, setFinding] = useState(0), [picked, setPicked] = useState(0), [menu, setMenu] = useState<{ x: number; y: number } | null>(null), [q, setQ] = useState<Ask>(null), [bad, setBad] = useState(false)
  const info = terms.get(id)
  useEffect(() => { let live = true; if (!s) load().then((l) => { if (live) setS(l.screenOf(id, task.id, isFresh())) }, () => { if (live) setBad(true) }); return () => { live = false } }, [])
  useLayoutEffect(() => {
    if (!s) return
    const b = box.current!
    s.show(b)
    let wait = 0
    const ro = new ResizeObserver(() => { clearTimeout(wait); wait = window.setTimeout(() => s.resize(), 30) }), off = s.x.onSelectionChange(() => setPicked(lines(s))); ro.observe(b); setPicked(lines(s))
    const focus = () => { if (own) return; const x = shownOf(task.id); if (x.on !== id) { x.on = id; sShows.fire() } }; b.addEventListener('focusin', focus)
    return () => { ro.disconnect(); clearTimeout(wait); off.dispose(); b.removeEventListener('focusin', focus); s.hide() }
  }, [s])
  useLayoutEffect(() => {
    if (!s) return
    s.ears = {
      web: (url) => { if (/^https?:\/\//i.test(url)) { if (openHere(url)) return; if (asksFirst(url)) setQ({ web: url }); else shell()?.openUrl(url) } }, file: (p, l) => opens.file?.(p, l), find: () => setFinding((n) => n + 1), failed: (p) => say(p.text, { bad: true }), paste,
    }
    return () => { s.ears = null }
  })
  useEffect(() => { if (s && on && !own && tabs.focus === 'term') { tabs.focus = null; s.x.focus() } })
  useEffect(() => { if (s && own) s.x.focus() }, [s])
  /// A line that ends with Enter would run before you read it, so the last Enter stays away. Several lines run one after the other, so that asks first.
  const paste = (t: string) => { const text = t.replace(/(\r?\n)+$/, ''); if (!text) return; if (text.includes('\n') && !own) setQ({ paste: text }); else s!.x.paste(text) }
  const fromClip = () => void navigator.clipboard.readText().then((t) => { s!.x.focus(); paste(t) }, () => { s!.x.focus(); say(`Press ${shortcutLabel('Ctrl V')} to paste here`) })
  const give = () => { const t = s!.x.getSelection(); if (!t.trim()) return; act.attach?.(t.replace(/\s+$/, ''), 'terminal.txt'); s!.x.clearSelection() }
  const done = () => { setQ(null); s?.x.focus() }
  const items = (): MenuItem[] => [
    ...(picked ? [...(act.attach && !own ? [{ t: 'Add to message', icon: 'message-square', r: count(picked, 'line'), do: give } as const] : []), { t: 'Copy', icon: 'copy', r: 'Ctrl C', do: () => s!.copy() } as const] : []),
    ...(info?.alive ? [{ t: 'Paste', icon: 'arrow-down', r: 'Ctrl V', do: fromClip } as const] : []), null, { t: 'Select all', icon: 'list-checks', do: () => s!.x.selectAll() }, { t: 'Find', icon: 'search', r: 'Ctrl F', do: () => setFinding((n) => n + 1) },
    ...(own ? [] : [null, { t: 'Split', icon: 'panel-right', do: split } as const, { t: 'Rename', icon: 'pencil', do: rename } as const, { t: 'Clear', icon: 'x', do: () => { s!.clear(); s!.x.focus() } } as const, { t: 'Close', icon: 'trash', do: () => shut(id) } as const])]
  return <section className={cx('sh-p', several && on && 'on')} aria-label="Terminal" onContextMenu={(e) => { e.preventDefault(); if (s) setMenu({ x: e.clientX, y: e.clientY }) }}>
    <div ref={box} className="sh-b" />
    {bad && <p className="ft-none">The terminal couldn’t be drawn. Close this part and open it again.</p>}
    {finding > 0 && s && <Find s={s} again={finding} close={() => { setFinding(0); s.x.focus() }} />}
    {picked > 0 && act.attach && !own && !menu && <button type="button" className="b sh-add has" onPointerDown={(e) => e.preventDefault()} onClick={give}><Icon n="message-square" z={14} />Add to message<small>{count(picked, 'line')}</small></button>}
    {info && !info.alive && !own && <div className="sh-e" role="status"><Mark s={info.code ? 'fail' : 'ready'} z={13} /><span>This terminal has ended{info.code ? `, with code ${info.code}` : ''}</span><span className="gap" /><B h={26} onClick={again}>Start again</B><B k="gho" h={26} onClick={() => shut(id)}>Close</B></div>}
    {menu && <Menu className="at" label="Terminal" style={{ left: menu.x, top: menu.y }} items={items()} close={() => setMenu(null)} />}
    {q && ('web' in q ? <AskSite href={q.web} close={done} /> : <Dialog label="Paste several lines?" className="ask sh-q" close={done}><h2>Paste {count(q.paste.split('\n').length, 'line')}?</h2><p>The terminal may run each line as soon as it’s there.</p><pre className="scroll" tabIndex={0}>{shown(q.paste)}</pre>
      <div className="acts"><B data-first h={34} onClick={done}>Cancel</B><B k="pri" h={34} onClick={() => { const t = q.paste; done(); s!.x.paste(t) }}>Paste</B></div></Dialog>)}
  </section>
}
/// How many lines are selected. Nothing but spaces is nothing.
const lines = (s: Screen) => { if (!s.x.hasSelection()) return 0; const t = s.x.getSelection(); return t.trim() ? t.replace(/\s+$/, '').split('\n').length : 0 }

let before = ''
function Find({ s, again, close }: { s: Screen; again: number; close: () => void }) {
  const input = useRef<HTMLInputElement>(null), [q, setQ] = useState(() => { const t = s.x.getSelection().trim(); return t && t.length < 100 && !t.includes('\n') ? t : before }), [n, setN] = useState({ at: -1, all: 0 })
  useEffect(() => { input.current!.focus(); input.current!.select() }, [again])
  const look = { decorations: { matchBackground: '#7A5C1E', matchOverviewRuler: '#F0B429', activeMatchBackground: '#B8860B', activeMatchColorOverviewRuler: '#FFD166' } }
  useEffect(() => { const d = s.search.onDidChangeResults((r) => setN({ at: r.resultIndex, all: r.resultCount })); return () => { d.dispose(); s.search.clearDecorations(); s.x.clearSelection() } }, [])
  useEffect(() => { before = q; if (q) s.search.findPrevious(q, { ...look, incremental: true }); else { s.search.clearDecorations(); s.x.clearSelection(); setN({ at: -1, all: 0 }) } }, [q])
  const go = (d: 1 | -1) => { if (q) s.search[d < 0 ? 'findPrevious' : 'findNext'](q, look) }
  return <div className="finder" role="search" data-keys="" onKeyDown={(e) => {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close() } else if (e.key === 'Enter' || e.key === 'F3') { e.preventDefault(); e.stopPropagation(); go(e.shiftKey ? 1 : -1) } else if (e.ctrlKey && e.key.toLowerCase() === 'f') { e.preventDefault(); e.stopPropagation(); input.current!.select() }
  }}><Icon n="search" z={15} /><input ref={input} aria-label="Find in this terminal" placeholder="Find" value={q} spellCheck={false} autoComplete="off" onChange={(e) => setQ(e.target.value)} />
    <small role="status">{!q ? '' : n.all ? (n.at >= 0 ? `${n.at + 1} of ${n.all}` : `${n.all}`) : 'Nothing found'}</small><B k="gho" h={26} icon="arrow-up" lab="Previous, Enter" off={!n.all} onClick={() => go(-1)} /><B k="gho" h={26} icon="arrow-down" lab="Next, Shift Enter" off={!n.all} onClick={() => go(1)} /><B k="gho" h={26} icon="x" lab="Close, Esc" onClick={close} /></div>
}

/// Every command the agent ran in this chat, the newest at the bottom, with what came out of it. Only to read.
function Commands({ task }: { task: Task }): ReactNode {
  const chat = chatOf(task), box = useRef<HTMLDivElement>(null), end = useRef(true), [, again] = useReducer((n: number) => n + 1, 0), [busy, setBusy] = useState(false); useSignal(chat.signal)
  const list = chat.rows.list.flatMap((r) => (r.k === 'work' ? r.items.flatMap((it) => (it.k === 'step' && it.step.kind === 'command' ? [it] : [])) : []))
  useLayoutEffect(() => { if (end.current) box.current!.scrollTop = box.current!.scrollHeight })
  const openAt = (f: () => void) => { end.current = false; f(); again() }
  return <div ref={box} className="sh sh-c scroll" tabIndex={0} onScroll={(e) => { const b = e.currentTarget; end.current = b.scrollTop + b.clientHeight > b.scrollHeight - 8 }}><Over>
    {chat.more && <button type="button" className="more" disabled={busy} onClick={() => { setBusy(true); end.current = false; void chat.loadOlder().finally(() => setBusy(false)) }}>Show older ones</button>}
    {list.map((it) => <div key={it.id} className="sh-s"><StepLine it={it} chat={chat} live={false} n={1} openAt={openAt} /></div>)}
    {!list.length && <p className="ft-none">{chat.more ? `No commands in the last part of this chat.` : `${shownName(agentName(task.agent))} ran no commands in this task yet.`}</p>}
  </Over></div>
}
