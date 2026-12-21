import './firstrun.css'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { tell, useOnce } from './ask'
import { Pic, type Picture } from './colour'
import { putText } from './composer'
import { examplesFor, factsOf, optional, fullName, getIt, lineOf, modelsOf, online, shownAgents, type Stand, standOf, standWords } from './firstrun-facts'
import { AgentLogo, B, cx, Dialog, Icon } from './kit/kit'
import type { IconName } from './kit/icons'
import { copy } from './md'
import { SignB, SignHow, SignMore } from './signs'
import { accountName, asAccount, type Seen } from './accounts'
import { agentName, ask, shell, useWorld } from './store'
import type { AgentInfo, AgentKind } from './types'
import { act, move, say, speak } from './ui'

/// The first start: every agent with where it stands and the one thing it needs, examples for a first message, and
/// what each agent asks of you. Only loaded while Savrion is new to you.

/// With another account than the usual one, its name too: "Claude Code, Work".
const nameOf = (a: Seen) => fullName(a.kind, agentName(a.kind)) + (a.account ? `, ${accountName(a.kind, a.account)}` : '')
/// In the line of logos, after the name.
const brief: Record<Stand, string> = { ready: '', signin: 'not signed in', install: 'not installed', silent: 'not answering', trouble: 'not working', off: 'off' }

/// Online, and told again when Windows says it changed.
export function useOnline() {
  const [on, setOn] = useState(online)
  useEffect(() => { const f = () => setOn(online()); addEventListener('online', f); addEventListener('offline', f); return () => { removeEventListener('online', f); removeEventListener('offline', f) } }, [])
  return on
}

/// Little room, counted in the app's own units so that larger text counts too: 1 below 640, 2 below 520. The first start then puts
/// the box and what it means first, and the agents after them.
/// How many pixels one of the app's units is now, measured, so a minimum font size can't fool it.
function remPx() { const i = document.createElement('i'); i.style.cssText = 'position:absolute;visibility:hidden;width:100rem'; document.body.append(i); const w = i.getBoundingClientRect().width; i.remove(); return w / 100 || 1 }
function useTight(el: React.RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    const box = el.current?.closest<HTMLElement>('.start-in'), f = () => { const h = innerHeight / remPx(); if (!box) return; if (h < 640) box.dataset.tight = h < 520 ? '2' : '1'; else delete box.dataset.tight }
    f(); addEventListener('resize', f); return () => { removeEventListener('resize', f); if (box) delete box.dataset.tight }
  }, [])
}

/// Coming back from an installer or a terminal is enough to look again. Not more often than that: a check starts the agents.
function useBack(on: boolean) {
  useEffect(() => {
    if (!on) return
    let last = 0
    const f = () => { if (Date.now() - last > 10_000) { last = Date.now(); ask({ cmd: 'agents.check', args: {} }).catch(() => {}) } }
    addEventListener('focus', f); return () => removeEventListener('focus', f)
  }, [on])
}

/// The one thing to do, on the right of an agent. `small`: in the line of logos, quiet.
function Fix({ a, s, main, small, signNow }: { a: AgentInfo; s: Stand; main: boolean; small?: boolean; signNow?: (k: AgentKind) => void }) {
  const [busy, once] = useOnce(), get = getIt[a.kind], h = small ? 26 : 30, k = small ? 'gho' : 'def'
  // In the line of logos: starts the sign-in, and the agent becomes a row with the page and the code field.
  if (s === 'signin') return small && signNow ? <B k="gho" h={h} onClick={() => signNow(a.kind)}>Sign in</B> : <SignB a={a} h={h} />
  if (s === 'install' && get?.page) return <B k={main ? 'pri' : k} h={h} icon="external-link" title={`Open the guide for ${nameOf(a)} in your browser`} onClick={() => shell()?.openUrl(get.page!)}>{get.label}</B>
  if (s === 'install' && get?.command) return <B k={k} h={h} icon="copy" title={get.command} onClick={() => { copy(get.command!); say('Copied. Paste it in a terminal, then come back here') }}>{get.label}</B>
  if (s === 'off') return <B k={k} h={h} off={busy} onClick={() => once(() => tell({ cmd: 'agent.switch', args: { agent: a.kind, on: true } }))}>{busy ? 'Turning on' : 'Turn on'}</B>
  if (s === 'silent' || s === 'trouble') return <B k={k} h={h} icon="refresh-cw" off={busy} onClick={() => once(() => tell({ cmd: 'agents.check', args: {} }))}>{busy ? 'Checking' : 'Check again'}</B>
  return null
}

function Row({ a, i, main, pressed }: { a: AgentInfo; i: number; main: boolean; pressed: number }) {
  const s = standOf(a), el = useRef<HTMLDivElement>(null), name = nameOf(a)
  // Sent while this one can't take it: the row says so, and comes into view.
  const stays = pressed > 0 && s !== 'ready' ? s === 'signin' ? `Sign in to ${agentName(a.kind)} first. Your message stays here` : s === 'off' ? `Turn ${name} on first. Your message stays here` : `${name} ${s === 'install' ? 'isn’t installed' : 'doesn’t answer'} yet. Your message stays here` : null
  useEffect(() => { if (!stays) return; speak(stays); el.current?.scrollIntoView({ block: 'nearest' }); move(el.current, [{}, { transform: 'scale(1.012)' }, {}], 520) }, [pressed])
  const how = s === 'signin' ? <SignHow a={a} /> : lineOf(a, s)
  return <div ref={el} className={cx('fr-a fr-r', stays && 'pressed')} data-stand={s} data-agent={a.kind} style={{ animationDelay: `${i * 50}ms` }}>
    <span className="fr-l"><AgentLogo a={a.kind} z={20} /><i className="fr-dot" aria-hidden /></span>
    <span className="fr-t"><b>{stays ?? <>{name} <span>{standWords[s]}</span></>}</b><small>{how}</small></span>
    <span className="fr-x"><Fix a={a} s={s} main={main} /></span>
    {s === 'signin' && <SignMore a={a} />}
  </div>
}

/// Ready, or optional: one small piece of a single line. What it has and who pays is in its title and in What each needs.
function Chip({ a, i, lit, signNow }: { a: AgentInfo; i: number; lit: boolean; signNow: (k: AgentKind) => void }) {
  const s = standOf(a), name = nameOf(a), opt = s !== 'ready'
  return <span className={cx('fr-a fr-c', opt && 'opt', lit && 'now')} data-stand={s} data-agent={a.kind} title={`${name} ${standWords[s]}. ${lineOf(a, s)}`} style={{ animationDelay: `${i * 50}ms` }}>
    <span className="fr-l"><AgentLogo a={a.kind} z={15} /><i className="fr-dot" aria-hidden /></span>
    <b>{name}</b>{opt && <><small>{optional(a, s) && s === 'install' ? 'optional' : brief[s]}</small><Fix a={a} s={s} main={false} small signNow={signNow} /></>}
  </span>
}

/// Above the box at the first start. `chosen`: the agent of the box, `pressed` goes up when you send while it can't go.
/// Only what needs you gets a row. What is ready, and what is optional, stands in one quiet line of logos.
/// `account`: the account chosen in the box. The agent of the box stands as that account does, so a signed-out second account
/// gets its row and its sign-in, not "is ready" from the usual one.
export function AgentsAtStart({ chosen, account, pressed }: { chosen: AgentKind; account: string; pressed: number }) {
  const w = useWorld(), list: Seen[] = shownAgents(w.all).map((a) => (a.kind === chosen && account ? asAccount(a, account) : a)), on = useOnline(), [compare, setCompare] = useState(false)
  const stands = list.map(standOf), ready = stands.filter((s) => s === 'ready').length
  // Look again on coming back only while one that isn't optional still needs you: a check starts the agents.
  useBack(list.some((a, i) => stands[i] !== 'ready' && !optional(a, stands[i])))
  const me = useRef<HTMLElement>(null); useTight(me)
  // A row: what you need to begin. With nothing ready, every agent that isn't optional. Once one is ready, only the agent of
  // the box, and one you started to sign in to. The rest waits quietly in the line.
  const [open, setOpen] = useState<AgentKind[]>([])
  const row = (a: AgentInfo, s: Stand) => s !== 'ready' && (a.kind === chosen || open.includes(a.kind) || (!ready && !optional(a, s)))
  const rows = list.filter((a, i) => row(a, stands[i])), line = list.filter((a, i) => !row(a, stands[i])).sort((x, y) => +(standOf(y) === 'ready') - +(standOf(x) === 'ready'))
  const signNow = (k: AgentKind) => { setOpen((o) => [...o, k]); void import('./signin').then((m) => m.signIn(k)) }
  // With nothing ready, the agent of the box is the one to fix first.
  const first = ready ? null : (rows.find((a) => a.kind === chosen) ?? rows[0])?.kind
  // Ready after something you did: a short purple light, so you see that it worked.
  const was = useRef(new Map<string, Stand>()), [lit, setLit] = useState<string[]>([])
  useEffect(() => {
    const now = list.filter((a, i) => { const p = was.current.get(a.kind); return p !== undefined && p !== 'ready' && stands[i] === 'ready' }).map((a) => a.kind)
    list.forEach((a, i) => was.current.set(a.kind, stands[i]))
    if (!now.length) return
    for (const k of now) speak(`${fullName(k)} is ready`)
    setLit(now); setTimeout(() => setLit([]), 1800)
  }, [stands.join()])
  const said = !list.length ? 'Looking for agents' : !ready ? 'No agent is ready yet' : ready === 1 ? `${nameOf(list[stands.indexOf('ready')])} is ready` : `${ready} agents are ready`
  const needs = <B k="gho" h={28} icon="layers" aria-haspopup="dialog" title="What each agent needs: install, sign-in, models and who pays" onClick={() => setCompare(true)}><span>What each needs</span></B>
  // With nothing in the line, What each needs goes up next to the heading, so no line stands empty.
  const strip = line.some((a) => standOf(a) !== 'ready') && <div className="fr-s">
    {ready > 0 && <small className="fr-k">Ready</small>}
    {line.map((a, i) => <Chip key={a.kind} a={a} i={i} lit={lit.includes(a.kind)} signNow={signNow} />)}
    {needs}
  </div>
  return <section ref={me} className="fr" aria-label={`Your agents. ${said}`} data-ready={ready} data-rows={rows.length}>
    {!ready && list.length > 0 && <div className="fr-h"><h2>Get one agent ready to begin</h2><span>Each signs in and pays with its own account.</span>{!line.length && needs}</div>}
    {!on && <div className="fr-off" role="status"><Pic n="offline" z={20} /><span><b>You’re offline</b><small>Claude Code and Codex need the internet to answer. You can write your first message now and send it when you’re back.</small></span></div>}
    {ready > 0 && strip}
    {rows.length > 0 && <div className="fr-l2">{rows.map((a, i) => <Row key={a.kind} a={a} i={i} main={a.kind === first} pressed={a.kind === chosen ? pressed : 0} />)}</div>}
    {!ready && strip}
    {compare && <Compare close={() => setCompare(false)} />}
  </section>
}

/// Ideas for a first message, under the box. Hidden while you type.
/// The suggestions are quiet rows, like the sidebar's: line icons in the colour of the text.
const plain: Partial<Record<Picture, IconName>> = { note: 'book-open', bug: 'search', checks: 'list-checks', globe: 'globe', chat: 'message-square', code: 'file-code' }
export function Examples({ project }: { project: string | null }) {
  const [empty, setEmpty] = useState(true), list = examplesFor(project)
  useEffect(() => {
    const box = () => document.querySelector<HTMLTextAreaElement>('.start .box textarea')
    const f = () => setEmpty(!box()?.value.trim())
    f(); const t = setTimeout(f, 200)
    document.addEventListener('input', f, true); return () => { clearTimeout(t); document.removeEventListener('input', f, true) }
  }, [])
  if (!empty) return null
  return <div className="fr-ex" role="group" aria-label="Examples for a first message">
    {list.map((x) => <button key={x.text} type="button" title="Put this in the box" onClick={() => { if (putText.f) { putText.f(x.text, []); setEmpty(false) } act.focus?.() }}><Icon n={plain[x.pic] ?? 'square-pen'} z={16} /><span>{x.text}</span></button>)}
  </div>
}

const rows: [keyof NonNullable<ReturnType<typeof factsOf>>, string, Picture][] = [['install', 'Install', 'terminal'], ['signin', 'Sign in with', 'key'], ['models', 'Models', 'spark'], ['pays', 'Paid through', 'wallet'], ['offline', 'Without internet', 'offline']]
/// What each agent asks of you, side by side. From the first start and from Settings, Agents.
export function Compare({ close }: { close: () => void }) {
  const list = shownAgents(useWorld().all).filter((a) => factsOf(a))
  return <Dialog label="What each agent needs" close={close} className="cmp-d">
    <h2>What each agent needs</h2>
    <p className="cmp-p">Savrion starts the agents that are on this computer. You sign in to each one with its own account, and what it uses counts there.</p>
    <div className="cmp-w"><div className="cmp" style={{ '--n': list.length } as React.CSSProperties}>
      <span className="cmp-c" aria-hidden />
      {list.map((a) => { const s = standOf(a); return <span key={a.kind} className="cmp-a" data-stand={s}><span className="fr-l"><AgentLogo a={a.kind} z={18} /><i className="fr-dot" aria-hidden /></span><b>{nameOf(a)}</b><small>{standWords[s].replace(/^is /, '')}</small></span> })}
      {rows.map(([k, t, pic]) => <div key={k} className="cmp-r" role="group" aria-label={t}><span className="cmp-c"><Pic n={pic} z={16} />{t}</span>
        {list.map((a) => <span key={a.kind} className="cmp-v"><i>{nameOf(a)}</i>{k === 'models' && a.models.length ? modelsOf(a) : factsOf(a)![k]}</span>)}</div>)}
    </div></div>
    <div className="acts"><B h={34} k="pri" data-first onClick={close}>Close</B></div>
  </Dialog>
}

/// For Settings, Agents.
export function CompareButton() {
  const [open, setOpen] = useState(false)
  return <><B icon="layers" aria-haspopup="dialog" onClick={() => setOpen(true)}>What each needs</B>{open && <Compare close={() => setOpen(false)} />}</>
}
