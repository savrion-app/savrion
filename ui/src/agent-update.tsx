import './agent-update.css'
import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import { B, Dialog, Icon, Mark } from './kit/kit'
import { Linked } from './linked'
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
/// What a tooltip adds: many people use the app every day, which keeps itself new, and forgot the one in their terminal.
export const others = (k: AgentKind) => `The ${k === 'codex' ? 'ChatGPT' : 'Claude'} app and the one in your code editor have a copy of their own, so those can be newer.`
/// Both bring the names of their models themselves, so an older one has only older models, and nothing in its list says why.
/// From `version` on it has `model`. Change them together when a new model comes.
const NEWEST: Partial<Record<AgentKind, { version: number[]; model: string; is: RegExp; than: number }>> = {
  claude: { version: [2, 1, 354], model: 'Opus 5.6', is: /\bOpus (\d+(?:\.\d+)?)/i, than: 5.6 },
  codex: { version: [0, 177, 3], model: 'GPT-6.3 Astra', is: /\bGPT-(\d+(?:\.\d+)?)/i, than: 6.3 },
}
/// Null: it has the newest that Savrion knows of, or it is newer, so then the choice is its own.
export function behind(a: Pick<AgentInfo, 'kind' | 'version' | 'models' | 'old'>): string | null {
  const n = NEWEST[a.kind], v = a.version?.split(/[-+]/)[0].split('.').map(Number)
  // One through OpenRouter says nothing about the program.
  const own = a.models.filter((m) => !m.id.startsWith('openrouter:'))
  if (!n || !v || v.length < 3 || v.some(Number.isNaN) || !own.length) return null
  const at = n.version.findIndex((x, i) => x !== v[i])
  if (at < 0 || v[at] > n.version[at]) return null
  if (own.some((m) => Number(n.is.exec(m.name)?.[1] ?? 0) >= n.than)) return null
  return `Savrion uses the ${name(a.kind)} of your terminal. That one is ${a.version}, from before ${n.model}.`
}
let shut: (() => void) | null = null
/// The same question from a menu, which stays open under it. One at a time.
export function openUpdate(a: AgentInfo) {
  shut?.()
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host)
  host.dataset.nestedDialog = ''
  const close = () => { if (shut !== close) return; shut = null; root.unmount(); host.remove() }
  shut = close
  if (now.get(a.kind) !== 'runs') put(a.kind, null)
  // Once it is new there is nothing left to ask.
  root.render(<Question a={a} close={close} then={close} />)
}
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

/// Under the models of an agent that is behind: one row, like a model. Why is in its tooltip and in the question.
export function Newer({ a, open }: { a: Pick<AgentInfo, 'kind' | 'version' | 'models' | 'old'>; open: () => void }) {
  useSignal(sNow)
  const why = behind(a), runs = now.get(a.kind) === 'runs'
  return why ? <button type="button" className="model pk-more pk-new" aria-haspopup="dialog" title={`${why} ${others(a.kind)}`} onClick={open}>{runs ? <Mark s="work" /> : <Icon n="arrow-up" z={14} />}<b>{runs ? 'Getting newer models' : 'Get newer models'}</b></button> : null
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
      : is ? <><p>{shown(is.why)}</p>{is.said && <pre className="up-s" tabIndex={0} aria-label="What the command said"><Linked text={shown(is.said)} /></pre>}
        <div className="acts"><B k="pri" onClick={() => void update(a, then)}>Try again</B><B icon="copy" onClick={() => copy(line(a)!)}>Copy the command</B><B k="gho" onClick={close}>Close</B></div></>
      : <><p>Savrion runs this command for you, as if you typed it in a terminal:</p><pre><code>{line(a)}</code></pre>
        <p>It gets the new version from the internet, and {who} changes everywhere on this computer. New messages to {who} wait until it’s done. This doesn’t use your plan.</p>
        <div className="acts"><B k="pri" onClick={() => void update(a, then)}>Update {who}</B><B icon="copy" onClick={() => copy(line(a)!)}>Copy the command</B><B k="gho" onClick={close}>Cancel</B></div></>}
  </Dialog>
}
