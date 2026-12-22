import { type ReactNode, useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import './resets.css'
import { accountName, asAccount, type Seen } from './accounts'
import { GUARD, unanswered } from './ask'
import { limited } from './goopen'
import { AgentLogo, B, clock, count, cx, Dialog, Icon, Mark } from './kit/kit'
import { Linked } from './linked'
import { agentName, ask, shell, useWorld, world } from './store'
import type { AgentKind, Id, Limit, Problem, ResetEnd, ResetOffer, Task } from './types'
import { say, speak } from './ui'
import { savedLine } from './usage'

/// Saved resets of a plan: how many there are, and using one. Codex tells them to other programs, so those can be used here.
/// Claude Code doesn't (support.claude.com, "What is a limit reset?"), so for Claude there is only the way to Anthropic's own
/// page. The engine makes sure that one yes uses one reset (resets.rs); this window only asks.

const CLAUDE = 'https://claude.ai/settings/usage'
/// Claude with a plan. With a key that is paid per use there are no limits to reset.
const hasPlan = (a: Seen) => a.kind === 'claude' && a.version !== null && a.signed_in !== false && !a.key?.used
/// Coming back to Savrion after that page asks Claude Code once how full its limits are now, so that what waits can go on.
let coming: (() => void) | null = null
function openClaude(a: Seen) {
  shell()?.openUrl(CLAUDE)
  if (coming) removeEventListener('focus', coming)
  coming = () => { coming = null; ask({ cmd: 'reset.back', args: { agent: a.kind, account: a.account ?? '' } }).catch(() => {}) }
  addEventListener('focus', coming, { once: true })
}
const OnClaude = ({ a }: { a: Seen }) => <B k="gho" h={26} icon="external-link" title="Opens your usage page on claude.ai in your browser" onClick={() => openClaude(a)}>Open claude.ai</B>
const seen = (kind: AgentKind, account: Id) => { const a = world.agents.find((x) => x.kind === kind); return a && asAccount(a, account) }

const UseIt = ({ a, k = 'gho' }: { a: Seen; k?: 'gho' | 'def' }) => <B k={k} h={26} aria-haspopup="dialog" onClick={() => openReset(a.kind, a.account ?? '')}>{a.resets?.unsure ? 'Check it' : 'Use a reset'}</B>
const line = (a: Seen) => a.resets?.unsure ? 'We don’t know yet if your last reset was used' : savedLine(a)

/// Under a plan in Settings, Usage. Nothing for an account without any.
export function SavedResets({ a }: { a: Seen }) {
  const t = line(a)
  if (t) return <div className="rs-l"><span>{t}</span><UseIt a={a} /></div>
  // Only when the plan gets tight: before that nobody needs one, and it would stand under every account.
  if (!hasPlan(a) || !a.limits.some((l) => l.used >= 75)) return null
  return <div className="rs-l"><span>Got a saved reset? Use it on claude.ai</span><OnClaude a={a} /></div>
}
/// Under the head of an agent in the model menu, next to how full its plan is.
export function MenuResets({ a }: { a: Seen }) {
  const t = line(a)
  return t ? <div className="rs-l rs-m"><span>{t.replace(', ', '\n')}</span><UseIt a={a} /></div> : null
}

/// In a chat that a limit stopped: the button, and the words before what is kept.
const ofTask = (t: Task) => seen(t.agent, t.account ?? '')
/// After a reset the task still says why it stopped. Then a second one would be a waste, so it isn't offered there.
const eased = (a: Seen) => !a.resets?.unsure && a.limits.length > 0 && a.limits.every((l) => l.used < 90)
export function LimitReset({ task }: { task: Task }) {
  useWorld()
  const a = ofTask(task)
  return a && line(a) && !eased(a) ? <UseIt a={a} k="def" /> : null
}
export function LimitResetWords({ task }: { task: Task }) {
  useWorld()
  const a = ofTask(task), t = a && line(a)
  if (a && t) return eased(a) ? null : <>{t}. </>
  return a && hasPlan(a) ? <>Got a saved reset? <button type="button" className="rs-a" title="Opens your usage page on claude.ai in your browser" onClick={() => openClaude(a)}>Use it on claude.ai</button>. </> : null
}

// ---------- the question

let shut: (() => void) | null = null
/// It has a root of its own, so that any menu or page can open it. One at a time.
export function openReset(agent: AgentKind, account: Id) {
  shut?.()
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host)
  host.dataset.nestedDialog = ''
  const close = () => { if (shut !== close) return; shut = null; root.unmount(); host.remove() }
  shut = close
  root.render(<Ask agent={agent} account={account} close={close} />)
}

/// Codex can answer at once. This long you see that it's being used, so that you notice that your press did it.
const SEEN = 700
type Now = { is: 'looks' } | { is: 'none'; used: boolean } | { is: 'asks'; offer: ResetOffer } | { is: 'uses'; offer: ResetOffer }
  | { is: 'over'; end: ResetEnd; limits: Limit[]; left: number | null; tasks: number } | { is: 'wrong'; p: Problem }

const leftWords = (n: number | null) => n === null ? '' : n ? `You have ${count(n, 'saved reset')} left.` : 'You have no saved resets left.'
/// How it ended, in one line, and what that means.
const ends: Record<ResetEnd, [string, string]> = {
  used: ['Your limits started again', ''],
  already: ['This reset was already used', 'Nothing more was taken.'],
  nothing: ['There is nothing to reset', 'None of your limits can start again now, so your reset wasn’t used.'],
  gone: ['This reset isn’t there anymore', 'It may have expired, or it was used somewhere else. Nothing was used now.'],
  unsure: ['We don’t know yet if it was used', 'Codex gave no clear answer. You can try again: that asks for the same reset, so it can’t use a second one.'],
}
/// Those that a limit stopped and that wait for you: they don't go on by themselves.
const stays = (agent: AgentKind, account: Id) => [...world.tasks.values()].filter((t) => t.agent === agent && (t.account ?? '') === account && limited(t) && !t.goes_on && !t.deleted && !t.put?.archived).length

function Limits({ of, ahead }: { of: Limit[]; ahead?: boolean }) {
  return of.length ? <ul className="rs-u">{of.map((l) => { const n = Math.round(Math.min(100, Math.max(0, l.used))); return <li key={l.name}>
    <b>{l.name}</b><i className={cx('rs-b', n >= 100 ? 'full' : n >= 85 && 'soon')} aria-hidden><i style={{ width: `${n}%` }} /></i><span>{n}% used</span>
    {ahead && l.resets && <small>Starts again by itself at {clock(l.resets)}</small>}</li> })}</ul> : null
}

function Ask({ agent, account, close }: { agent: AgentKind; account: Id; close: () => void }) {
  const [now, set] = useState<Now>({ is: 'looks' }), there = useRef(true), since = useRef(0), once = useRef(false)
  const a = useWorld().agents.find((x) => x.kind === agent), who = agentName(agent), name = a?.accounts?.length || account ? `${who}, ${accountName(agent, account)}` : who
  const show = (n: Now) => { if (there.current) { since.current = performance.now(); set(n) } }
  const look = () => { show({ is: 'looks' }); ask({ cmd: 'reset.look', args: { agent, account } }).then((r) => { if (r.is === 'reset_offer') show(r.offer ? { is: 'asks', offer: r.offer } : { is: 'none', used: r.used }) }, (p: Problem) => show({ is: 'wrong', p })) }
  useEffect(() => { there.current = true; look(); return () => { there.current = false } }, [])
  // A press that was meant for something else never uses a reset, and neither does a second one.
  const use = (offer: ResetOffer) => {
    if (once.current || performance.now() - since.current < GUARD) return
    once.current = true; set({ is: 'uses', offer })
    const began = performance.now(), over = (n: Extract<Now, { is: 'over' | 'wrong' }>) => void setTimeout(() => {
      once.current = false; show(n)
      const t = n.is === 'wrong' ? n.p.text : ends[n.end][0]
      if (there.current) speak(t); else say(`${name}: ${t}`)
    }, SEEN - (performance.now() - began))
    ask({ cmd: 'reset.use', args: { agent, account, key: offer.key } }).then((r) => { if (r.is === 'reset_used') over({ ...r, is: 'over' }) },
      // The engine went away with the question. What it had asked for is kept, so trying again asks for the same one.
      (p: Problem) => over(unanswered(p) ? { is: 'over', end: 'unsure', limits: [], left: null, tasks: 0 } : { is: 'wrong', p }))
  }
  const frame = (title: string, body: ReactNode, acts: ReactNode) => <Dialog key={now.is === 'uses' ? 'asks' : now.is} label={title} close={close} className="ask rs-d">
    <h2>{title}</h2><p className="rs-w"><AgentLogo a={agent} z={16} /><b>{name}</b></p>{body}<div className="acts">{acts}</div></Dialog>
  const shuts = <B data-first h={32} onClick={close}>Close</B>

  if (now.is === 'looks') return frame('Saved resets', <p role="status" className="rs-s"><Mark s="work" />Asking {who} what you have</p>, <B data-first h={32} onClick={close}>Cancel</B>)
  if (now.is === 'wrong') return frame(a?.resets?.unsure ? 'Savrion couldn’t find out' : 'No reset was used', <><p role="alert">{now.p.text}</p>{now.p.detail && <details className="rs-r"><summary>What {who} said</summary><pre className="raw" tabIndex={0}><Linked text={now.p.detail} /></pre></details>}</>, <><B h={32} onClick={close}>Close</B><B data-first k="pri" h={32} onClick={look}>Look again</B></>)
  if (now.is === 'none') return frame(now.used ? 'Your last reset was used' : 'There is no saved reset', <p>{now.used ? `${who} didn’t answer at the time, but your limits did start again.` : `${who} says this account has none to use now.`}</p>, shuts)
  if (now.is === 'over') {
    const [title, more] = ends[now.end], good = now.end === 'used' || now.end === 'already', wait = good ? stays(agent, account) : 0
    return frame(title, <>
      {more && <p>{more}</p>}{good && <Limits of={now.limits} />}
      <p>{[now.end === 'used' && !now.limits.length && 'The new numbers come with the next answer.', now.end !== 'unsure' && leftWords(now.left), now.tasks > 0 && `${count(now.tasks, 'task')} that waited for this ${now.tasks === 1 ? 'goes' : 'go'} on now.`,
        wait > 0 && `${count(wait, 'task')} that a limit stopped ${wait === 1 ? 'waits' : 'wait'} for you. Open ${wait === 1 ? 'it' : 'them'} and press Try again.`].filter(Boolean).join(' ')}</p></>,
    now.end === 'unsure' ? <><B h={32} onClick={close}>Close</B><B data-first k="pri" h={32} onClick={look}>Try again</B></> : shuts)
  }

  const { offer } = now, uses = now.is === 'uses', most = offer.limits.reduce((m, l) => Math.max(m, l.used), 0), by = offer.reset.until && clock(offer.reset.until), left = Math.max(0, offer.count - 1)
  return frame(offer.again ? 'Try your last reset again?' : 'Use a saved reset?', <>
    <Limits of={offer.limits} ahead />
    {offer.again ? <p>We don’t know yet if this reset was used. Trying again asks for the same one, so it can’t use a second one.</p>
      : <p>{offer.reset.about ? `${offer.reset.about.replace(/[.\s]*$/, '')}. ` : ''}Your {who} limits start again now. {offer.count > 1 ? `You have ${offer.count} saved resets, and ${by ? `this uses the one to use by ${by}` : 'this uses one'}. After this, ${left} ${left === 1 ? 'is' : 'are'} left.` : `This is your only saved reset${by ? `, to use by ${by}` : ''}. After this, none is left.`}</p>}
    {!offer.again && most < 50 && <p className="rs-n"><Icon n="clock" z={16} /><span>{most < 1 ? 'Nothing is used yet' : `Your fullest limit is at ${Math.round(most)}%`}. If you wait, you keep this reset for when you need it.</span></p>}
    {uses ? <p role="status" className="rs-s"><Mark s="work" />Using your reset</p> : <p><b>This can’t be undone.</b></p>}</>,
  <><B data-first h={32} onClick={close}>{uses ? 'Close' : 'Cancel'}</B><B k="pri" h={32} off={uses} aria-busy={uses || undefined} onClick={() => use(offer)}>{uses ? 'Using it' : offer.again ? 'Try again' : 'Use the reset'}</B></>)
}
