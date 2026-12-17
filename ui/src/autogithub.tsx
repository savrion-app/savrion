import { type ReactNode, useState } from 'react'
import { tell, useOnce } from './ask'
import { Open, visit } from './ghkit'
import { B, Icon, Mark } from './kit/kit'
import { listed } from './autowords'
import { Seg } from './setkit'
import { shown, shownName } from './shown'
import { Signal } from './store'
import type { Automation, AutoPlan, AutoRun, GitHubEvent, Setting, Starts } from './types'

/// Automations that start because something happened on GitHub, and what their agents want to say there.

/// A comment of a run changed here. Runs further back aren't in the automation itself, so the list has to be read again.
export const sSaid = new Signal()
type On = Extract<Starts, { on: 'github' }>
const Row = ({ t, children }: { t: string; children: ReactNode }) => <div className="au-o"><span>{t}</span>{children}</div>
export const newIssue: On = { on: 'github', event: { is: 'issue', label: null }, anyone: false }

/// What can go wrong, in plain words. With Full access nothing stands between a stranger's words and this computer.
export const strangerWords = (s: Setting, maySkip: boolean) => `In a public repository everyone on the internet can then give this agent work, and it uses your plan. Their text can try to trick it. ${maySkip ? 'This agent can run commands without asking. It could delete files, read your keys or send them away.' : s === 'on_its_own' ? 'It works with Full access, so an agent that falls for it can delete your files, read your keys or send them away.' : 'It still asks you before it does what this setting doesn’t allow.'}`

export function WhenGitHub({ s, set, setting, maySkip }: { s: On; set: (s: On) => void; setting: Setting; maySkip: boolean }) {
  const e = s.event, is = (k: GitHubEvent['is']): GitHubEvent => (k === 'issue' ? { is: k, label: null } : k === 'check' ? { is: k, branch: null } : { is: k })
  return <>
    <Seg label="What happens on GitHub" value={e.is} of={[['issue', 'New issue'], ['pull', 'New pull request'], ['talk', 'Comment or review'], ['check', 'Failed check']]} set={(k) => set({ ...s, event: is(k), ...(k === 'check' && { anyone: false }) })} />
    {e.is === 'issue' && <Row t="With the label"><input type="text" aria-label="With the label" spellCheck={false} placeholder="Any, or none" value={e.label ?? ''} onChange={(x) => set({ ...s, event: { is: 'issue', label: x.target.value.trimStart() || null } })} /></Row>}
    {e.is === 'check' && <Row t="On the branch"><input type="text" aria-label="On the branch" spellCheck={false} placeholder="The main branch" value={e.branch ?? ''} onChange={(x) => set({ ...s, event: { is: 'check', branch: x.target.value.trim() || null } })} /></Row>}
    {e.is === 'talk' && <p>On open pull requests that you made. Your own words don’t count.</p>}
    {e.is === 'check' ? <p>One run for each commit, once all its checks are done and one failed.</p> : <>
      <Row t="Who can start it"><Seg label="Who can start it" value={s.anyone ? 'all' : 'team'} of={[['team', 'People who can write'], ['all', 'Everybody']]} set={(v) => set({ ...s, anyone: v === 'all' })} /></Row>
      {s.anyone ? <p className="au-risk">{strangerWords(setting, maySkip)}</p> : <p>Only people with write rights in the repository. What a stranger does there starts nothing.</p>}</>}
    <p>Savrion asks GitHub every 2 minutes, and every 10 on the battery, so it can notice something that much later. It starts with what happens after you switch it on.</p>
  </>
}

/// Next to the automation: how asking goes.
export function Asks({ a }: { a: Automation }) {
  const g = a.github, m = g && Math.max(1, Math.round(g.every / 60))
  if (!a.on) return null
  if (!g || (!g.looked && !g.problem)) return <p className="dim">Asks GitHub for the first time</p>
  return <>
    {g.problem && <p className="au-gh" role="status"><Mark s="fail" /><span>{shown(g.problem.text)} Savrion tries again {m === 1 ? 'in a minute' : `in ${m} minutes`}.</span></p>}
    {!g.problem && <p className="dim">Asks GitHub every {m === 1 ? 'minute' : `${m} minutes`}{g.battery ? ', because you’re on the battery' : ''}. Last at {listed(g.looked!)}{g.repo ? `, in ${shownName(g.repo)}` : ''}</p>}
    {g.strangers > 0 && <p className="dim">{g.strangers === 1 ? 'One thing' : `${g.strangers} things`} started nothing, because {g.strangers === 1 ? 'the person who did it has' : 'the people who did it have'} no write rights</p>}
  </>
}

export const postItems = (p: AutoPlan, set: (c: Partial<AutoPlan>) => void) => [
  { t: 'Waits for you', sub: 'You read it in the run, and post it or not', radio: true, on: !p.posts, do: () => set({ posts: false }) },
  { t: 'Goes there at once', sub: 'In your name, where everyone can read it', radio: true, on: p.posts, do: () => set({ posts: true }) }]

/// What the agent of this run wants to say on GitHub.
export function Comments({ r }: { r: AutoRun }) { return r.comments.length ? <div className="au-says">{r.comments.map((_, i) => <One key={i} r={r} at={i} />)}</div> : null }
function One({ r, at }: { r: AutoRun; at: number }) {
  const c = r.comments[at], [text, setText] = useState(c.text), [busy, once] = useOnce(), waits = c.state === 'draft' || c.state === 'unsure', name = `Comment for ${c.repo ? shownName(c.repo) : ''}#${c.number}`
  const ids = { id: r.auto, run: r.id, at }, after = () => sSaid.fire()
  const drop = (back: boolean) => once(() => tell({ cmd: 'auto.post.drop', args: { ...ids, back } }).then(after))
  const word = { draft: 'waits for you', posting: 'is being posted', posted: 'is on GitHub', dropped: 'isn’t posted', unsure: 'may be on GitHub already' }[c.state]
  return <section aria-label={name}><h4><b>{name}</b> <span>{word}</span></h4>
    {waits ? <textarea aria-label={name} dir="auto" value={text} onChange={(e) => setText(e.target.value)} /> : <p dir="auto">{shown(c.text)}</p>}
    {c.problem && waits && <p className="au-gh"><Mark s="fail" /><span>{shown(c.problem)}</span></p>}
    <div className="acts">{waits && <><B k={c.state === 'draft' ? 'pri' : 'def'} off={busy || !text.trim()} onClick={() => once(() => tell({ cmd: 'auto.post', args: { ...ids, text } }).then(after))}>{c.state === 'draft' ? 'Post it' : 'Post it again'}</B><B k="gho" off={busy} onClick={() => drop(false)}>Don’t post it</B></>}
      {c.state === 'dropped' && <B k="gho" icon="undo-2" off={busy} onClick={() => drop(true)}>Bring it back</B>}
      {c.state === 'posted' && c.url && <Open url={c.url} />}{c.state === 'unsure' && c.repo && <Open url={`https://github.com/${c.repo}/issues/${c.number}`} text="Look on GitHub" />}</div></section>
}
/// The issue, the comment or the check that started it.
export const Cause = ({ r }: { r: AutoRun }) => (r.why.is === 'github' && r.why.url ? <button type="button" className="au-link" onClick={() => r.why.is === 'github' && r.why.url && visit(r.why.url)}>See on GitHub what started it<Icon n="external-link" z={12} /></button> : null)
