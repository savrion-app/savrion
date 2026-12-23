import { useEffect, useState } from 'react'
import { accountName, type Seen } from './accounts'
import { B } from './kit/kit'
import { copy } from './md'
import { agentName, ask, hears, shell, Signal, sWorld, useSignal, world } from './store'
import type { AgentKind, Id, Problem } from './types'
import { say } from './ui'

/// Signing in to an agent with one button. The agent's own program opens the browser and keeps the sign-in. Savrion only starts it,
/// waits, and looks if it worked. A code from the page goes straight on and is kept nowhere.

type Sign = { on: AgentKind | null; account: Id; since: number; url: string | null; code: boolean; bad: boolean; problem: string }
const off: Sign = { on: null, account: '', since: 0, url: null, code: false, bad: false, problem: '' }
const now: Sign = { ...off }, sNow = new Signal()
const put = (s: Partial<Sign>) => { Object.assign(now, s); sNow.fire() }
let turn = 0
const name = agentName
hears.add((c) => { if (c?.is === 'agent_signin' && c.agent === now.on && (c.account ?? '') === now.account) put({ url: c.url, code: c.code, bad: c.wrong }) })

/// True when it worked.
const asks = (a: Seen) => now.on === a.kind && now.account === (a.account ?? '')
/// Whether the sign-in of this agent waits for the browser now.
export function useSigning(a: Seen) { useSignal(sNow); return asks(a) }
/// `quiet`: the place you started it says it worked, so no toast.
export function signIn(kind: AgentKind, account: Id = '', quiet = false): Promise<boolean> {
  const mine = ++turn, end = (problem: string, ok = false) => { if (mine === turn) put({ ...off, problem }); return ok && mine === turn }
  put({ ...off, on: kind, account, since: Date.now() })
  // Signed in some other way meanwhile, such as in a terminal: then nothing has to wait anymore.
  const its = (l: typeof world.agents) => { const a = l.find((x) => x.kind === kind); return account ? a?.accounts?.find((x) => x.id === account)?.signed_in : a?.signed_in }
  const isIn = () => its(world.agents) === true
  const elsewhere = new Promise<boolean>((yes) => { const un = sWorld.sub(() => { if (mine !== turn) return un(); if (isIn()) { un(); setTimeout(() => { if (mine === turn && now.on) { yes(true); stop() } }, 4000) } }) })
  return Promise.race([elsewhere, ask({ cmd: 'agent.signin', args: { agent: kind, account } }).then((r) => {
    if (r.is === 'agents' && its(r.agents) === false) return end(`${name(kind)} still says you aren’t signed in. Try it once more.`)
    if (mine === turn && !quiet) say(`You’re signed in to ${name(kind)}${account ? ` with ${accountName(kind, account)}` : ''}`)
    return end('', true)
  }, (p: Problem) => end(p.text))])
}
function stop() { turn++; put(off); void ask({ cmd: 'agent.signin.stop', args: {} }).catch(() => {}) }

/// Anthropic says so itself (code.claude.com/docs/en/setup, Authenticate, 23 December 2026). Better read here than after the sign-in.
const PAID = 'The free plan doesn’t include Claude Code.'
/// What happens, in a line or two.
/// `short`: one line, for the first start.
export function SignHow({ a, short }: { a: Seen; short?: boolean }) {
  useSignal(sNow)
  const on = asks(a), [late, setLate] = useState(false)
  useEffect(() => { if (!on) return setLate(false); const t = setTimeout(() => setLate(true), Math.max(0, now.since + 90_000 - Date.now())); return () => clearTimeout(t) }, [on])
  if (on) return <span role="status">{late ? 'Nothing came back from the browser yet. Finish it there, open the page again, or stop and try once more.' : 'Finish it in your browser. Savrion goes on by itself after that.'}</span>
  if (now.problem && now.on === null) return <span role="alert">{now.problem}</span>
  if (short && !a.acp) return <span>Your browser opens, and you sign in with your {a.kind === 'claude' ? 'Claude' : 'ChatGPT'} account{a.account ? ' for this one' : ''}.{a.kind === 'claude' && ` ${PAID}`}</span>
  if (a.acp) return <span>{a.kind === 'opencode' ? <>Type <code>opencode auth login</code> in a terminal, then check again.</> : 'Sign in with its own program, then check again.'}</span>
  return <span>Your browser opens and you sign in with {a.account ? <>the {a.kind === 'claude' ? 'Claude' : 'ChatGPT'} account you want here. If the browser is signed in to another one, switch there first.</> : <>your {a.kind === 'claude' ? 'Claude' : 'ChatGPT'} account.</>}{a.kind === 'claude' && ` ${PAID}`}{a.kind === 'claude' && !a.account && <i className="sign-o"> The Claude app has its own sign-in, so you do this once here.</i>}</span>
}
/// `then`: what goes on by itself once it worked.
export function SignB({ a, h = 30, then, keys, quiet }: { a: Seen; h?: number; then?: () => void; keys?: string; quiet?: boolean }) {
  useSignal(sNow)
  if (a.acp) return <B h={h} onClick={() => void ask({ cmd: 'agents.check', args: {} }).catch((p: Problem) => say(p.text, { bad: true }))}>Check again</B>
  return asks(a) ? <B k="gho" h={h} onClick={stop}>Cancel</B> : <B k="pri" h={h} keys={keys} off={now.on !== null} onClick={() => void signIn(a.kind, a.account, quiet).then((ok) => { if (ok) then?.() })}>Sign in to {name(a.kind)}</B>
}
/// Only while it waits: the page, for when the browser didn't open, and a place for a code.
export function SignMore({ a }: { a: Seen }) {
  useSignal(sNow)
  const [code, setCode] = useState(''), [sent, setSent] = useState(false), url = now.url
  useEffect(() => { if (now.bad) setSent(false) }, [now.bad])
  if (!asks(a) || (!url && !now.code)) return null
  const send = () => { if (!code.trim()) return; void ask({ cmd: 'agent.signin.code', args: { code: code.trim() } }).catch((p: Problem) => say(p.text, { bad: true })); setCode(''); setSent(true); put({ bad: false }) }
  return <div className="sign-m">
    {now.code && <form onSubmit={(e) => { e.preventDefault(); send() }}><input type="text" value={code} autoComplete="off" spellCheck={false} aria-label="Code from the page" aria-invalid={now.bad} placeholder="Paste the code from the sign-in page" onChange={(e) => setCode(e.target.value)} /><B h={30} off={!code.trim()} onClick={send}>Continue</B></form>}
    {/* The page with the code is the way; when the browser didn't open it, here it is again. */}
    {url && <p><span>No page in your browser?</span><B k="gho" h={26} icon="external-link" title={url} onClick={() => shell()?.openUrl(url)}>Open it</B><B k="gho" h={26} icon="copy" onClick={() => copy(url)}>Copy the link</B></p>}
    {now.bad ? <p role="alert">That code isn’t right. Copy all of it from the page and try again.</p> : sent && <p role="status">One moment, the code is being checked.</p>}
  </div>
}
