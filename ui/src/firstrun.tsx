import './firstrun.css'
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import { createPortal } from 'react-dom'
import { tell, useOnce } from './ask'
import type { Picture } from './colour'
import { looking, putText } from './composer'
import { examplesFor, factsOf, fullName, getIt, lineOf, modelsOf, online, outdated, shownAgents, type Stand, standOf, wordOf } from './firstrun-facts'
import { inUse } from './curated'
import { AgentLogo, B, cx, Dialog, Icon, Mark } from './kit/kit'
import type { IconName } from './kit/icons'
import { onBack } from './comeback'
import { copy } from './md'
import { SignB, SignHow, SignMore, useSigning } from './signin'
import { accountName, asAccount, eachAccount, type Seen } from './accounts'
import { onWindows } from './startup-label'
import { agentName, ask, shell, useWorld } from './store'
import type { AgentKind, Id } from './types'
import { onRight } from './theme'
import { act, narrow, say, speak, useUi } from './ui'

/// The first start: one line for the agent of the box when it needs you, the other agents one step away, examples for a
/// first message, and what each agent asks of you. Only loaded while Savrion is new to you.

/// With another account than the usual one, its name too: "Claude Code, Work".
const nameOf = (a: Seen) => fullName(a.kind, agentName(a.kind)) + (a.account ? `, ${accountName(a.kind, a.account)}` : '')

/// The engine keeps a message that is sent without internet.
export const WAITS = 'What you send now waits, and goes by itself when you’re back.'
/// Online, and told again when Windows says it changed. React looks once more after it began to listen, so news that comes
/// while a screen opens isn't missed.
const hear = (f: () => void) => { addEventListener('online', f); addEventListener('offline', f); return () => { removeEventListener('online', f); removeEventListener('offline', f) } }
export const useOnline = () => useSyncExternalStore(hear, online)

/// Coming back from an installer or a terminal is enough to look again.
/// How often it looked, so that a line can say that nothing changed.
function useBack(on: boolean) {
  const [looked, setLooked] = useState(0)
  useEffect(() => {
    if (!on) return setLooked(0)
    return onBack(() => { ask({ cmd: 'agents.check', args: {} }).then(() => setLooked((n) => n + 1), () => {}) })
  }, [on])
  return looked
}

/// The one thing to do, on the right of an agent. `main`: in the line above the box. `small`: in Other agents, quiet.
function Fix({ a, s, main, small, signNow, went }: { a: Seen; s: Stand; main: boolean; small?: boolean; signNow?: (a: Seen) => void; went?: () => void }) {
  const [busy, once] = useOnce(), get = getIt[a.kind], h = small ? 26 : 30, k = small ? 'gho' : 'def'
  // In Other agents: starts the sign-in there, and the row gets the page and the code field.
  if (s === 'signin') return small && signNow ? <B k="gho" h={h} onClick={() => signNow(a)}>Sign in</B> : <SignB a={a} h={h} quiet={main} />
  if (s === 'install' && get?.page) return <B k={main ? 'pri' : k} h={h} icon="external-link" title={`Open the guide for ${nameOf(a)} in your browser`} onClick={() => { shell()?.openUrl(get.page!); went?.() }}>{get.label}</B>
  if (s === 'install' && get?.command) return <B k={k} h={h} icon="copy" title={get.command} onClick={() => { copy(get.command!); say(`Copied. Paste it in ${onWindows() ? 'Command Prompt' : 'a terminal'}, then come back here`) }}>{get.label}</B>
  if (s === 'off') return <B k={k} h={h} off={busy} onClick={() => once(() => tell({ cmd: 'agent.switch', args: { agent: a.kind, on: true } }))}>{busy ? 'Turning on' : 'Turn on'}</B>
  if (s === 'silent' || s === 'trouble') return <B k={k} h={h} icon="refresh-cw" off={busy} onClick={() => once(() => tell({ cmd: 'agents.check', args: {} }))}>{busy ? 'Checking' : 'Check again'}</B>
  return null
}

const NOT_YET = 'It wasn’t found yet. Finish the install, then come back here.'
/// The one line at the first start: the agent of the box, what it needs, and one button. Ready: nothing, unless it just became
/// ready. Every other agent is one quiet step away, behind Other agents. `waiting`: your first message is in the chat above
/// and goes by itself once the agent is ready.
/// `account`: the account chosen in the box. The agent of the box stands as that account does, so a signed-out second account
/// gets its sign-in, not "is ready" from the usual one.
export function AgentsAtStart({ chosen, account, waiting, use }: { chosen: AgentKind; account: string; waiting?: boolean; use?: (k: AgentKind) => void }) {
  const w = useWorld(), list: Seen[] = shownAgents(w.all, (a) => inUse(a) || (!!waiting && a.kind === chosen)).map((a) => (a.kind === chosen && account ? asAccount(a, account) : a)), on = useOnline()
  const stands = list.map(standOf), ready = stands.filter((s) => s === 'ready').length
  // The agent of the box. Missing from the list, the first one that isn't optional stands in for it.
  // Not while the engine still looks for it: then no other one is offered.
  const finding = !!w.all.length && looking(chosen, w.all)
  const i = Math.max(0, list.findIndex((a) => a.kind === chosen)), a = finding ? undefined : list[i] as Seen | undefined, s = stands[i]
  // Look again on coming back only while the agent of the box needs you: a check starts the agents.
  const looked = useBack(!!a && s !== 'ready')
  // Ready after something you did: said once, and the line says it for a moment, so you see that it worked.
  const was = useRef<Stand | undefined>(undefined), [lit, setLit] = useState(false)
  useEffect(() => {
    const p = was.current; was.current = finding ? undefined : s
    if (!a || p === undefined || p === 'ready' || s !== 'ready') return
    speak(`${nameOf(a)} is ready`); setLit(true); const t = setTimeout(() => setLit(false), 4000); return () => clearTimeout(t)
  }, [s, a?.kind, finding])
  const me = useRef<HTMLElement>(null), signing = useSigning(a ?? ({ kind: chosen } as Seen))
  // Sent before it was ready: the button gets the keyboard, so Enter goes on with it.
  useEffect(() => { if (waiting) me.current?.querySelector<HTMLElement>('.fr-x .b:not(.fr-o)')?.focus({ focusVisible: false } as FocusOptions) }, [waiting])
  const said = !list.length || finding ? 'Looking for agents' : !ready ? 'No agent is ready yet' : ready === 1 ? `${nameOf(list[stands.indexOf('ready')])} is ready` : `${ready} agents are ready`
  const show = !!a && (s !== 'ready' || lit)
  if (!on) return <section ref={me} className="fr" aria-label={`Your agents. ${said}`} data-ready={ready}>
    <div className="fr-a fr-off" role="status"><span className="fr-l"><Icon n="globe" z={18} /></span><span className="fr-t"><b>You’re offline</b><small>{waiting ? 'Your message goes once you’re back online and the agent is ready.' : WAITS}</small></span>{s !== 'ready' && <span className="fr-x"><OtherAgents chosen={a?.kind ?? chosen} use={use} /></span>}</div>
  </section>
  if (finding && waiting) return <section ref={me} className="fr" aria-label={`Your agents. ${said}`} data-ready={ready}>
    <div className="fr-a" role="status"><span className="fr-l"><AgentLogo a={chosen} z={20} /></span><span className="fr-t"><b>Your message goes once {fullName(chosen, agentName(chosen))} is found</b><small>Savrion is still looking for it on this computer.</small></span><span className="fr-x"><OtherAgents chosen={chosen} use={use} /></span></div>
  </section>
  if (!show) return <section ref={me} className="fr" aria-label={`Your agents. ${said}`} data-ready={ready} hidden />
  const name = nameOf(a)
  const head = s === 'ready' ? `${name} is ready` : waiting ? `Your message goes once ${s === 'signin' ? 'you’re signed in' : s === 'install' ? `${name} is ${outdated(a) ? 'updated' : 'installed'}` : s === 'off' ? `${name} is on` : `${name} answers`}`
    : s === 'signin' ? (signing ? `Signing in to ${name}` : `${name} isn’t signed in yet`) : s === 'install' ? `${name} ${wordOf(a, s)}` : s === 'off' ? `${name} is off` : `${name} doesn’t answer yet`
  const how = s === 'ready' ? null : s === 'signin' ? <SignHow a={a} short /> : s === 'install' && looked && !outdated(a) ? NOT_YET : lineOf(a, s)
  return <section ref={me} className="fr" aria-label={`Your agents. ${said}`} data-ready={ready}>
    <div className={cx('fr-a', lit && 'now')} data-stand={s} data-agent={a.kind}>
      <span className="fr-l"><AgentLogo a={a.kind} z={20} />{signing ? <span className="fr-sp" aria-hidden><Mark s="work" z={11} /></span> : <i className="fr-dot" aria-hidden />}</span>
      <span className="fr-t"><b>{head}</b>{how && <small>{how}</small>}</span>
      <span className="fr-x">{s !== 'ready' && <OtherAgents chosen={a.kind} use={use} looked={looked} />}<Fix a={a} s={s} main /></span>
      {s === 'signin' && <SignMore a={a} />}
    </div>
  </section>
}

/// The agent or the account that your message waited for was removed. It doesn't go to another one by itself: you choose.
export function Removed({ agent, account, use }: { agent: AgentKind; account: boolean; use: (k: AgentKind, account?: Id) => void }) {
  const name = fullName(agent, agentName(agent))
  return <div className="fr"><div className="fr-a" role="status"><span className="fr-l"><AgentLogo a={agent} z={20} /></span>
    <span className="fr-t"><b>{account ? `The ${name} account for this message was removed` : `${name} was removed`}</b><small>Your message is still here. Choose another agent or account to send it.</small></span>
    <span className="fr-x"><OtherAgents use={use} /></span></div></div>
}

/// One quiet step to the other agents, next to the button of an agent that isn't ready.
/// `use`: gives them the message that waits. Without `chosen` that one is gone, so it shows all of them, each with its accounts.
export function OtherAgents({ chosen, use, looked }: { chosen?: AgentKind; use?: (k: AgentKind, account?: Id) => void; looked?: number }) {
  const [open, setOpen] = useState(false), at = useRef<HTMLSpanElement>(null)
  // Back to the button also where a click doesn't give a button the keyboard (macOS).
  const close = () => { setOpen(false); setTimeout(() => { if (document.activeElement === document.body) (at.current?.querySelector('button') ?? null)?.focus() }) }
  return <span ref={at} className="fr-os"><B k={chosen ? 'gho' : 'pri'} h={30} className={chosen && 'fr-o'} aria-haspopup="dialog" onClick={() => setOpen(true)}>{chosen ? 'Other agents' : 'Choose another'}</B>
    {open && createPortal(<Others close={close} chosen={chosen} looked={looked} use={use && ((k, x) => { setOpen(false); use(k, x) })} />, document.body)}</span>
}
/// While this lies over the work, the start screen or the waiting chat steps aside, so nothing sticks out half from under it.
/// It stands in the middle of that part of the window, next to the sidebar.
function useAside() {
  const u = useUi(), side = u.side && !narrow() ? (onRight() ? 'right' : 'left') : ''
  useLayoutEffect(() => { const r = document.documentElement; r.dataset.aside = side; return () => { delete r.dataset.aside } }, [side])
}
/// The other agents, each with where it stands and its one action, and what each needs. One step away from the first start.
function Others({ close, chosen, use, looked = 0 }: { close: () => void; chosen?: AgentKind; use?: (k: AgentKind, account?: Id) => void; looked?: number }) {
  // What was open in the browser, and how often Savrion had looked by then.
  const [went, setWent] = useState<Record<string, number>>({})
  const all = shownAgents(useWorld().all), list: Seen[] = chosen ? all.filter((a) => a.kind !== chosen) : all.flatMap(eachAccount), [compare, setCompare] = useState<boolean | null>(null)
  const keyOf = (a: Seen) => a.kind + ' ' + (a.account ?? ''), [open, setOpen] = useState<string[]>([]), signNow = (a: Seen) => { setOpen((o) => [...o, keyOf(a)]); void import('./signin').then((m) => m.signIn(a.kind, a.account)) }
  const title = chosen ? 'Other agents' : 'Choose an agent or account'
  useAside()
  if (compare) return <Compare close={() => setCompare(false)} />
  return <Dialog label={title} close={close} className="fr-d">
    <h2>{title}</h2>
    <p className="cmp-p">Each agent uses its own account and plan. {use ? 'Once one is ready, you can send your message with it.' : 'Once one is ready, pick it in the model menu.'}</p>
    <div className="fr-dl">{list.map((a) => { const s = standOf(a); return <div key={keyOf(a)} className="fr-a fr-dr" data-stand={s} data-agent={a.kind}>
      <span className="fr-l"><AgentLogo a={a.kind} z={20} /></span>
      <span className="fr-t"><b>{nameOf(a)}{!chosen && !a.account && !!a.accounts?.length && `, ${accountName(a.kind, '')}`}</b><small>{s === 'signin' && open.includes(keyOf(a)) ? <SignHow a={a} /> : s === 'install' && looked > (went[a.kind] ?? looked) ? NOT_YET : lineOf(a, s)}</small></span>
      <span className="fr-x">{s !== 'ready' ? <Fix a={a} s={s} main={false} signNow={signNow} went={() => setWent((o) => ({ ...o, [a.kind]: looked }))} small /> : use ? <B h={30} onClick={() => use(a.kind, chosen ? undefined : a.account ?? '')}>Send with {agentName(a.kind)}</B> : <small className="fr-ok">Ready</small>}</span>
      {s === 'signin' && <SignMore a={a} />}
    </div> })}</div>
    <div className="acts"><B k="gho" icon="layers" aria-haspopup="dialog" data-first={compare === false || undefined} onClick={() => setCompare(true)}>What each needs</B><span className="gap" /><B h={34} data-first={compare === null || undefined} onClick={close}>Done</B></div>
  </Dialog>
}

/// Ideas for a first message, under the box. While you type they are away: they fade first, one after the other, and come back the same way.
/// The suggestions are quiet rows, like the sidebar's: line icons in the colour of the text.
const plain: Partial<Record<Picture, IconName>> = { note: 'book-open', bug: 'search', checks: 'list-checks', globe: 'globe', chat: 'message-square', code: 'file-code' }
export function Examples({ project }: { project: string | null }) {
  const [empty, setEmpty] = useState(true), [there, setThere] = useState(true), list = examplesFor(project)
  useEffect(() => { if (empty) { setThere(true); return } const t = setTimeout(() => setThere(false), 300); return () => clearTimeout(t) }, [empty])
  useEffect(() => {
    const box = () => document.querySelector<HTMLTextAreaElement>('.start .box textarea')
    const f = () => setEmpty(!box()?.value.trim())
    f(); const t = setTimeout(f, 200)
    // After React has heard of the letter, so never with `true` here. Asked before that, it draws everything that waits with the older words, and
    // writes them over the letter: in this box, in Search, in every box you type in while these stand behind it.
    document.addEventListener('input', f); return () => { clearTimeout(t); document.removeEventListener('input', f) }
  }, [])
  if (!empty && !there) return null
  return <div className={empty ? 'fr-ex' : 'fr-ex away'} inert={!empty} role="group" aria-label="Examples for a first message">
    {list.map((x) => <button key={x.text} type="button" title="Put this in the box" onClick={() => { if (putText.f) { putText.f(x.text, []); setEmpty(false) } act.focus?.() }}><Icon n={plain[x.pic] ?? 'square-pen'} z={18} /><span>{x.text}</span></button>)}
  </div>
}

const rows: [keyof NonNullable<ReturnType<typeof factsOf>>, string, IconName][] = [['install', 'Install', 'package'], ['signin', 'Sign in with', 'lock'], ['models', 'Models', 'cpu'], ['pays', 'Paid through', 'gauge'], ['offline', 'Without internet', 'globe']]
/// What each agent asks of you, side by side. From the first start and from Settings, Agents and models.
export function Compare({ close }: { close: () => void }) {
  const list = shownAgents(useWorld().all).filter((a) => factsOf(a))
  return <Dialog label="What each agent needs" close={close} className="cmp-d">
    <h2>What each agent needs</h2>
    <p className="cmp-p">Each agent uses its own account and plan. Savrion starts the ones on this computer.</p>
    <div className="cmp-w"><div className="cmp" style={{ '--n': list.length } as React.CSSProperties}>
      <span className="cmp-c" aria-hidden />
      {list.map((a) => { const s = standOf(a); return <span key={a.kind} className="cmp-a" data-stand={s}><span className="fr-l"><AgentLogo a={a.kind} z={18} /></span><b>{nameOf(a)}</b><small>{wordOf(a, s).replace(/^is /, '')}</small></span> })}
      {rows.map(([k, t, pic]) => <div key={k} className="cmp-r" role="group" aria-label={t}><span className="cmp-c"><Icon n={pic} z={16} />{t}</span>
        {list.map((a) => <span key={a.kind} className="cmp-v"><i>{nameOf(a)}</i>{k === 'models' && a.models.length ? modelsOf(a) : factsOf(a)![k]}</span>)}</div>)}
    </div></div>
    <div className="acts"><B h={34} data-first onClick={close}>Close</B></div>
  </Dialog>
}

/// For Settings, Agents.
export function CompareButton() {
  const [open, setOpen] = useState(false)
  return <><B icon="layers" aria-haspopup="dialog" onClick={() => setOpen(true)}>What each needs</B>{open && <Compare close={() => setOpen(false)} />}</>
}
