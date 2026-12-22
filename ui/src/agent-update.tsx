import './agent-update.css'
import { useState } from 'react'
import { B, Dialog, Mark } from './kit/kit'
import { copy } from './md'
import { shown } from './shown'
import { agentName, ask, Signal, useSignal } from './store'
import type { AgentInfo, AgentKind, Problem } from './types'
import { say } from './ui'

/// A program of an agent that is too old: the command that updates it, which Savrion can run for you. Only after you read it
/// and clicked. It goes on when you close the window with it, and then a message says how it went.

type Went = { why: string; said: string }
const now = new Map<AgentKind, 'runs' | Went>(), seen = new Set<AgentKind>(), sNow = new Signal()
/// Each one's own way, the same as in update.rs. Also for a version that isn't known as old but can't go on.
const line = (a: AgentInfo) => a.old ?? ({ claude: 'claude update', codex: 'codex update', opencode: 'opencode upgrade' } as Partial<Record<AgentKind, string>>)[a.kind]
export const canUpdate = (a: AgentInfo) => !!line(a)
const name = (k: AgentKind) => (k === 'claude' ? 'Claude Code' : agentName(k))
const put = (k: AgentKind, to: 'runs' | Went | null) => { if (to) now.set(k, to); else now.delete(k); sNow.fire() }

/// How it went, from what the engine says. Null: there is a new version.
export function went(who: string, r: { before: string | null; after: string | null; ended: string | null; said: string }): Went | null {
  if (r.after && r.after !== r.before && !r.ended) return null
  const is = r.after ? `${who} is still ${r.after}.` : `${who} doesn’t answer now. Check it again, or install it again if that doesn’t help.`
  return { why: r.ended ? `${r.ended} ${r.after && r.after !== r.before ? `${who} is ${r.after} now.` : is}` : `The command ran, but nothing changed. ${is}`, said: r.said.trim() }
}

async function update(a: AgentInfo, then?: () => void) {
  if (now.get(a.kind) === 'runs') return
  const who = name(a.kind)
  put(a.kind, 'runs')
  let bad: Went | null
  try {
    const r = await ask({ cmd: 'agent.update', args: { agent: a.kind, command: line(a)! } })
    if (r.is !== 'agent_updated') return put(a.kind, null)
    bad = went(who, r)
    if (!bad) { say(`${who} is ${r.after} now`); then?.() }
  } catch (p) { bad = { why: (p as Problem).text, said: '' } }
  put(a.kind, bad)
  if (bad && !seen.has(a.kind)) say(`${who} wasn’t updated. ${bad.why}`, { bad: true })
}

/// The button, and the question behind it. `h`: as high as what stands beside it. `then`: what goes on once it's new.
export function UpdateIt({ a, h, k, then, words = 'Update' }: { a: AgentInfo; h?: number; k?: 'pri' | 'gho'; then?: () => void; words?: string }) {
  useSignal(sNow)
  const [open, setOpen] = useState(false), runs = now.get(a.kind) === 'runs'
  return <>{runs && !open ? <B h={h} k={k} onClick={() => setOpen(true)}><Mark s="work" />Updating</B> : <B h={h} k={k} icon="arrow-up" aria-haspopup="dialog" onClick={() => { if (!runs) put(a.kind, null); setOpen(true) }}>{words}</B>}
    {open && <Question a={a} then={then} close={() => setOpen(false)} />}</>
}
function Question({ a, then, close }: { a: AgentInfo; then?: () => void; close: () => void }) {
  useSignal(sNow)
  const who = name(a.kind), is = now.get(a.kind), title = is === 'runs' ? `Updating ${who}` : is ? `${who} wasn’t updated` : `Update ${who}?`
  // Whoever looks at it needs no message about it.
  const [mount] = useState(() => (el: HTMLElement | null) => { if (el) seen.add(a.kind); else seen.delete(a.kind) })
  return <Dialog label={title} close={close} className="up-a"><h2 ref={mount} aria-live="polite">{is === 'runs' && <Mark s="work" />}{title}</h2>
    {is === 'runs' ? <><p>This can take a few minutes. You can close this window, it goes on.</p><pre><code>{line(a)}</code></pre>
        <div className="acts"><B k="pri" onClick={close}>Close</B><B k="gho" icon="stop" title={`Stopping halfway can leave ${who} broken until you install it again`} onClick={() => void ask({ cmd: 'agent.update.stop', args: {} }).catch(() => {})}>Stop it</B></div></>
      : is ? <><p>{shown(is.why)}</p>{is.said && <pre className="up-s" tabIndex={0} aria-label="What the command said">{shown(is.said)}</pre>}
        <div className="acts"><B k="pri" onClick={() => void update(a, then)}>Try again</B><B icon="copy" onClick={() => copy(line(a)!)}>Copy the command</B><B k="gho" onClick={close}>Close</B></div></>
      : <><p>Savrion runs this command for you, as if you typed it in a terminal:</p><pre><code>{line(a)}</code></pre>
        <p>It gets the new version from the internet, and {who} changes everywhere on this computer. New messages to {who} wait until it’s done. This doesn’t use your plan.</p>
        <div className="acts"><B k="pri" onClick={() => void update(a, then)}>Update {who}</B><B icon="copy" onClick={() => copy(line(a)!)}>Copy the command</B><B k="gho" onClick={close}>Cancel</B></div></>}
  </Dialog>
}
