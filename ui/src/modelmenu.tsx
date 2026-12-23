import { Fragment, type KeyboardEvent, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import './picker.css'
import { Newer, openUpdate } from './agent-update'
import { accountName, accountOf, asAccount, eachAccount, type PickAccount, type Seen } from './accounts'
import { tell } from './ask'
import { helperModels } from './helper-model'
import { type ModelMenuProps, estimateOf, howToSetUp, isReady, notThere } from './composer'
import { inUse, upFront } from './curated'
import { going } from './going'
import { AgentLogo, B, cx, Icon, Meter, usePop } from './kit/kit'
import { icons } from './mode'
import { brief, ModeList } from './modemenu'
import { keyOf } from './theme'
import { MenuResets } from './resets'
import { GetClaude, GetCodex, SignB } from './signs'
import { agentName, agentPrefs, effortName, modelOf, settingName, useSignal, useWorld } from './store'
import type { AgentInfo, AgentKind, Effort, Model } from './types'
import { go, scale } from './ui'
import { planNow, usageTitle, useUsageNow } from './usage'

const hints: Record<Effort, string> = { low: 'Quick, for small things', medium: 'Everyday work', high: 'Thinks before it edits', extra: 'Hard bugs, big changes', max: 'For the hardest work' }
/// Movement only with full motion.
const calm = () => !!document.documentElement.dataset.motion || matchMedia('(prefers-reduced-motion: reduce)').matches

/// Effort as plain words in one row. What each does, and how long a turn takes, is in its title; arrows move the choice.
function EffortRow({ list, value, set, agent }: { list: Effort[]; value: Effort; set: (e: Effort) => void; agent?: AgentInfo }) {
  const take = (k: number) => { const e = list[Math.min(list.length - 1, Math.max(0, k))]; if (e !== value) set(e) }
  return (
    <div className="effort">
      <div className="effort-s" role="radiogroup" aria-label="Effort"
        onKeyDown={(e) => { const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0; if (d) { e.preventDefault(); take(list.indexOf(value) + d); const at = e.currentTarget; setTimeout(() => at.querySelector<HTMLElement>('[aria-checked=true]')?.focus()) } }}>
        <span>Effort</span>
        {list.map((e) => { const t = estimateOf(agent, e); return <button key={e} type="button" role="radio" aria-checked={e === value} tabIndex={e === value ? 0 : -1} className={cx(e === value && 'on')} title={t ? `${hints[e]}, ${t} a turn` : hints[e]} onClick={() => take(list.indexOf(e))}>{effortName[e]}</button> })}
      </div>
    </div>
  )
}

/// Where you pick an agent that doesn't have to ask: what Savrion can't keep safe then.
const late = 'It can do a step without asking first. Undo works for the files of your project, not for anything else on this computer.'
/// How much of its plan an agent used, in a few words, or what it still needs.
/// In the same words as the sidebar: "91%, resets 13:02", or what matters more, such as "out around 12:40".
const used = (a: Seen) => { const u = isReady(a) ? planNow(a) : null; return { u, words: !isReady(a) ? notThere(a) : !u ? (a.kind === 'claude' || a.kind === 'codex' ? 'Usage unavailable' : '') : u.state === 'full' ? u.line : u.state === 'fresh' ? '' : u.short || `${u.pct}%${u.back ? `, resets ${u.back}` : ''}` } }
/// Small marks beside a name, only from what the engine says.
/// Added agents that passed real tasks on Windows and Linux (docs/agents.md). Not on a Mac yet.
const tried = new Set(/^Mac/i.test(navigator.platform) ? [] : ['goose', 'qwen', 'kimi', 'vibe', 'cline', 'aider'])
const tags = (a: AgentInfo) => [a.acp?.command && !tried.has(a.acp.preset ?? '') ? <em key="x" className="pk-tag" title="Added by its ACP command. Savrion supports these as an experiment.">Experimental</em> : null,
  a.old ? <em key="o" className="pk-tag" title={`Older than any version Savrion was tried with. Update it with: ${a.old}`}>Older version</em> : null]
/// The words that fit what you look for stand out.
const lit = (t: string, f: string): ReactNode => { const i = f ? t.toLowerCase().indexOf(f) : -1; return i < 0 ? t : <>{t.slice(0, i)}<mark className="pk-m">{t.slice(i, i + f.length)}</mark>{t.slice(i + f.length)}</> }
/// The effort a model gets when you choose it: the one you had if it has that, otherwise High, otherwise its first.
const effortFor = (m: Model | null, e: Effort | null) => !m ? null : e && m.efforts.includes(e) ? e : m.efforts.includes('high') ? 'high' : (m.efforts[0] ?? null)

const favOf = (a: AgentInfo, m: Model) => `${a.kind}:${m.id}`
const star = (k: string) => agentPrefs.set({ fav: agentPrefs.fav.includes(k) ? agentPrefs.fav.filter((x) => x !== k) : [...agentPrefs.fav, k] })

/// Above the models of an agent: its logo and name, and how much of its plan is used. Always there, so no model looks like another agent's.
function Head({ a, name }: { a: Seen; name?: string }) {
  useUsageNow()
  const { u, words } = used(a)
  return <div className="plan-l pk-h" title={u ? usageTitle(a) : words || undefined}><span aria-hidden className="pk-lg"><AgentLogo a={a.kind} z={16} /></span><span>{agentName(a.kind)}{name && `, ${name}`}</span>{tags(a)}<small>{words}</small></div>
}
/// The accounts of one agent, when there is more than one: whose plan this task uses.
function AccountLines({ a, p, fixed }: { a: AgentInfo; p: PickAccount; fixed: boolean }) {
  const cur = p.of(a.kind)
  return <div className="plan-a" role="radiogroup" aria-label={`Account for ${agentName(a.kind)}`}>{eachAccount(a).map((s) => {
    const id = s.account ?? '', on = id === cur, { u, words } = used(s)
    return <button key={id} type="button" role="radio" aria-checked={on} data-account={id || 'usual'} title={[accountName(a.kind, s.account), u && usageTitle(s)].filter(Boolean).join('\n')} className={cx('model acc-o', on && 'on')} onClick={() => { if (!on) p.set(a.kind, id) }}>{u ? <Meter p={u.pct} z={14} tone={u.tone} /> : <Icon n="bot" z={14} className="dim" />}<b>{accountName(a.kind, s.account)}</b><small>{words}</small>{on && <Icon n="check" z={16} />}</button>
  })}{fixed && <p className="plan-how">With another account this chat starts a new session there, with what was said so far.</p>}</div>
}
function HelperModels({ a, helpers }: { a: Seen; helpers: NonNullable<ModelMenuProps['helpers']> }) {
  const [picked, choose] = helpers, options = helperModels(a.kind, a.account ?? '')
  if (!options.length) return null
  return <div className="effort helpers">
    <div className="effort-h"><b>Default for new subagents</b><span>Some subagents choose their own model.</span></div>
    <div role="radiogroup" aria-label="Default for new subagents">
      {[{ id: '', name: 'Agent decides' }, ...options].map(({ id, name }) => {
        const on = (picked?.id ?? '') === id
        return <button key={id} type="button" className={cx('model', 'acc-o', on && 'on')} role="radio" aria-checked={on} data-subagent-model={id}
          onClick={() => choose(!id || !a.version ? null : { id, version: a.version })}>
          <b>{name}</b>{on && <Icon n="check" z={16} />}
        </button>
      })}
    </div>
  </div>
}
/// What an agent that can't work yet needs, in the place of its models: what is wrong, and the one thing to do about it. The how is in its title.
function Fix({ a }: { a: Seen }) {
  const [busy, setBusy] = useState(false)
  const again = () => { setBusy(true); void tell({ cmd: 'agents.check', args: {} }).finally(() => setBusy(false)) }
  const out = a.version !== null, codex = a.kind === 'codex', get = !a.found && (codex || a.kind === 'claude')
  return <div className="pk-st" role="note" title={out ? undefined : howToSetUp(a) || undefined}>
    <span>{out ? 'Sign in to use it' : get ? `${a.old ? 'Install or update' : 'Install'} ${codex ? 'Codex CLI' : 'Claude Code'}, then come back here` : howToSetUp(a) || 'Savrion found it, but it doesn’t answer yet'}</span>
    {out ? <SignB a={a} h={26} /> : get ? codex ? <GetCodex /> : <GetClaude /> : <B k="gho" h={26} off={busy} onClick={again}>{busy ? 'Checking' : 'Check again'}</B>}
  </div>
}

/// The one menu behind the composer's model button: a rail of agent logos, a search, the models grouped by agent, the effort,
/// and at the bottom how much the agent may decide, which opens as a page of its own. Elsewhere (automations, issues, going back)
/// it's only models and effort. Only the agents most people know, and any other that is installed and on, are listed; a search finds the rest.
/// A running chat has its own agent first, and then the others on this computer: one of those gets the chat handed over.
export function ModelMenu({ value, fixed, set, close, accounts, helpers, mode, also }: ModelMenuProps) {
  const box = usePop(close), [page, setPage] = useState(mode?.page ?? 'models'), scroller = useRef<HTMLDivElement>(null), search = useRef<HTMLInputElement>(null)
  // Each agent only with the models the engine says it has. One that can't work yet shows how to set it up instead.
  const w = useWorld(), chat = fixed && mode?.task ? w.tasks.get(mode.task) : undefined
  // The same chats as "Hand over to another agent" in its menu, and the same window: that one says what the new agent is told, and that one that works stops first.
  const moves = !!chat && chat.seq > 0 && !chat.deleted && !chat.spot && chat.state !== 'merging', other = (a: AgentInfo) => fixed && a.kind !== value.agent
  const hand = (a: AgentKind, m: Model | null, account = accountOf(a, chat?.project)) => { close(); going.set({ is: 'hand', task: chat!.id, to: { agent: a, model: m?.id ?? null, effort: effortFor(m, value.effort) }, account }) }
  const theirs: PickAccount = { of: (k) => accountOf(k, chat?.project), set: (k, id) => hand(k, null, id) }
  const all = w.agents.map((a) => (accounts ? asAccount(a, (other(a) ? theirs : accounts).of(a.kind)) : a)).filter((a) => (!other(a) || (moves && a.kind !== 'fake' && (isReady(a) || inUse(a)))) && (!agentPrefs.off.includes(a.kind) || a.kind === value.agent) && (!isReady(a) ? a.kind !== 'fake' : a.acp || a.models.length > 0 || a.kind !== 'fake')).sort((a, b) => +other(a) - +other(b))
  const [q, setQ] = useState(''), f = q.trim().toLowerCase(), fits = (a: AgentInfo, name: string) => !f || `${name} ${agentName(a.kind)}`.toLowerCase().includes(f)
  // A search also looks through the agents that aren't listed up front.
  const list = f ? all : all.filter((a) => a.kind === 'fake' || a.kind === value.agent || upFront(a))
  const here = all.find((a) => a.kind === value.agent), now = here && isReady(here) ? modelOf(value.agent, value.model, here.models) : null
  const shown = list.filter((a) => !f || (isReady(a) && a.models.some((m) => fits(a, m.name))) || agentName(a.kind).toLowerCase().includes(f))
  const rail = list.length > 2, searching = rail || all.length > list.length || all.reduce((n, a) => n + a.models.length, 0) > 8
  const [cur, setCur] = useState<string>(value.agent), jumping = useRef(0)
  const [two, setTwo] = also ?? [null, null], isTwo = (a: AgentInfo, m: Model | null) => !!two && two.agent === a.kind && two.model === (m?.id ?? null)
  useEffect(() => { if (mode?.page) setPage(mode.page) }, [mode?.page])
  const pick = (a: AgentInfo, m: Model | null) => {
    if (other(a)) return hand(a.kind, m)
    // The second one you chose becomes the first, and the first the second.
    if (setTwo && isTwo(a, m)) setTwo({ agent: value.agent, model: value.model, effort: value.effort })
    set({ agent: a.kind, model: m?.id ?? null, effort: effortFor(m, value.effort) })
  }
  useSignal(agentPrefs.s)
  // Your favourites stand on top, also in their own place below. Not while you search, and only what can be chosen here now.
  const favs = f ? [] : agentPrefs.fav.flatMap((k) => all.flatMap((a) => (isReady(a) && !other(a) ? a.models.filter((m) => favOf(a, m) === k).map((m) => [a, m] as const) : [])))
  /// One model. With a plus beside it you ask this one too: a second task with the same message.
  const row = (a: AgentInfo, m: Model | null, lead = false) => {
    const on = a.kind === value.agent && (m ? m.id === now?.id : !now), second = isTwo(a, m), name = m?.name ?? (a.acp ? `Set in ${agentName(a.kind)}` : 'Agent decides'), k = m && favOf(a, m), fav = !!k && agentPrefs.fav.includes(k)
    return <div key={m?.id ?? ''} className="pk-row" role="none"><button type="button" role="option" aria-selected={on} aria-keyshortcuts={[setTwo && !on && '+', k && '*'].filter(Boolean).join(' ') || undefined} aria-description={fav && !lead ? 'Favourite' : undefined} className={cx('model pk-o', on && 'on', second && 'two', lead && 'pk-led')} title={other(a) ? `Hand this chat over to ${agentName(a.kind)}, ${name}` : m?.default && a.models.length > 1 ? `${name}, the default` : name} onClick={() => pick(a, m)}>
      {lead && <AgentLogo a={a.kind} z={16} />}<b>{m ? lit(name, f) : name}</b>{lead && <span className="hidden">{agentName(a.kind)}</span>}{second && <em className="pk-tag">Also</em>}{on && <Icon n="check" z={16} />}</button>
      {setTwo && !on && <button type="button" tabIndex={-1} aria-hidden className={cx('pk-add pk-two', second && 'on')} title={second ? 'Ask only one' : 'Also ask this one, in a second task'} onClick={() => setTwo(second ? null : { agent: a.kind, model: m?.id ?? null, effort: effortFor(m, value.effort) })}><Icon n={second ? 'x' : 'plus'} z={14} /></button>}
      {k && <button type="button" tabIndex={-1} aria-hidden className={cx('pk-add pk-star', fav && 'on')} title={fav ? 'Not a favourite anymore' : 'Keep on top as a favourite'} onClick={() => star(k)}><Icon n="star" z={14} /></button>}</div>
  }
  const groups = () => [...(scroller.current?.querySelectorAll<HTMLElement>('.pk-g') ?? [])]
  const options = () => [...(scroller.current?.querySelectorAll<HTMLElement>('[role=option]') ?? [])]
  // As tall as there is room on its side of the box. With hardly any it lies over the box instead, so that several models still show, also with large text.
  const [room, setRoom] = useState<number | null>(null)
  useLayoutEffect(() => {
    const fit = () => { const el = box.current, at = (el?.closest('.box') ?? el?.parentElement)?.getBoundingClientRect(); if (!el || !at) return; const down = el.parentElement!.classList.contains('down'); const side = Math.floor(down ? innerHeight - at.bottom - 16 : at.top - 16); setRoom(Math.max(Math.min(240 * scale(), innerHeight - 16), side)) }
    fit(); addEventListener('resize', fit); return () => removeEventListener('resize', fit)
  }, [])
  // The chosen one is in view when it opens, and typing goes to the search at once.
  useLayoutEffect(() => {
    // On the page of the four choices the focus goes to the chosen one, so it isn't lost with the row that opened it.
    if (page === 'mode') { if (mode?.page !== 'mode') box.current?.querySelector<HTMLElement>('.mode.on, .mode')?.focus(); return }
    if (page !== 'models') return
    const s = scroller.current, on = s?.querySelector<HTMLElement>('[aria-selected=true]')
    if (s && on && on.offsetTop + on.offsetHeight > s.clientHeight) s.scrollTop = on.offsetTop - s.clientHeight / 3
    if (mode?.page !== 'mode') (search.current ?? on ?? s?.querySelector<HTMLElement>('[role=option]'))?.focus({ preventScroll: true })
  }, [page])
  /// The rail follows the list: the agent whose models fill the top of it.
  const spy = () => {
    const s = scroller.current
    if (!s || s.scrollHeight <= s.clientHeight + 2 || performance.now() < jumping.current) return
    const g = groups(), top = s.scrollTop + 12, at = s.scrollTop > 0 && s.scrollTop + s.clientHeight >= s.scrollHeight - 2 ? g.at(-1) : g.filter((x) => x.offsetTop <= top).at(-1) ?? g[0]
    if (at && at.dataset.agent !== cur) setCur(at.dataset.agent!)
  }
  useEffect(spy, [f])
  const jump = (kind: string, focus = false) => {
    const s = scroller.current, g = groups().find((x) => x.dataset.agent === kind)
    if (!s || !g) return
    setCur(kind); jumping.current = performance.now() + (calm() ? 60 : 500)
    s.scrollTo({ top: g.offsetTop, behavior: calm() ? 'auto' : 'smooth' })
    if (focus) g.querySelector<HTMLElement>('[role=option], [role=radio], button')?.focus({ preventScroll: true })
  }
  const step = (e: KeyboardEvent, from: HTMLElement | null) => {
    const l = options(), i = from ? l.indexOf(from) : -1, k = e.key
    const to = k === 'ArrowDown' ? l[i + 1] : k === 'ArrowUp' ? (i <= 0 ? search.current : l[i - 1]) : k === 'Home' ? l[0] : k === 'End' ? l.at(-1)
      : k === 'PageDown' || k === 'PageUp' ? (() => { const g = groups(), at = g.findIndex((x) => x.contains(from ?? x)), n = g[Math.max(0, Math.min(g.length - 1, at + (k === 'PageDown' ? 1 : -1)))]; if (n) jump(n.dataset.agent!); return n?.querySelector<HTMLElement>('[role=option]') })() : undefined
    if (to === undefined) return false
    e.preventDefault(); to?.focus({ preventScroll: false }); return true
  }
  const tall = room ? { maxHeight: `min(560rem, ${room}px)` } : undefined
  if (mode && page === 'mode') return (
    <div ref={box} className="menu models modes" role="dialog" aria-label={`How much may ${mode.agent} decide?`} data-shot="pick-menu" style={tall}>
      <button type="button" className="menu-h back" onClick={() => setPage('models')}><Icon n="arrow-left" z={14} />How much may {mode.agent} decide?<span>{keyOf('mode')}</span></button>
      <ModeList menu value={value.setting} agent={mode.agent} task={mode.task} set={(setting) => { close(); set({ setting }) }} />
    </div>
  )
  return (
    <div ref={box} className={cx('menu models pk', rail && 'pk-has-rail')} role="dialog" aria-label="Model and effort" data-shot="pick-menu" style={tall}>
      {rail && <nav className="pk-rail" aria-label="Agents">{list.map((a) => <button key={a.kind} type="button" className={cx('pk-r', cur === a.kind && 'on', !isReady(a) && 'off')} aria-label={agentName(a.kind)} title={`${agentName(a.kind)}${isReady(a) ? '' : `, ${notThere(a).toLowerCase()}`}`} aria-current={cur === a.kind || undefined}
        onClick={() => { if (f && !shown.includes(a)) setQ(''); requestAnimationFrame(() => jump(a.kind, true)) }}
        onKeyDown={(e) => { const d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0; if (!d) return; e.preventDefault(); const b = [...e.currentTarget.parentElement!.children] as HTMLElement[]; b[(b.indexOf(e.currentTarget) + d + b.length) % b.length].focus() }}>
        <AgentLogo a={a.kind} z={18} /></button>)}</nav>}
      <div className="pk-main">
        {searching && <label className="model-f pk-s"><Icon n="search" z={14} /><input ref={search} type="text" aria-label="Search models" placeholder={rail ? 'Search agents and models' : 'Search models'} value={q} autoComplete="off" spellCheck={false}
          onChange={(e) => { setQ(e.target.value); scroller.current?.scrollTo({ top: 0 }) }}
          onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); /* Nothing typed: the first model isn't one you chose. */ if (f) options()[0]?.click(); else close() } else if (e.key === 'ArrowDown') { e.preventDefault(); (scroller.current?.querySelector<HTMLElement>('[aria-selected=true]') && !f ? scroller.current.querySelector<HTMLElement>('[aria-selected=true]') : options()[0])?.focus() } }} />
          {q && <button type="button" className="pk-x" aria-label="Clear the search" onClick={() => { setQ(''); search.current?.focus() }}><Icon n="x" z={14} /></button>}</label>}
        <div ref={scroller} className="pk-list" onScroll={spy} onWheel={() => { jumping.current = 0 }}
          onKeyDown={(e) => {
            const t = e.target as HTMLElement, beside = (s: string) => t.matches('[role=option]') ? t.parentElement!.querySelector<HTMLElement>(s) : null, add = e.key === '+' ? beside('.pk-two') : e.key === '*' ? beside('.pk-star') : null
            // On a model, + asks that one too and * makes it a favourite (the plus and the star beside it are for the mouse).
            if (add) { e.preventDefault(); add.click(); return }
            if (t.matches('[role=option]') && step(e, t)) return; if (e.key.length !== 1 || e.ctrlKey || e.altKey || e.metaKey || e.key === ' ') return
            // Letters go to the search, or without one back to the message, where you were typing.
            const to = search.current ?? box.current?.closest('.box')?.querySelector('textarea')
            to?.focus(); if (!search.current && to) close() }}>
          {favs.length > 0 && <div className="pk-fav"><div className="plan-l pk-h"><span aria-hidden className="pk-lg"><Icon n="star" z={14} /></span><span>Favourites</span></div><div role="listbox" aria-label="Favourite models">{favs.map(([a, m]) => <Fragment key={favOf(a, m)}>{row(a, m, true)}</Fragment>)}</div></div>}
          {shown.map((a) => {
            const ms = isReady(a) ? a.models.filter((m) => fits(a, m.name) || agentName(a.kind).toLowerCase().includes(f)) : []
            // One without models of its own keeps its own choice, also next to those of OpenRouter.
            const own = a.models.some((m) => !m.id.startsWith('openrouter:'))
            // Each agent: its head, then a list of only its models, so a reader hears a clean list.
            return <div key={a.kind} className="pk-g" role="group" aria-label={agentName(a.kind)} data-agent={a.kind}>
              {accounts && a.accounts?.length ? <><Head a={a} /><AccountLines a={w.agents.find((x) => x.kind === a.kind)!} p={other(a) ? theirs : accounts} fixed={fixed && !other(a)} /></> : <Head a={a} />}
              {other(a) && isReady(a) && <p className="plan-how">Takes over this chat when you choose it.</p>}
              <MenuResets a={a} />
              {!isReady(a) ? <Fix a={a} />
                : <div role="listbox" aria-label={`${agentName(a.kind)} models`}>{(own ? ms : [null, ...ms]).map((m) => row(a, m))}</div>}
              {isReady(a) && <Newer a={a} open={() => openUpdate(w.agents.find((x) => x.kind === a.kind)!)} />}
              {isReady(a) && !a.models.length && !a.acp && <p className="plan-how">It uses the model it’s set to.</p>}
              {isReady(a) && a.acp && !a.acp.asks_first && <p className="plan-how">{late}</p>}
            </div>
          })}
          {!all.length && <div className="pk-st pk-empty" role="note"><span>No agent here yet. Install Claude Code, Codex or OpenCode.</span><B k="gho" h={26} onClick={() => void tell({ cmd: 'agents.check', args: {} }, 'Looked for agents again')}>Check again</B></div>}
          {!!all.length && !shown.length && <div className="pk-none"><p>Nothing called “{q.trim()}”.</p><B k="gho" h={26} onClick={() => { setQ(''); search.current?.focus() }}>Show all</B></div>}
          {!fixed && !f && <button type="button" className="model pk-more" onClick={() => { close(); go({ at: 'settings', page: 'agents' }) }}><Icon n="plus" z={14} /><b>Add another agent</b></button>}
        </div>
        {helpers && here && !fixed && !accounts?.of(here.kind) && <HelperModels a={here} helpers={helpers} />}
        {now && now.efforts.length > 1 && <EffortRow key={now.id} list={now.efforts} value={value.effort && now.efforts.includes(value.effort) ? value.effort : now.efforts[0]} agent={here} set={(effort) => set({ effort })} />}
        {mode && <button type="button" className="mode-r" aria-haspopup title="Change how much agents may decide" onClick={() => setPage('mode')}>
          <Icon n={icons[value.setting]} z={16} className={value.setting === 'on_its_own' ? 'amf' : undefined} /><b>{settingName[value.setting]}</b><small>{brief[value.setting]}</small><Icon n="chevron-right" z={14} /></button>}
      </div>
    </div>
  )
}
