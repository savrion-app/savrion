import { useEffect, useRef } from 'react'
import { tell, useOnce } from './ask'
import { howToSetUp } from './composer'
import { OtherAgents } from './firstrun'
import { outdated } from './firstrun-facts'
import { AgentLogo, B } from './kit/kit'
import { SignB, SignHow, SignMore } from './signin'
import { GetCodex } from './signs'
import { installHint } from './startup-label'
import { agentName, ask, useWorld } from './store'
import type { AgentInfo } from './types'
import { move, speak } from './ui'

const full = (a: AgentInfo) => (a.kind === 'claude' ? 'Claude Code' : agentName(a.kind))
/// The same words wherever an agent isn't ready yet, with the button that looks again.
/// `pressed` goes up when you send something while it can't go yet.
export function NotReady({ a, pressed = 0 }: { a: AgentInfo; pressed?: number }) {
  const not = a.found ? 'doesn’t answer yet' : outdated(a) ? 'needs an update' : 'isn’t installed yet'
  const el = useRef<HTMLDivElement>(null), first = a.version === null ? `${full(a)} ${not}. Your message stays here` : `Sign in to ${agentName(a.kind)} first. Your message stays here`
  useEffect(() => { if (!pressed) return; speak(first); el.current?.scrollIntoView({ block: 'nearest' }); move(el.current, [{}, { background: 'var(--f)', transform: 'scale(1.012)' }, {}], 520) }, [pressed])
  const [busy, once] = useOnce(), miss = a.version === null ? 0 : 1
  const { agents } = useWorld(), install = !a.found && (a.kind === 'codex' || !agents.some((x) => x.version !== null || (x.kind === 'codex' && x.found)))
  // Coming back from an installer is enough. Not more often than that: a check starts the agents.
  useEffect(() => { let last = 0; const f = () => { if (Date.now() - last > 10_000) { last = Date.now(); ask({ cmd: 'agents.check', args: {} }).catch(() => {}) } }; addEventListener('focus', f); return () => removeEventListener('focus', f) }, [])
  return <div ref={el} className="first-r warn" role="status"><AgentLogo a={a.kind} z={22} /><span><b>{pressed ? first : <>{full(a)} {miss ? 'isn’t signed in' : not}</>}</b><small className={install ? 'install' : undefined}>{miss ? <SignHow a={a} /> : install ? `Install ${a.kind === 'codex' ? '' : outdated(a) ? 'or update Claude Code, or install ' : 'Claude Code or '}Codex CLI. For Codex, open the guide even if you have ChatGPT. ${installHint()}` : howToSetUp(a)}</small></span>
    {/* Together, so that they go under the words together when there isn't room beside them. */}
    <div className="first-x"><OtherAgents chosen={a.kind} />
      {install && <GetCodex />}
      {miss ? <SignB a={a} /> : <B h={30} off={busy} onClick={() => once(() => tell({ cmd: 'agents.check', args: {} }))}>{busy ? 'Checking' : 'Check again'}</B>}</div>
    {!!miss && <SignMore a={a} />}</div>
}
