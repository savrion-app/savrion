import './firstrun.css'
import { useEffect, useRef, useState } from 'react'
import { tell, useOnce } from './ask'
import { Pic, type Picture } from './colour'
import { putText } from './composer'
import { examplesFor, factsOf, optional, fullName, getIt, lineOf, modelsOf, online, shownAgents, type Stand, standOf, standWords } from './firstrun-facts'
import { AgentLogo, B, cx, Dialog } from './kit/kit'
import { copy } from './md'
import { SignB, SignHow, SignMore } from './signs'
import { agentName, ask, shell, useWorld } from './store'
import type { AgentInfo, AgentKind } from './types'
import { act, move, say, speak } from './ui'

/// The first start: every agent with where it stands and the one thing it needs, examples for a first message, and
/// what each agent asks of you. Only loaded while Savrion is new to you.

const nameOf = (a: AgentInfo) => fullName(a.kind, agentName(a.kind))

/// Online, and told again when Windows says it changed.
export function useOnline() {
  const [on, setOn] = useState(online)
  useEffect(() => { const f = () => setOn(online()); addEventListener('online', f); addEventListener('offline', f); return () => { removeEventListener('online', f); removeEventListener('offline', f) } }, [])
  return on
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

/// The one thing to do, on the right of an agent.
function Fix({ a, s, main }: { a: AgentInfo; s: Stand; main: boolean }) {
  const [busy, once] = useOnce(), get = getIt[a.kind]
  if (s === 'signin') return <SignB a={a} h={30} />
  if (s === 'install' && get?.page) return <B k={main ? 'pri' : 'def'} h={30} icon="external-link" title={`Open the guide for ${nameOf(a)} in your browser`} onClick={() => shell()?.openUrl(get.page!)}>{get.label}</B>
  if (s === 'install' && get?.command) return <B h={30} icon="copy" title={get.command} onClick={() => { copy(get.command!); say('Copied. Paste it in a terminal, then come back here') }}>{get.label}</B>
  if (s === 'off') return <B h={30} off={busy} onClick={() => once(() => tell({ cmd: 'agent.switch', args: { agent: a.kind, on: true } }))}>{busy ? 'Turning on' : 'Turn on'}</B>
  if (s === 'silent' || s === 'trouble') return <B h={30} icon="refresh-cw" off={busy} onClick={() => once(() => tell({ cmd: 'agents.check', args: {} }))}>{busy ? 'Checking' : 'Check again'}</B>
  return null
}

function Row({ a, i, main, pressed }: { a: AgentInfo; i: number; main: boolean; pressed: number }) {
  const s = standOf(a), el = useRef<HTMLDivElement>(null), was = useRef(s), name = nameOf(a)
  // Sent while this one can't take it: the row says so, and comes into view.
  const stays = pressed > 0 && s !== 'ready' ? s === 'signin' ? `Sign in to ${agentName(a.kind)} first. Your message stays here` : `${name} ${s === 'install' ? 'isn’t installed' : 'doesn’t answer'} yet. Your message stays here` : null
  useEffect(() => { if (!stays) return; speak(stays); el.current?.scrollIntoView({ block: 'nearest' }); move(el.current, [{}, { transform: 'scale(1.012)' }, {}], 520) }, [pressed])
  // Ready after something you did: a short glow, so you see that it worked.
  useEffect(() => { if (was.current !== 'ready' && s === 'ready') { speak(`${name} is ready`); el.current?.classList.add('now'); setTimeout(() => el.current?.classList.remove('now'), 1400) } was.current = s }, [s])
  const how = s === 'signin' ? <SignHow a={a} /> : lineOf(a, s)
  return <div ref={el} className={cx('fr-a', stays && 'pressed', optional(a, s) && 'opt')} data-stand={s} data-agent={a.kind} style={{ animationDelay: `${i * 50}ms` }}>
    <span className="fr-l"><AgentLogo a={a.kind} z={20} /><i className="fr-dot" aria-hidden /></span>
    <span className="fr-t"><b>{stays ?? <>{name} <span>{standWords[s]}</span></>}</b><small>{how}</small></span>
    <span className="fr-x"><Fix a={a} s={s} main={main} /></span>
    {s === 'signin' && <SignMore a={a} />}
  </div>
}

/// Above the box at the first start. `chosen`: the agent of the box, `pressed` goes up when you send while it can't go.
export function AgentsAtStart({ chosen, pressed }: { chosen: AgentKind; pressed: number }) {
  const w = useWorld(), list = shownAgents(w.all), on = useOnline(), [compare, setCompare] = useState(false)
  const stands = list.map(standOf), ready = stands.filter((s) => s === 'ready').length, fixable = list.findIndex((a, i) => stands[i] !== 'ready' && !optional(a, stands[i]))
  useBack(ready < list.length)
  // With nothing ready, the agent of the box is the one to fix first. OpenCode is optional.
  const mine = list.findIndex((a, i) => a.kind === chosen && !optional(a, stands[i])), first = ready ? -1 : mine >= 0 ? mine : fixable
  const head = !list.length ? 'Looking for agents' : !ready ? 'Get one agent ready to begin' : ready === 1 ? `${nameOf(list[stands.indexOf('ready')])} is ready` : `${ready} agents are ready`
  return <section className="fr" aria-label="Your agents" data-ready={ready}>
    <div className="fr-h"><h2>{head}</h2><span>{list.length ? 'Each signs in and pays with your own account.' : ''}</span>
      <B k="gho" h={28} icon="layers" aria-haspopup="dialog" onClick={() => setCompare(true)}>What each needs</B></div>
    {!on && <div className="fr-off" role="status"><Pic n="offline" z={20} /><span><b>You’re offline</b><small>Claude Code and Codex need the internet to answer. You can write your first message now and send it when you’re back.</small></span></div>}
    <div className="fr-l2">{list.map((a, i) => <Row key={a.kind} a={a} i={i} main={i === first} pressed={a.kind === chosen ? pressed : 0} />)}</div>
    {compare && <Compare close={() => setCompare(false)} />}
  </section>
}

/// Ideas for a first message, under the box. Hidden while you type.
export function Examples({ project }: { project: string | null }) {
  const [empty, setEmpty] = useState(true), list = examplesFor(project)
  useEffect(() => {
    const box = () => document.querySelector<HTMLTextAreaElement>('.start .box textarea')
    const f = () => setEmpty(!box()?.value.trim())
    f(); const t = setTimeout(f, 200)
    document.addEventListener('input', f, true); return () => { clearTimeout(t); document.removeEventListener('input', f, true) }
  }, [])
  if (!empty) return null
  return <div className="fr-ex" role="group" aria-label="Examples for a first message"><small>Try</small>
    {list.map((x) => <button key={x.text} type="button" onClick={() => { if (putText.f) { putText.f(x.text, []); setEmpty(false) } act.focus?.() }}><Pic n={x.pic} z={16} /><span>{x.text}</span></button>)}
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
    <div className="acts"><B h={34} k="pri" autoFocus onClick={close}>Close</B></div>
  </Dialog>
}

/// For Settings, Agents.
export function CompareButton() {
  const [open, setOpen] = useState(false)
  return <><B icon="layers" aria-haspopup="dialog" onClick={() => setOpen(true)}>What each needs</B>{open && <Compare close={() => setOpen(false)} />}</>
}
