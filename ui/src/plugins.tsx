import { type CSSProperties, type KeyboardEvent as Key, type MouseEvent as Click, type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import './plugins.css'
import { AddSkill, addReady, Agents2 } from './addskill'
import { tell } from './ask'
import { BroughtWindow } from './brought'
import { fromReady, type Offer, offers as readOffers, search } from './catalogue'
import { FindMore, type Have } from './findmore'
import { TitleBar } from './frame'
import { AgentLogo, ago, B, cx, Dialog, Icon, Mark, Menu, type MenuItem } from './kit/kit'
import type { IconName } from './kit/icons'
import { copy } from './md'
import { PlugIcon } from './plugicon'
import { Ln, Sec } from './plugkit'
import * as m from './plugs'
import * as own from './plugservice'
import { connect, openAgain, signBad, signHost, sSign, stopSign, waitingFor } from './plugsign'
import { Found, roam, Seg, Switch } from './setkit'
import { shown, shownName } from './shown'
import { ask, shell, useSignal, useWorld } from './store'
import type { AgentKind, ConnectService, Id, Plug, PlugKind, PlugPage, PlugPlan, Problem, SkillFrom } from './types'
import { before, go, say, step, useLayer, view, type View, withUndo } from './ui'
import { onWindows } from './startup-label'

/// Plugins: everything agents can use. The skills, apps (MCP servers) and plugins that Claude Code and Codex have, with a switch for
/// each, and the apps with a key of your own (plugservice.tsx). One list, and a page for each. Beside your work, or as a page of Settings after a search there. Opening it only reads files. Names and descriptions were written by somebody else, so they're shown as plain text.

type Tab = 'all' | PlugKind
/// What stays when you open one and come back, or leave the screen and return.
const mem: { page: PlugPage | null; at: Id | null; tab: Tab; top: number; from: string | null } = { page: null, at: null, tab: 'all', top: 0, from: null }
const demoMore = import.meta.env.MODE === 'demo' ? () => import('./demo-plugmore').then((x) => x.more) : null
const FEW = 8
const tabs: [Tab, string][] = [['all', 'All'], ['server', 'Apps'], ['plugin', 'Plugins'], ['skill', 'Skills']]
const notes: Record<PlugKind, string> = {
  server: 'Programs and websites that give an agent more tools',
  plugin: 'Packs of skills and apps',
  skill: 'Instructions an agent reads when they fit. Type / in a message to pick one',
}
const seenAt = (at: string) => { const t = ago(at); return t === 'now' ? 'just now' : `${t} ago` }

type Act = {
  project: Id | null; where: string; busy: ReadonlySet<string>; pending: ReadonlyMap<string, boolean | null>; failed: ReadonlyMap<string, { why: string; again: () => void }>
  turn: (key: string, parts: Plug[], to: boolean | null) => void; check: (it: m.Item[]) => void; open: (it: m.Item) => void; menu: (e: Click, it: m.Item) => void
  sign: (it: m.Item) => void; signOut: (it: m.Item, a: AgentKind) => void
  look: () => void; add: (text: string) => void; known: (k: m.Known) => void; skill: (from: SkillFrom, o?: Offer) => void; remove: (it: m.Item) => void; page: (f: () => ReturnType<typeof ask>, bad?: (p: Problem) => void) => Promise<boolean | 'old'>; q: string
}

// ---------- one row

/// The switch of a whole item. While a change is on its way it shows where it goes, and a second click waits for it.
function ItemSwitch({ it, act, label }: { it: m.Item; act: Act; label?: string }) {
  const sw = m.switchable(it), on = m.itemOn(it), p = act.pending.get(it.key)
  if (!sw.length) return <span className="pl-no" />
  return <span className={cx('pl-sw', act.pending.has(it.key) && 'wait')} aria-busy={act.pending.has(it.key) || undefined} title="Off: Savrion starts agents without it. Outside Savrion nothing changes.">
    <Switch label={label ?? `${shownName(it.name)}${act.project ? ` in ${act.where}` : ''}`} on={typeof p === 'boolean' ? p : on} set={(to) => act.turn(it.key, sw, to)} />
  </span>
}
const Failed = ({ f, name }: { f?: { why: string; again: () => void }; name: string }) => f ? <p className="pl-err" role="alert"><Mark s="warn" /><span>{name} didn’t switch. {shownName(f.why)}</span><B k="gho" h={24} icon="retry" onClick={f.again}>Try again</B></p> : null

function Agents({ it }: { it: m.Item }) {
  return <span className="pl-ags">{m.agentsOf(it).map((a) => { const f = m.forAgent(it, a); return <span key={a} className={cx('pl-ag', !f.on && 'off')} title={`${m.nameOf(a)}: ${f.why}`}><AgentLogo a={a} z={15} /></span> })}</span>
}
function State({ it, act }: { it: m.Item; act: Act }) {
  const s = m.stateOf(it)
  if (waitingFor(it.key)) return <span className="pl-st"><Mark s="work" />Waiting for you</span>
  if (act.busy.has(it.key)) return <span className="pl-st"><Mark s="work" />Checking</span>
  return <span className={cx('pl-st', s.t === 'Off' && 'dim')} title={s.t}>{s.sign && <Mark s={s.sign} />}<span>{s.t}</span></span>
}

/// Up and down go from row to row, as in a list.
const arrows = (e: Key<HTMLElement>) => {
  const d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0, all = [...document.querySelectorAll<HTMLElement>('.pl-screen .pl-open')]
  if (e.key === 'Home' || e.key === 'End') { e.preventDefault(); all[e.key === 'Home' ? 0 : all.length - 1]?.focus(); return }
  if (!d) return
  e.preventDefault(); all[all.indexOf(e.currentTarget) + d]?.focus()
}
function Row({ it, act, i }: { it: m.Item; act: Act; i: number }) {
  const on = m.itemOn(it), src = m.shortSources(it).join(', '), about = it.about || m.apps(it.brings.join(', '))
  return <div className={cx('pl', !on && 'off')} role="listitem" data-plug={it.parts[0].id} data-key={it.key} style={{ '--i': Math.min(i, 14) } as CSSProperties}>
    {/* Named by what it shows, so a speech command with the visible words finds it (a11y.mjs). */}
    <button type="button" className="pl-open" onClick={() => act.open(it)} onContextMenu={(e) => act.menu(e, it)} onKeyDown={arrows}>
      <PlugIcon kind={it.kind} name={it.name} runs={m.runsOf(it)} bare />
      <span className="pl-n"><b title={shownName(it.name)}><Found t={shownName(it.name)} q={act.q} /></b><span className="hidden">{m.kindWord[it.kind][0]}.</span>{about && <>{' '}<small title={shownName(about)}><Found t={shownName(about)} q={act.q} /></small></>}</span>
      <span className="pl-src" title={m.sources(it).join(', ')}>{it.parts.some((p) => p.of.some((o) => o.from.is === 'plugin')) && <Icon n="package" z={13} />}<span>{src}</span></span>
      <Agents it={it} />
      <State it={it} act={act} />
      <Icon n="chevron-right" z={14} className="pl-go" />
    </button>
    <ItemSwitch it={it} act={act} />
    <Failed f={act.failed.get(it.key)} name={shownName(it.name)} />
  </div>
}

/// A connection of your Claude account is signed in on Anthropic's own page. Coming back to Savrion looks at it again.
let looked: (() => void) | null = null
const SignIn = ({ it, act, h, k }: { it: m.Item; act: Act; h?: number; k?: 'gho' }) => <B k={k} h={h} icon="external-link" title="Opens your connections on claude.ai in your browser" aria-label={`Sign in: ${shownName(it.name)}`} onClick={() => {
  shell()?.openUrl('https://claude.ai/customize/connectors')
  if (looked) removeEventListener('focus', looked)
  looked = () => { looked = null; act.check([it]) }
  addEventListener('focus', looked, { once: true })
}}>Sign in</B>
/// What to do in the browser, while it waits.
const Browser = ({ w }: { w: NonNullable<ReturnType<typeof waitingFor>> }) => <span role="status">{w.url ? <>Sign in at <b className="pl-host">{signHost(w.url)}</b> in your browser, and come back here</> : 'Your browser opens in a moment'}{w.of > 1 && `. ${w.at} of ${w.of}: for ${m.nameOf(w.agent)}`}</span>
const BrowserDo = ({ w }: { w: NonNullable<ReturnType<typeof waitingFor>> }) => <><B k="gho" h={28} icon="external-link" off={!w.url} onClick={openAgain}>Open again</B><B h={28} onClick={stopSign}>Stop</B></>
const SignBad = ({ it }: { it: m.Item }) => { const why = signBad(it.key); return why ? <p className="pl-err" role="alert"><Mark s="warn" /><span>{shownName(it.name)} isn’t connected. {shown(why)}</span></p> : null }

/// A connection that doesn't work or needs a sign-in, with the one step that helps. Also one that you sign in to now.
function Attention({ it, act }: { it: m.Item; act: Act }) {
  const w = waitingFor(it.key)
  if (w || m.issue(it) === 'sign_in' && m.toSign(it).length) {
    const word = w ? 'Waiting for your browser' : m.issueWord(it, 'sign_in'), help = m.signHelp[word]
    return <div className="pl-card sign" role="listitem" data-plug={it.parts[0].id} data-key={it.key}>
      <button type="button" className="pl-open" onClick={() => act.open(it)} onContextMenu={(e) => act.menu(e, it)} onKeyDown={arrows}>
        <PlugIcon kind={it.kind} name={it.name} runs={m.runsOf(it)} z={36} bare />
        <span className="pl-n"><b><span title={shownName(it.name)}><Found t={shownName(it.name)} q={act.q} /></span>{' '}<span className="pl-st"><Mark s={w ? 'work' : 'warn'} />{' '}{word}</span></b>{' '}<small>{w ? <Browser w={w} /> : help.t}</small></span>
      </button>
      <span className="pl-card-r">{w ? <BrowserDo w={w} /> : <><B k="pri" h={28} aria-label={`${help.do}: ${shownName(it.name)}`} onClick={() => act.sign(it)}>{help.do}</B><ItemSwitch it={it} act={act} /></>}</span>
      <SignBad it={it} /><Failed f={act.failed.get(it.key)} name={shownName(it.name)} />
    </div>
  }
  const is = m.issue(it)!, o = it.parts.flatMap(m.live).find((x) => x.seen?.state.is === is), s = o?.seen?.state
  const busy = act.busy.has(it.key)
  return <div className="pl-card" role="listitem" data-plug={it.parts[0].id} data-key={it.key}>
    <button type="button" className="pl-open" onClick={() => act.open(it)} onContextMenu={(e) => act.menu(e, it)} onKeyDown={arrows}>
      <PlugIcon kind={it.kind} name={it.name} runs={m.runsOf(it)} z={36} bare />
      <span className="pl-n"><b><span title={shownName(it.name)}><Found t={shownName(it.name)} q={act.q} /></span>{' '}<span className="pl-st">{busy ? <><Mark s="work" />{' '}Checking</> : <><Mark s={is === 'failed' ? 'fail' : 'warn'} />{' '}{m.words[is]}</>}</span></b>
        {' '}<small title={(s?.is === 'failed' ? shownName(m.whyNot(s.why, o?.runs)) : s?.is === 'sign_in' ? (o?.stuck ? 'With your account at Claude' : `Type ${shown(s.how)} in a terminal`) : '') + (o?.seen ? ` · ${seenAt(o.seen.at)}` : '')}>{s?.is === 'failed' ? shownName(m.whyNot(s.why, o?.runs)) : s?.is === 'sign_in' ? (o?.stuck ? 'With your account at Claude' : <>Type <code>{shown(s.how)}</code> in a terminal</>) : ''}{o?.seen && <> · {seenAt(o.seen.at)}</>}</small></span>
    </button>
    <span className="pl-card-r">
      {s?.is === 'sign_in' ? o?.stuck ? busy ? null : <SignIn it={it} act={act} h={28} /> : <B h={28} icon="copy" onClick={() => copy(s.how)}>Copy</B> : <B h={28} icon="refresh-cw" off={busy} onClick={() => act.check([it])}>{busy ? 'Checking' : 'Check again'}</B>}
      <ItemSwitch it={it} act={act} />
    </span>
    <Failed f={act.failed.get(it.key)} name={shownName(it.name)} />
  </div>
}

/// `services`: the apps with a key of your own. They come first.
function Group({ k, list, act, all, more, total, services, checks }: { k: PlugKind; list: m.Item[]; act: Act; all: boolean; more: () => void; total: number; services?: ReactNode[]; checks?: () => void }) {
  const sorted = [...list.filter((x) => !m.unused(x)), ...list.filter(m.unused)], few = all || act.q || sorted.length <= FEW + 2 ? sorted : sorted.slice(0, FEW)
  const servers = list.filter((x) => x.kind === 'server' && m.switchable(x).length && m.itemOn(x) && x.parts.some((p) => m.live(p).some((o) => o.from.is !== 'account')))
  const here = list.length + (services?.length ?? 0)
  return <section className="pl-g" aria-label={m.kindWord[k][1]}>
    <div className="pl-gh"><h2 title={notes[k]}>{m.kindWord[k][1]}<small>{total}{total > here && `, ${total - here} above`}</small></h2>
      {k === 'server' && (servers.length > 0 || checks) && <B k="gho" h={26} icon="refresh-cw" off={act.busy.size > 0} title="Starts each app for a moment, and tries your keys, to see if they work" onClick={() => { checks?.(); if (servers.length) act.check(servers) }}>{act.busy.size ? 'Checking' : 'Check all'}</B>}</div>
    <div role="list" aria-label={m.kindWord[k][1]}>{services}{few.map((it, i) => <Row key={it.key} it={it} act={act} i={i} />)}</div>
    {few.length < sorted.length && <B k="gho" h={28} className="pl-more" icon="chevron-right" onClick={more}>{sorted.length - few.length} more {m.kindWord[k][2]}</B>}
  </section>
}

// ---------- when there is nothing

const kindsTaught: [PlugKind, 'book-open' | 'plug' | 'package', string][] = [
  ['skill', 'book-open', 'Instructions an agent reads when they fit, like how your team writes release notes. Type / in a message to pick one.'],
  ['server', 'plug', 'Programs and websites that give an agent more tools: your database, your error tracker, a browser.'],
  ['plugin', 'package', 'Packs of skills and apps that belong together.'],
]
function Empty({ act }: { act: Act }) {
  return <div className="pl-empty">
    <div className="pl-orb" aria-hidden><Icon n="blocks" z={26} /></div>
    <h2>Give your agents more to work with</h2>
    <p>Claude Code and Codex have no skills, apps or plugins on this computer yet. Add one of these, or something from a link. Whatever they get shows up here, with a switch for each.</p>
    <div className="pl-teach">{kindsTaught.map(([k, icon, t]) => <div key={k}><span className="pl-ti"><Icon n={icon} z={18} /></span><b>{m.kindWord[k][1]}</b><p>{t}</p></div>)}</div>
    <B icon="link" onClick={() => act.add('')}>Add from a link or a folder</B>
  </div>
}
function NoneOfKind({ k, act }: { k: PlugKind; act: Act }) {
  return <div className="pl-none"><span className="pl-ti"><Icon n={k === 'skill' ? 'book-open' : k === 'server' ? 'plug' : 'package'} z={18} /></span><b>No {m.kindWord[k][1].toLowerCase()} yet</b>
    <p>{k === 'server' ? 'Add one from the list below or from a link, and choose which agents get it.' : k === 'plugin' ? 'Add one from the list below. What you add in Claude Code or Codex itself shows up here too.' : 'Add one from the list below, or from a link or a folder. One that you make yourself shows up here too.'}</p>
    <B icon="link" onClick={() => act.add('')}>Add from a link or a folder</B></div>
}
function NoHits({ q, tab, act, clear, everything }: { q: string; tab: Tab; act: Act; clear: () => void; everything: () => void }) {
  return <div className="pl-none" role="status"><span className="pl-ti"><Icon n="search" z={18} /></span><b>Nothing with “{q}”{tab !== 'all' && ` in ${m.kindWord[tab][1]}`}</b>
    <p>{m.skillLink(q) ? 'That looks like the link of a skill. You can add it.' : m.linkish(q) ? 'That looks like the link or command of an app (MCP server). You can add it.' : 'Look for another word, the name of an agent or where it comes from.'}</p>
    <span className="pl-acts">{m.linkish(q) || m.skillLink(q) ? <B k="pri" icon="link" onClick={() => act.add(q)}>Add it from a link</B> : <B icon="link" onClick={() => act.add('')}>Add from a link</B>}{tab !== 'all' && <B onClick={everything}>Search all of them</B>}<B k="gho" icon="x" onClick={clear}>Clear the search</B></span></div>
}

// ---------- the page of one

const FEW_TOOLS = 8

function Detail({ it, items, act, more }: { it: m.Item; items: m.Item[]; act: Act; more?: m.More }) {
  const ag = m.agentsOf(it), sw = m.switchable(it), runs = m.runsOf(it), names = m.namesOf(it), busy = act.busy.has(it.key), on = m.itemOn(it), name = shownName(it.name)
  const [allTools, setAllTools] = useState(false)
  const inner = it.kind === 'plugin' ? items.filter((x) => x.kind !== 'plugin' && x.parts.some((p) => p.of.some((o) => o.from.is === 'plugin' && o.from.name.toLowerCase() === it.name.toLowerCase()))) : []
  const from = it.parts.flatMap((p) => p.of).find((o) => o.from.is === 'plugin')?.from, parent = from?.is === 'plugin' ? items.find((x) => x.kind === 'plugin' && x.name.toLowerCase() === from.name.toLowerCase()) : undefined
  const is = m.issue(it), po = is ? it.parts.flatMap(m.live).find((o) => o.seen?.state.is === is) : undefined, problem = po?.seen ? { o: po, s: po.seen.state } : undefined
  const missing = (['claude', 'codex'] as AgentKind[]).filter((a) => !ag.includes(a))
  const why = [...new Set(it.parts.flatMap((p) => p.of.flatMap((o) => (o.stuck ? [o.stuck] : []))))], here = act.project && it.parts.some((p) => p.here !== null) && sw.length > 0
  const w = waitingFor(it.key), signs = !!w || is === 'sign_in' && m.toSign(it).length > 0, signWord = signs ? w ? 'Waiting for your browser' : m.issueWord(it, 'sign_in') : '', signed = m.signedIn(it)
  const waits = act.pending.has(it.key), p = act.pending.get(it.key), shownOn = typeof p === 'boolean' ? p : on
  const asks = m.asks(it), state = m.stateOf(it), online = runs.filter((r) => /^https?:/.test(r)), local = runs.filter((r) => !/^https?:/.test(r))
  const account = it.parts.some((x) => x.of.some((o) => o.from.is === 'account')), host = (r: string) => { try { return new URL(r).hostname } catch { return r } }
  const checkable = it.kind === 'server' && it.parts.some((x) => m.live(x).some((o) => o.from.is !== 'account'))
  const where = act.project ? ` in ${act.where}` : ''

  // The one thing to do here.
  const primary = asks === 'changed' && !m.ofProject(it) ? <B k="pri" icon="eye" aria-haspopup="dialog" onClick={() => act.skill({ is: 'changed', id: it.parts[0].id })}>Look at it</B>
    : asks && asks !== 'no' && act.project ? <B k="pri" icon="eye" aria-haspopup="dialog" onClick={act.look}>Look at it</B>
    : sw.length ? <B k={shownOn ? 'def' : 'pri'} off={waits} aria-label={`${shownOn ? 'Turn off' : 'Turn on'} ${name}${where}`} onClick={() => act.turn(it.key, sw, !shownOn)}>{waits ? (shownOn ? 'Turning on' : 'Turning off') : shownOn ? 'Turn off' : 'Turn on'}</B>
      : null
  const status = sw.length ? (shownOn ? (state.t.startsWith('Only in') ? state.t : 'On') : 'Off') + where : state.t

  // What it can do: by name when that is known, else what is in your list, else the count.
  const does: { name: string; about: string; kind: string; x?: m.Item }[] = it.kind === 'plugin'
    ? more?.does?.map((d) => ({ name: d.kind === 'command' ? `/${d.name}` : d.name, about: d.about, kind: m.doesWord[d.kind], x: inner.find((x) => x.name.toLowerCase() === d.name.toLowerCase()) }))
      ?? inner.map((x) => ({ name: shownName(x.name), about: shownName(x.about), kind: m.kindWord[x.kind][0], x }))
    : []
  const tools = more?.tools ?? [], shownTools = allTools || tools.length <= FEW_TOOLS + 2 ? tools : tools.slice(0, FEW_TOOLS)
  // What of a plugin runs as a program: its apps (MCP servers), and its hooks where Savrion lets them run.
  const n = (k: m.Does['kind']) => more?.does?.filter((d) => d.kind === k).length ?? it.brings.filter((b) => b.includes(k)).reduce((a, b) => a + (parseInt(b) || 1), 0)
  const progs = n('server') && `Its ${n('server') > 1 ? 'apps run' : 'app runs'} with your rights: your files, your programs and the internet.`, hooks = n('hook')
  const canDo = does.length > 0 || tools.length > 0 || it.kind === 'skill' || (it.kind === 'plugin' && it.brings.length > 0)

  const gone = m.removeHow(it)
  return <div className="pl-det" data-plug={it.parts[0].id} data-key={it.key}>
    <header className="pl-hero">
      <PlugIcon kind={it.kind} name={it.name} runs={runs} z={48} />
      <div className="pl-ht">
        <h2>{name}</h2>
        <p className="pl-meta">{[m.kindWord[it.kind][0], more?.maker && `by ${shownName(more.maker)}`, status].filter(Boolean).join(' · ')}</p>
        {it.about && <p className="pl-about">{shownName(m.apps(it.about))}</p>}
      </div>
      {primary && <span className="pl-do">{primary}</span>}
    </header>
    <Failed f={act.failed.get(it.key)} name={name} />
    {signs && <div className="pl-prob sign_in" role="note"><Mark s={w ? 'work' : 'warn'} /><span><b>{signWord}</b>{w ? <Browser w={w} /> : <span>{m.signHelp[signWord].t}.{m.toSign(it).length > 1 && ' Claude Code and Codex each have their own sign-in, so your browser opens twice.'}</span>}</span>
      {w ? <BrowserDo w={w} /> : <B k="pri" onClick={() => act.sign(it)}>{m.signHelp[signWord].do}</B>}</div>}
    <SignBad it={it} />
    {problem && !signs && <div className={cx('pl-prob', problem.s.is)} role="note"><Mark s={problem.s.is === 'failed' ? 'fail' : 'warn'} /><span><b>{m.seenWord(problem.o.seen!)}{ag.length > 1 ? ` in ${m.nameOf(problem.o.agent)}` : ''}</b><span>{problem.s.is === 'failed' ? shownName(m.whyNot(problem.s.why, problem.o.runs)) : problem.o.stuck ? 'It opens your connections on claude.ai. Come back here when you’re done.' : <>Type <code>{shown((problem.s as { how: string }).how)}</code> in a terminal, then press Check now.</>}</span></span>
      {problem.s.is === 'sign_in' && problem.o.stuck && <SignIn it={it} act={act} k="gho" />}{problem.s.is === 'sign_in' && !problem.o.stuck ? <B k="gho" icon="copy" onClick={() => copy((problem.s as { how: string }).how)}>Copy the command</B> : <B k="gho" icon="refresh-cw" off={busy} onClick={() => act.check([it])}>{busy ? 'Checking' : 'Check now'}</B>}</div>}

    {canDo && <Sec t="What it can do">
      {it.kind === 'skill' && <Ln t={<>Type <code>/{shownName(it.name)}</code> in a message</>} note="Agents also use it by themselves when it fits the task." />}
      {does.map((d) => <Ln key={d.name} t={d.name} note={d.about || undefined} open={d.x ? () => act.open(d.x!) : undefined}><span className="pl-v">{d.kind}</span></Ln>)}
      {!does.length && it.kind === 'plugin' && <Ln t={m.apps(it.brings.join(' and '))} note="Their names show here when they are in your list." />}
      {tools.length > 0 && <div className="pl-tools"><p>{tools.length} tools that agents can call</p><span>{shownTools.map((t) => <code key={t}>{shownName(t)}</code>)}{shownTools.length < tools.length && <B k="gho" h={24} onClick={() => setAllTools(true)}>{tools.length - shownTools.length} more</B>}</span></div>}
    </Sec>}

    <Sec t="Works in" act={checkable && !w && !(problem && !(problem.s.is === 'sign_in' && !problem.o.stuck)) ? <B k="gho" h={26} icon="refresh-cw" off={busy} onClick={() => act.check([it])}>{busy ? 'Checking' : 'Check now'}</B> : undefined}>
      {ag.map((a) => {
        const f = m.forAgent(it, a), own = it.parts.length > 1 && m.free(f.part).length > 0, key = `${it.key}>${a}`, pa = act.pending.get(key), o = f.o, seen = o.seen
        // Below the name only what the right side doesn't say already.
        const sub = [f.why === 'On' || f.why === 'Off' || f.why === 'Always on' || f.why === 'With its plugin' ? '' : f.why, w?.agent === a ? 'Waiting for your browser' : seen ? `${m.seenWord(seen)}, checked ${seenAt(seen.at)}` : it.kind === 'server' && f.on ? 'Not checked yet' : ''].filter(Boolean).join(' · ')
        return <div key={a} className="pl-agent"><AgentLogo a={a} z={20} /><span><b>{m.nameOf(a)}</b>{sub && <small>{seen && <Mark s={seen.state.is === 'works' ? 'ready' : seen.state.is === 'failed' ? 'fail' : 'warn'} z={12} />}{sub}</small>}</span>
          {own ? <span className={cx('pl-sw', act.pending.has(key) && 'wait')} aria-busy={act.pending.has(key) || undefined}><Switch label={`${name} in ${m.nameOf(a)}`} on={typeof pa === 'boolean' ? pa : m.isOn(f.part)} set={(to) => act.turn(key, [f.part], to)} /></span> : signed.some((x) => x.agent === a) ? <B k="gho" h={26} off={busy || !!w} aria-label={`Sign out in ${m.nameOf(a)}`} onClick={() => act.signOut(it, a)}>Sign out</B> : <span className="pl-v">{f.on ? (f.why === 'Always on' || f.why === 'With its plugin' ? f.why : 'On') : 'Off'}</span>}
          <Failed f={act.failed.get(key)} name={`${name} in ${m.nameOf(a)}`} /></div>
      })}
      {missing.map((a) => <div key={a} className="pl-agent none"><AgentLogo a={a} z={20} /><span><b>{m.nameOf(a)}</b><small>{it.kind === 'server' && runs.length ? 'Add it from a link to give it to both' : `Doesn’t have this ${m.kindWord[it.kind][0].replace(/^[A-Z](?![A-Z])/, (c) => c.toLowerCase())}`}</small></span><span className="pl-v">Not added</span></div>)}
      {ag.length > 1 && it.parts.length === 1 && sw.length > 0 && <p className="pl-note">One switch for both agents: Savrion can’t give it to one of them only yet.</p>}
      {why.map((w) => <p key={w} className="pl-note">{w}</p>)}
    </Sec>

    <Sec t="What it can reach">
      {local.length > 0 && <Ln t="Runs on this computer" note="With your rights: your files, your programs and the internet. Keep it only if you trust who made it." />}
      {online.map((r) => <Ln key={r} t={`Connects to ${host(r)}`} note="What an agent asks it goes to that website, and the answers come back into the chat." />)}
      {signed.length > 0 && <Ln t="Your sign-in" note={`Kept by ${m.both(signed.map((x) => x.agent))}. Savrion doesn’t have it.`} />}
      {account && <Ln t="Online, through your Claude account" note="What an agent asks it goes through Claude to that service." />}
      {it.kind === 'skill' && <Ln t="Only text that agents read" note="It goes to the model with your messages. Anything it tells an agent to run still follows your permissions." />}
      {/* Savrion starts Claude with its hooks off (claude.rs), and Codex only runs those of a plugin that were trusted there (codex.rs). */}
      {hooks > 0 && ag.includes('claude') && <Ln t={`Its ${hooks > 1 ? 'hooks don’t' : 'hook doesn’t'} run in Claude Code here`} note="Savrion starts Claude Code with hooks off, so that only you answer its questions." />}
      {hooks > 0 && ag.includes('codex') && <Ln t={`Codex runs its ${hooks > 1 ? 'hooks' : 'hook'} only after you trust ${hooks > 1 ? 'them' : 'it'} in Codex`} note="Then with your rights: your files, your programs and the internet." />}
      {it.kind === 'plugin' && (progs ? <Ln t="Runs programs on this computer" note={`${progs} ${hooks ? '' : 'The rest is text that goes to the model with your messages.'}`} />
        : <Ln t={hooks ? 'The rest is text that agents read' : 'Only text that agents read'} note="It goes to the model with your messages. Anything it tells an agent to run still follows your permissions." />)}
      {names.length > 0 && <Ln t={<>Reads {names.map((n, i) => <span key={n}>{i > 0 && ', '}<code>{shownName(n)}</code></span>)}</>} note="From this computer when it starts. Savrion keeps only the names." />}
      <Ln t="Permissions" note={it.kind === 'server' ? 'Whether agents ask you before they use its tools' : 'What agents may do without asking you'} open={() => go({ at: 'settings', page: 'allowed' })} />
    </Sec>

    <Sec t="Version and source">
      {it.kind === 'server' && <Ln t="Kind" kv><span className="pl-v">MCP server</span></Ln>}
      {(more?.version || more?.update) && <Ln t="Version" kv>{more.version && <span className="pl-v">{shownName(more.version)}</span>}{more.update && <B k="gho" h={26} icon="refresh-cw" onClick={more.update}>Update</B>}</Ln>}
      {more?.maker && <Ln t="Made by" kv><span className="pl-v">{shownName(more.maker)}</span></Ln>}
      {more?.licence && <Ln t="Licence" kv><span className="pl-v">{shownName(more.licence)}</span></Ln>}
      {more?.from && <Ln t="Comes from" kv open={more.page ? () => void shell()?.openUrl(more.page!) : undefined}><span className="pl-v">{shownName(more.from)}</span></Ln>}
      {parent ? <Ln t="Part of" kv open={() => act.open(parent)}><span className="pl-v">{shownName(parent.name)}</span></Ln>
        : <Ln t="Set up in" kv><span className="pl-v">{m.setUpIn(it).join(', ')}</span></Ln>}
      {sw.length > 0 && <Ln t="Counts in" kv note={here ? 'Other projects follow what you choose for everywhere.' : undefined}><span className="pl-v">{act.project ? (here ? `Only in ${act.where}` : `${act.where}, as everywhere`) : 'Every project'}</span>{here && <B k="gho" icon="undo-2" onClick={() => act.turn(it.key, sw, null)}>Same as everywhere</B>}</Ln>}
      {runs.map((r) => <div key={r} className="pl-ln kv pl-code"><span className="pl-lt"><b>{/^https?:/.test(r) ? 'Address' : 'Starts with'}</b><code>{shown(r)}</code></span><B k="gho" h={26} icon="copy" lab="Copy" onClick={() => copy(r)} /></div>)}
      {act.project && it.parts.some((x) => x.of.some((o) => o.brought)) && !(asks && asks !== 'no') && <Ln t="What this project brings" open={act.look} />}
    </Sec>

    <footer className="pl-end">
      {it.added ? <><B k="gho" icon="trash" off={busy} onClick={() => act.remove(it)}>{busy ? 'One moment' : 'Remove'}</B><small>Added in Savrion. {signed.length ? 'Its sign-in goes too. You can bring it back right after, and then you sign in again.' : 'You can undo it right after.'}</small></>
        : gone && <><small>{more?.yours && 'You changed it after adding it, so it’s yours and Savrion leaves it alone. '}{gone.t}</small>{gone.run && <span className="pl-run2"><code>{gone.run}</code><B k="gho" h={24} icon="copy" lab="Copy the command" onClick={() => copy(gone.run!)} /></span>}</>}
    </footer>
  </div>
}
/// Opened from Settings it stays there, also for the page of one of them.
const inSettings = (v = view()) => v.at === 'settings' && v.page === 'plugins'
const show = (item?: string) => { const to: View = inSettings() ? { at: 'settings', page: 'plugins' } : { at: 'plugins' }; go(item ? { ...to, item } : to) }
/// Back where you came from on this screen, else to the list.
const back = () => { const b = before(); if (b && (inSettings() ? inSettings(b) : b.at === 'plugins')) step(-1); else show() }

// ---------- adding one

const Keys = ({ plan }: { plan: PlugPlan }) => plan.names.length > 0 ? <div className="pl-keys"><p>It gets these from the environment variables of this computer. Savrion keeps only the names.</p>{plan.names.map((n) => <span key={n.name}><Mark s={n.there ? 'ready' : 'warn'} /><code>{shownName(n.name)}</code>{n.there ? 'is set' : `isn’t set yet. Set it ${onWindows() ? 'in Windows ' : ''}and start Savrion again`}</span>)}</div> : null
const dayOf = (at: string) => new Date(`${at}T12:00:00`).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' })

/// One from the catalogue: what an agent can do with it, who sees what and what comes next. The address is there to look at, and what
/// is added is what the engine showed.
function AddKnown({ k, close, act, added }: { k: m.Known; close: () => void; act: Act; added: (k: m.Known, name: string, to: AgentKind[]) => void }) {
  // Only an agent that is on this computer can sign in.
  const w = useWorld(), all = k.agents ?? ['claude', 'codex'], here = all.filter((a) => w.agents.some((x) => x.kind === a && x.found)), name = m.nameFor(k)
  const [to, setTo] = useState<AgentKind[]>(here.length ? here : all), [plan, setPlan] = useState<PlugPlan | null>(null), [bad, setBad] = useState(''), [wait, setWait] = useState(false), box = useRef<HTMLDivElement>(null)
  const look = () => { setBad(''); ask({ cmd: 'plugins.look', args: { text: k.add.text, name } }).then((r) => { if (r.is === 'plugin_plan') setPlan(r.plan) }, (p: Problem) => setBad(p.text)) }
  useEffect(() => { box.current?.focus(); look() }, [])
  const signs = k.signin === 'browser', online = plan?.online ?? /https?:\/\//.test(k.add.text), can = !!plan && to.length > 0 && !wait
  const add = async () => {
    if (!can) return
    setWait(true); setBad('')
    const ok = await act.page(() => ask({ cmd: 'plugins.add', args: { text: k.add.text, name, runs: plan.runs, agents: to, write: false, project: act.project } }), (p) => setBad(p.text))
    setWait(false); if (ok) { close(); added(k, name, to) }
  }
  const facts: { icon: IconName; t: string }[] = []
  if (k.by === 'community') facts.push({ icon: 'shield-alert', t: `Made by ${k.maker} and other volunteers. Its licence is ${k.licence}` })
  facts.push(online ? { icon: 'globe', t: k.sees ?? `${k.maker} gets what an agent asks there. The answers come into the chat, and so they go to the model` } : { icon: 'monitor', t: 'It runs on this computer with the same rights as you: your files, your programs and the internet' })
  if (k.changes !== undefined) facts.push(k.changes ? { icon: 'pencil', t: 'It can also change things. Your permissions decide whether an agent asks you first' } : { icon: 'eye', t: 'It only looks things up' })
  if (k.needs) facts.push({ icon: 'circle-dot', t: k.needs })
  return <Dialog label={`Add ${k.name}?`} className="pl-add" close={() => { if (!wait) close() }}>
    <div role="group" aria-label={`Add ${k.name}?`} tabIndex={-1} ref={box} className="pl-plan">
      <div className="pl-addh"><PlugIcon kind="server" name={k.name} z={36} plain bare /><h2>Add {k.name}?</h2></div>
      <p>{k.about}.</p>
      <ul className="pl-facts">{facts.map(({ icon, t }) => <li key={t}><Icon n={icon} z={16} /><span>{t}.</span></li>)}</ul>
      {plan && <Keys plan={plan} />}
      <div className="pl-l"><span>For</span><span className="pl-who">{all.length > 1 ? <Agents2 all={all} to={to} set={setTo} /> : <span className="pl-only"><AgentLogo a={all[0]} z={16} />{m.nameOf(all[0])}</span>}<small>{act.project ? `Only in ${act.where}` : 'In every project'}</small></span></div>
      {signs && to.length > 0 && <p>Next, your browser opens and you sign in at {k.name}{to.length > 1 ? ', once for Claude Code and once for Codex' : ''}. {m.both(to)} {to.length > 1 ? 'keep' : 'keeps'} that sign-in, and Savrion doesn’t get it.</p>}
      <div className="pl-from"><code>{shown(plan?.runs ?? k.add.text)}</code>{k.docs && k.checked && <small>Read on <button type="button" className="a" onClick={() => void shell()?.openUrl(k.docs!)}>{k.by === 'community' ? 'its page' : 'their own page'}</button> on {dayOf(k.checked)}</small>}</div>
      {bad && <p role="alert" className="bad"><Mark s="warn" />{shown(bad)}</p>}
      <div className="acts"><B k="gho" off={wait} onClick={close}>Cancel</B>{bad && !plan ? <B k="pri" onClick={look}>Try again</B> : <B k="pri" off={!can} onClick={() => void add()}>{wait ? 'Adding it' : signs ? 'Add and sign in' : 'Add'}</B>}</div>
    </div>
  </Dialog>
}

function Add({ first, close, act }: { first: string; close: () => void; act: Act }) {
  const [text, setText] = useState(first), [plan, setPlan] = useState<PlugPlan | null>(null), [name, setName] = useState(''), [bad, setBad] = useState(''), [wait, setWait] = useState(false)
  const [to, setTo] = useState<AgentKind[]>(['claude', 'codex']), [write, setWrite] = useState<'savrion' | 'agents'>('savrion'), area = useRef<HTMLTextAreaElement>(null), yes = useRef<HTMLDivElement>(null), asked = useRef(0)
  useEffect(() => { if (!plan) area.current?.focus() }, [!plan]); useEffect(() => { if (plan) yes.current?.focus() }, [!!plan])
  const look = async (named: string | null) => {
    if (m.skillLink(text)) return act.skill({ is: 'link', text: text.trim() })
    const mine = ++asked.current
    setBad('')
    try { const r = await ask({ cmd: 'plugins.look', args: { text, name: named } }); if (mine === asked.current && r.is === 'plugin_plan') { setPlan(r.plan); if (named === null) setName(r.plan.name) } } catch (p) { if (mine === asked.current) setBad((p as Problem).text) }
  }
  useEffect(() => { if (first.trim()) void look(null) }, [])
  const folder = async () => { const path = await shell()?.pickFolder(); if (path) act.skill({ is: 'folder', path }) }
  const blocked = write === 'agents' ? plan?.commands.filter((c) => to.includes(c.agent) && c.no) ?? [] : [], can = !!plan && plan.name === name && to.length > 0 && !blocked.length && !wait && !bad
  const add = async () => {
    if (!can) return
    setWait(true); setBad('')
    const ok = await act.page(() => ask({ cmd: 'plugins.add', args: { text, name, runs: plan.runs, agents: to, write: write === 'agents', project: act.project } }), (p) => setBad(p.text))
    setWait(false); if (ok) { say(`${shownName(name)} is added`); close() }
  }
  return <Dialog label={plan ? 'Add this app?' : 'Add from a link'} className="pl-add" close={() => { if (wait) return; if (plan && !first) setPlan(null); else close() }}>
    {!plan ? <form onSubmit={(e) => { e.preventDefault(); if (text.trim()) void look(null) }}>
      <div className="pl-addh"><span className="pl-ti"><Icon n="link" z={18} /></span><h2>Add from a link</h2></div>
      <label htmlFor="pl-text">The link of a skill, or the link or command of an app (MCP server)</label>
      <textarea id="pl-text" ref={area} rows={3} spellCheck={false} value={text} aria-invalid={!!bad} placeholder={'https://github.com/anthropics/skills\nhttps://mcp.example.com/mcp'} onChange={(e) => { setText(e.target.value); setBad('') }} onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); if (text.trim()) void look(null) } }} />
      <p>Paste it from its page. A line with <code>claude mcp add</code> or the settings in JSON work too. You see what it does first, and nothing runs yet.</p>
      {bad && <p role="alert" className="bad"><Mark s="warn" />{bad}</p>}
      <div className="acts"><B k="gho" icon="folder" onClick={() => void folder()}>A skill in a folder</B><span className="gap" /><B k="gho" onClick={close}>Cancel</B><B k="pri" off={!text.trim()} onClick={() => void look(null)}>Look at it</B></div>
    </form> : <div role="group" aria-label="Add this app?" tabIndex={-1} ref={yes} className="pl-plan">
      <div className="pl-addh"><PlugIcon kind="server" name={plan.name} runs={[plan.runs]} z={36} /><h2>{plan.online ? 'Connect your agents to this?' : 'Let your agents run this?'}</h2></div>
      <code className="pl-run">{shown(plan.runs)}</code>
      <p>From {shownName(plan.source)}. {plan.online ? 'What an agent asks it goes to that website, and its answers come back into the chat.' : 'It runs on this computer with the same rights as you: your files, your programs and the internet. Only add it if you trust who made it.'}</p>
      {plan.notes.map((n) => <p key={n}>{n}</p>)}
      <Keys plan={plan} />
      <label className="pl-l"><span>Name</span><input type="text" value={name} maxLength={60} autoComplete="off" spellCheck={false} onChange={(e) => { setName(e.target.value); void look(e.target.value) }} /></label>
      <div className="pl-l"><span>For</span><span className="pl-who"><Agents2 all={['claude', 'codex']} to={to} set={setTo} /><small>{act.project ? `Only in ${act.where}` : 'In every project'}</small></span></div>
      <div className="pl-l"><span>Keep it in</span><Seg label="Keep it in" value={write} of={[['savrion', 'Only when Savrion starts them'], ['agents', 'Also in Claude Code and Codex']]} set={setWrite} /></div>
      {write === 'agents' ? <div className="pl-keys"><p>Then it also works outside Savrion. {to.length > 1 ? 'These commands run' : 'This command runs'} when you say yes:</p>{plan.commands.filter((c) => to.includes(c.agent)).map((c) => <span key={c.agent} className="pl-cmd"><AgentLogo a={c.agent} z={16} /><span><code>{shown(c.command)}</code>{c.no && <span>{c.no}</span>}</span><B k="gho" h={26} icon="copy" lab={`Copy the command for ${m.nameOf(c.agent)}`} onClick={() => copy(c.command)} /></span>)}</div>
        : <p>The settings of Claude Code and Codex don’t change. It starts with the next message to an agent, or when you press Check now on its page.</p>}
      {bad && <p role="alert" className="bad"><Mark s="warn" />{bad}</p>}
      <div className="acts"><B k="gho" off={wait} onClick={() => (first ? close() : setPlan(null))}>{first ? 'Cancel' : 'Back'}</B><B k="pri" off={!can} onClick={() => void add()}>{wait ? 'Adding it' : 'Yes, add it'}</B></div>
    </div>}
  </Dialog>
}

// ---------- the screen

export function Plugins({ item }: { item?: string }) {
  const w = useWorld(), projects = [...w.projects.values()].sort((a, b) => b.used.localeCompare(a.used)), [at, setAt] = useState<Id | null>(mem.at), project = at && w.projects.has(at) ? at : null
  const [page, setPage] = useState<PlugPage | null>(mem.page), [bad, setBad] = useState<Problem | null>(null), [q, setQ] = useState(''), [tab, setTab] = useState<Tab>(mem.tab)
  const [scope, setScope] = useState(false), [adding, setAdding] = useState<string | null>(null), [known, setKnown] = useState<m.Known | null>(null), [busy, setBusy] = useState<ReadonlySet<string>>(new Set()), [look, setLook] = useState(false), [skill, setSkill] = useState<{ from: SkillFrom; o?: Offer } | null>(null), [adds, setAdds] = useState<ReadonlySet<string>>(new Set())
  const pend = useRef(new Map<string, boolean | null>()), [pending, setPending] = useState<ReadonlyMap<string, boolean | null>>(new Map()), [failed, setFailed] = useState<ReadonlyMap<string, { why: string; again: () => void }>>(new Map())
  const [menu, setMenu] = useState<{ x: number; y: number; it: m.Item } | null>(null), [offers, setOffers] = useState<Offer[]>([])
  const now = useRef(0), shownFor = useRef(project), box = useRef<HTMLDivElement>(null), find = useRef<HTMLInputElement>(null)
  shownFor.current = project; mem.at = at; mem.tab = tab
  useSignal(sSign)
  // The apps with a key of your own. They work in every project, so the choice of a project changes nothing about them.
  const services = own.useServices(), [key, setKey] = useState<{ of: ConnectService; again: boolean } | null>(null), one = item?.startsWith('service:') ? services.all?.list.find((c) => own.keyOf(c.service) === item) : undefined
  const [more, setMore] = useState<Record<string, m.More>>({})
  useEffect(() => { void readOffers().then(setOffers, () => {}); void demoMore?.().then(setMore) }, [])
  // A switch can move between Needs attention and its group after a change.
  const focused = useRef<string | undefined>(undefined)
  useLayoutEffect(() => {
    const id = focused.current
    focused.current = undefined
    if (id && document.activeElement === document.body) document.querySelector<HTMLElement>(`.pl-screen [data-key="${CSS.escape(id)}"] [role=switch]`)?.focus()
  }, [page])
  // Only the last answer counts, and only for the project you look at.
  const put = async (f: () => ReturnType<typeof ask>, wrong = (p: Problem) => say(p.text, { bad: true })) => {
    const mine = ++now.current, from = project
    try {
      const r = await f()
      if (mine === now.current && from === shownFor.current && r.is === 'plugins') {
        focused.current = document.querySelector<HTMLElement>('.pl-screen [data-key]:has([role=switch]:focus-visible)')?.dataset.key
        setPage(r.page); mem.page = r.page; setBad(null)
        return true
      }
      // A later question was asked meanwhile, and its answer may have been made before this change.
      return 'old' as const
    } catch (p) { wrong(p as Problem); return false }
  }
  const read = () => void put(() => ask({ cmd: 'plugins.read', args: { project } }), setBad)
  useEffect(() => { read() }, [project])
  // Changed in the agent itself or in a file, while you were away.
  useEffect(() => { const f = () => read(); addEventListener('focus', f); return () => removeEventListener('focus', f) }, [project])
  const items = useMemo(() => m.merge(page?.plugs ?? []), [page]), it = item ? items.find((x) => x.key === item) : undefined
  const where = project ? shownName(w.projects.get(project)!.name) : 'every project'
  const check = async (l: m.Item[]) => {
    const keys = l.map((x) => x.key), ids = l.flatMap((x) => x.parts.map((p) => p.id)); if (!ids.length) return
    setBusy((b) => new Set([...b, ...keys]))
    const r = await tell({ cmd: 'plugins.check', args: { ids, project } })
    setBusy((b) => new Set([...b].filter((x) => !keys.includes(x)))); if (r) read()
  }
  const turn = async (key: string, parts: Plug[], to: boolean | null) => {
    // A second click while the first is on its way does nothing: the switch already shows where it goes.
    if (pend.current.has(key) || !parts.length) return
    pend.current.set(key, to); setPending(new Map(pend.current))
    setFailed((f) => { const n = new Map(f); n.delete(key); return n })
    let why = '', old = false
    for (const p of parts) {
      const done = await put(() => ask({ cmd: 'plugins.switch', args: { id: p.id, project, on: to } }), (e) => { why = e.text })
      if (!done) { setFailed((f) => new Map(f).set(key, { why, again: () => void turn(key, parts, to) })); break }
      old ||= done === 'old'
    }
    pend.current.delete(key); setPending(new Map(pend.current))
    if (old) read()
  }
  const remove = async (x: m.Item) => {
    const id = x.parts.find((p) => p.added)?.id, name = shownName(x.name); if (!id) return
    if (waitingFor(x.key)) stopSign()
    setBusy((b) => new Set([...b, x.key]))
    const gone = await put(() => ask({ cmd: 'plugins.remove', args: { id, project } }))
    setBusy((b) => new Set([...b].filter((k) => k !== x.key)))
    // It can be gone although an agent kept its sign-in, which was just said.
    if (!gone) return read()
    { say(`${name} is removed`, { undo: () => void put(() => ask({ cmd: 'plugins.back', args: { id, project } })) }); if (item) back() }
  }
  const signTo = async (key: string, name: string, all: { id: Id; agent: AgentKind }[]) => {
    const ok = await connect(key, all, project, (p) => { if (project === shownFor.current) { ++now.current; setPage(p); mem.page = p } })
    if (ok) say(`${name} is connected`)
  }
  const sign = (x: m.Item) => signTo(x.key, shownName(x.name), m.toSign(x).map(({ id, agent }) => ({ id, agent })))
  // Straight on to the sign-in, which is what adding it was for.
  const added = (k: m.Known, name: string, to: AgentKind[]) => {
    setQ(''); setTab((t) => (t === 'all' ? t : 'server')); box.current?.scrollTo(0, 0)
    if (k.signin === 'browser') void signTo(`server:${name}`, k.name, to.map((agent) => ({ id: `server:${name}`, agent })))
    else say(`${k.name} is added`)
  }
  const signOut = async (x: m.Item, a: AgentKind) => {
    const id = m.signable(x).find((o) => o.agent === a)?.id; if (!id) return
    setBusy((b) => new Set([...b, x.key]))
    const ok = await put(() => ask({ cmd: 'plugins.signout', args: { id, agent: a, project } }))
    setBusy((b) => new Set([...b].filter((k) => k !== x.key)))
    if (ok) say(`${m.nameOf(a)} is signed out of ${shownName(x.name)}`)
  }
  const openKey = (to: string) => { if (!item) { mem.top = box.current?.scrollTop ?? 0; mem.from = to } show(to) }, open = (x: m.Item) => openKey(x.key)
  const act: Act = {
    project, where, busy, pending, failed, q: q.trim(), page: put, remove: (x) => withUndo(() => remove(x)), look: () => setLook(true), add: setAdding, known: setKnown, skill: (from, o) => { setAdding(null); setSkill({ from, o }) }, open,
    sign: (x) => void sign(x), signOut: (x, a) => void signOut(x, a),
    turn: (k, p, to) => void turn(k, p, to), check: (l) => void check(l),
    menu: (e, x) => { e.preventDefault(); const r = e.currentTarget.getBoundingClientRect(), key = !e.clientX && !e.clientY; setMenu({ x: key ? r.left + 40 : e.clientX, y: key ? r.bottom + 4 : e.clientY, it: x }) },
  }
  // What there is to add: ours first, as the engine tells them, then the files of the catalogue.
  const more2 = useMemo(() => [...fromReady(page?.ready ?? []), ...offers], [page?.ready, offers]), keys2 = useMemo(() => new Set(items.map((x) => x.key)), [items])
  const have = (o: Offer): Have => {
    if (o.kind === 'server') return keys2.has(`server:${m.nameFor(o as m.Known)}`) ? 'yours' : ''
    const mine = page?.skills?.find((s) => s.item === o.id), of = 'own' in o.add ? [o.add.own.claude, o.add.own.codex] : []
    return mine ? (mine.newer ? 'update' : 'yours') : of.some((p) => p && keys2.has(`plugin:${p.plugin.split('@')[0].toLowerCase()}`)) ? 'yours' : ''
  }
  const offer = async (o: Offer) => {
    if (o.kind === 'server') return setKnown(o as m.Known)
    if (!('ready' in o.add)) return setSkill({ from: { is: 'listed', id: o.id }, o })
    const id = o.add.ready, here = (['claude', 'codex'] as AgentKind[]).filter((a) => w.agents.some((x) => x.kind === a && x.found))
    setAdds((s) => new Set(s).add(o.id))
    await addReady(o, id, project, here.length ? here : ['claude', 'codex'], put)
    setAdds((s) => { const n = new Set(s); n.delete(o.id); return n })
  }
  /// What is known of one that was added here.
  const moreOf = (x: m.Item): m.More | undefined => {
    const s = page?.skills?.find((s) => x.parts.some((p) => p.id === s.id)); if (!s) return more[x.key]
    const from = s.newer ? offers.find((o) => o.id === s.item) ?? more2.find((o) => o.id === s.item) : undefined
    return { ...more[x.key], maker: s.maker ?? undefined, version: s.version ?? undefined, licence: s.licence ?? undefined, from: s.source === 'Savrion' ? undefined : s.source, page: /^https:\/\//.test(s.source) ? s.source : undefined, yours: s.changed, update: from && !s.changed ? () => void offer(from) : undefined }
  }
  // Back from one of them: where you were, on the row you opened.
  useLayoutEffect(() => {
    if (item || !page) return
    box.current?.scrollTo(0, mem.top)
    if (mem.from) document.querySelector<HTMLElement>(`.pl-screen [data-key="${CSS.escape(mem.from)}"] .pl-open`)?.focus({ preventScroll: true })
    mem.from = null
  }, [item, !!page])
  useLayoutEffect(() => { if (item) box.current?.scrollTo(0, 0) }, [item])
  useLayer(back, !!item)
  // "/" goes to the search, as on many sites, unless you are typing.
  const keys = (e: Key) => { if (e.key === '/' && !item && !(e.target as HTMLElement).matches('input,textarea')) { e.preventDefault(); find.current?.focus() } }

  const f = q.trim().toLowerCase(), hits = items.filter((x) => m.fits(x, f)), ofTab = (k: Tab) => hits.filter((x) => k === 'all' || x.kind === k)
  const mine = f || tab === 'all' || tab === 'server' ? services.all?.list.filter((c) => own.fits(c, f)) ?? [] : [], ofKind = (k: Tab) => ofTab(k).length + (k === 'all' || k === 'server' ? mine.length : 0), added2 = mine.filter((c) => c.since), bad2 = mine.filter(own.needs)
  const row = (c: (typeof mine)[number]) => <own.ServiceRow key={c.service} c={c} q={act.q} put={services.put} open={() => openKey(own.keyOf(c.service))} add={() => setKey({ of: c.service, again: false })} />
  const needs = (x: m.Item) => !!m.issue(x) || !!waitingFor(x.key), attention = ofTab(tab).filter(needs).sort((a, b) => +!!waitingFor(b.key) - +!!waitingFor(a.key) || +(m.issue(b) === 'failed') - +(m.issue(a) === 'failed')), rest = ofTab(tab).filter((x) => !needs(x))
  const menuItems = (x: m.Item): MenuItem[] => {
    const sw = m.switchable(x), on = m.itemOn(x), runs = m.runsOf(x)
    return [{ t: 'Open', icon: 'chevron-right', do: () => open(x) },
      ...(sw.length ? [{ t: on ? 'Turn off' : 'Turn on', r: project ? `in ${where}` : 'everywhere', icon: on ? 'pause' : 'play', do: () => act.turn(x.key, sw, !on) } as const] : []),
      ...(x.kind === 'server' && x.parts.some((p) => m.live(p).some((o) => o.from.is !== 'account')) ? [{ t: 'Check now', icon: 'refresh-cw', do: () => act.check([x]) } as const] : []),
      ...(m.toSign(x).length && !waitingFor(x.key) ? [{ t: 'Connect', icon: 'globe', do: () => act.sign(x) } as const] : []),
      ...(runs.length ? [{ t: 'Copy the command', icon: 'copy', do: () => copy(runs[0]) } as const] : []),
      { t: 'Copy the name', icon: 'copy', do: () => copy(x.name) },
      ...(x.added ? [null, { t: 'Remove', icon: 'trash', red: true, do: () => act.remove(x) } as const] : [])]
  }
  const scopeButton = <span className="drop down"><B k="gho" aria-label={`Where the switches count: ${project ? where : 'Everywhere'}`} aria-haspopup="menu" aria-expanded={scope} data-opens={scope ? 'on' : undefined} icon={project ? 'folder' : 'layers'} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setScope(!scope)}><span className="pl-w" title={where}>{project ? where : 'Everywhere'}</span></B>
    {scope && <Menu className="end" label="Where the switches count" close={() => setScope(false)} items={[{ t: 'Everywhere', sub: 'Every project that says nothing else', radio: true, on: !project, do: () => setAt(null) }, null, ...projects.map((p) => ({ t: shownName(p.name), radio: true, on: p.id === project, do: () => setAt(p.id) }))]} />}</span>
  const named = it ? shownName(it.name) : one ? own.nameOf(one.service) : '', title = item ? <nav className="pl-crumb" aria-label="Where you are"><button type="button" title="Plugins" onClick={back}>Plugins</button><Icon n="chevron-right" z={14} className="dim" /><h1 title={named}>{named}</h1></nav> : <h1 title="Plugins">Plugins</h1>

  let body: ReactNode
  const wait = <div className="pl-wait" role="status" aria-label="Reading what your agents have">{[0, 1, 2, 3, 4].map((i) => <i key={i} style={{ '--i': i } as CSSProperties} />)}</div>
  if (item?.startsWith('service:')) body = one ? <own.ServicePage key={item} c={one} all={services.all!} put={services.put} add={(again) => setKey({ of: one.service, again })} /> : services.err ? <div className="pl-none" role="alert"><b>This couldn’t be read</b><p>{services.err}</p><B icon="arrow-left" onClick={back}>All plugins</B></div> : wait
  else if (!page) body = bad ? <div className="pl-none" role="alert"><span className="pl-ti"><Icon n="triangle-alert" z={18} /></span><b>The list couldn’t be read</b><p>{bad.text}</p><B onClick={read}>Try again</B></div> : wait
  else if (item) body = it ? <Detail key={it.key} it={it} items={items} act={act} more={moreOf(it)} /> : <div className="pl-none"><span className="pl-ti"><Icon n="search" z={18} /></span><b>It’s not here anymore</b><p>It was removed, or renamed in Claude Code or Codex.</p><B icon="arrow-left" onClick={back}>All plugins</B></div>
  // One list, so it comes in one piece.
  else if (!services.all && !services.err) body = wait
  else {
    const changed = items.filter((x) => m.asks(x) === 'changed' && !m.ofProject(x)), hitsMore = !!f && search(more2.filter((o) => tab === 'all' || o.kind === tab), f).length > 0
    const counts = Object.fromEntries(tabs.map(([k]) => [k, ofKind(k)]))
    body = <>
      <div className="pl-top">
        <label className={cx('pl-find', q && 'full')}><Icon n="search" z={16} /><input ref={find} type="text" aria-label="Search plugins" placeholder="Search apps, skills and plugins" value={q} spellCheck={false} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape' && q) { e.stopPropagation(); setQ('') } else if (e.key === 'ArrowDown') { e.preventDefault(); document.querySelector<HTMLElement>('.pl-screen .pl-open')?.focus() } }} />{q ? <B k="gho" h={24} icon="x" lab="Clear the search" onClick={() => { setQ(''); find.current?.focus() }} /> : <kbd>/</kbd>}</label>
        <span className="pl-tabs" role="tablist" aria-label="Show" onKeyDown={roam}>{tabs.map(([k, t]) => <button key={k} type="button" role="tab" aria-selected={tab === k} tabIndex={tab === k ? 0 : -1} onClick={() => setTab(k)}>{t}{items.length + added2.length > 0 && <small>{counts[k]}</small>}</button>)}</span>
      </div>
      {project && items.length > 0 && !(f && !ofTab(tab).length) && <p className="pl-i">What you switch here counts only in {where}.</p>}
      {project && items.some((x) => m.ofProject(x) && m.asks(x) !== 'no') && <div className="pl-ask" role="note"><Mark s="ask" /><span>{where} brings its own skills or apps, and they wait for your yes.</span><B aria-haspopup="dialog" onClick={() => setLook(true)}>Look at them</B></div>}
      {changed.map((x) => <div key={x.key} className="pl-ask" role="note"><Mark s="warn" /><span>{shownName(x.name)} changed after you added it, so agents start without it.</span><B aria-haspopup="dialog" onClick={() => act.skill({ is: 'changed', id: x.parts[0].id })}>Look at it</B></div>)}
      {(page.trouble.length > 0 || services.err) && <div className="pl-bad" role="alert">{services.err && <p><Mark s="warn" /><span>The apps with a key of your own couldn’t be read. {services.err}</span></p>}{page.trouble.map((t) => <p key={t.file}><Mark s="warn" /><span>The settings file of {m.nameOf(t.agent)} has a problem. {t.why} <code>{shownName(t.file)}</code></span><B h={26} icon="copy" title="To open it in an editor" onClick={() => copy(t.file)}>Copy path</B></p>)}</div>}
      {!items.length && !added2.length && !page.trouble.length && !f && tab === 'all' && <Empty act={act} />}
      {f && !ofKind(tab) ? !hitsMore && <NoHits q={q.trim()} tab={tab} act={act} clear={() => { setQ(''); find.current?.focus() }} everything={() => setTab('all')} />
          : <div key={`${tab} ${project}`} className="pl-list">
            {attention.length + bad2.length > 0 && <section className="pl-g" aria-label="Needs attention"><div className="pl-gh"><h2 title="Open one to see what went wrong or how to sign in">Needs attention<small>{attention.length + bad2.length}</small></h2></div><div className="pl-cards" role="list">{bad2.map(row)}{attention.map((x) => <Attention key={x.key} it={x} act={act} />)}</div></section>}
            {(tab === 'all' ? (['server', 'plugin', 'skill'] as PlugKind[]) : [tab]).map((k) => { const l = rest.filter((x) => x.kind === k), s = k === 'server' ? mine.filter((c) => !own.needs(c)) : []; return l.length + s.length ? <Group key={k} k={k} list={l} total={ofKind(k)} services={s.map(row)} checks={k === 'server' && added2.length ? () => void own.checkAll(services.all!, services.put) : undefined} act={act} all={tab !== 'all'} more={() => { setTab(k); box.current?.scrollTo(0, 0) }} /> : tab === k && !attention.length && !bad2.length && !f ? <NoneOfKind key={k} k={k} act={act} /> : null })}
          </div>}
      <FindMore list={more2} q={q.trim()} tab={tab} have={have} busy={adds} add={(o) => void offer(o)} />
    </>
  }
  return <>
    <TitleBar right={<>{scopeButton}{!item && <B icon="link" className="pl-addb" aria-label="Add from a link" onClick={() => setAdding('')}><span>Add from a link</span></B>}</>}>{title}</TitleBar>
    <div className="body"><div ref={box} className={cx('pl-screen', item && 'one')} tabIndex={-1} onKeyDown={keys}><div className="pl-in">{body}</div></div></div>
    {menu && <Menu className="at" style={{ left: menu.x, top: menu.y }} label={shownName(menu.it.name)} head={<div className="menu-h">{shownName(menu.it.name)}</div>} items={menuItems(menu.it)} close={() => setMenu(null)} />}
    {key && <own.AddService of={key.of} again={key.again} place={services.all!.place} put={services.put} close={() => { setKey(null); if (!key.again && !item && own.isAdded(key.of)) openKey(own.keyOf(key.of)) }} />}
    {adding !== null && <Add first={adding} close={() => setAdding(null)} act={act} />}
    {known && <AddKnown key={known.name} k={known} close={() => setKnown(null)} act={act} added={added} />}
    {skill && <AddSkill key={JSON.stringify(skill.from)} from={skill.from} offer={skill.o} project={project} where={where} put={put} close={() => setSkill(null)} added={() => { setQ(''); read() }} />}
    {look && project && <BroughtWindow project={project} all close={(done) => { setLook(false); if (done) read() }} />}
  </>
}
