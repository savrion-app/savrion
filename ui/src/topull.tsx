import { type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { tell, useOnce } from './ask'
import { ConnectHost, connect } from './ghconnect'
import { GhIcon, visit, Who } from './ghkit'
import { person, read } from './github'
import { B, clock, count, cx, Icon, Mark, Menu, Pick, took } from './kit/kit'
import { Over, Pm } from './kit/more'
import { useFiles } from './panel'
import { checkName } from './row-parts'
import { Linked } from './linked'
import { hold, late } from './nav-more'
import { shownName, shownText } from './shown'
import { agentName, ask, busy, keep, useTask } from './store'
import type { Id, Problem, PullDraft, Sourced, Task, Theirs } from './types'
import { act, go, medium, say, tight, useUi } from './ui'

/// From finished work to GitHub: what goes in the commit, to which branch, and the text of the pull request. All of it can be changed,
/// stays when you leave, and goes nowhere before the button at the bottom.

/// What you made of it. Anything that isn't there is still as Savrion wrote it.
type Mine = { leave: string[]; branch?: string; into?: string; message?: string; title?: string; text?: Sourced[]; form?: string; people: string[]; draft: boolean }
const fresh: Mine = { leave: [], people: [], draft: false }

/// The text as it's posted. With a form of the project, your words come under its first heading.
export function whole(text: Sourced[], form: string | null): string {
  const said = text.map((x) => x.text.trim()).filter(Boolean).join('\n\n').replace(/(^|\n)(- [^\n]*)\n\n(?=- )/g, '$1$2\n').replace(/(^|\n)(- [^\n]*)\n\n(?=- )/g, '$1$2\n')
  if (!form?.trim()) return said
  const head = /^(?:\s*<!--[\s\S]*?-->)?\s*#{1,6} [^\n]*\n(?:\s*<!--[\s\S]*?-->[ \t]*\n)?/.exec(form.replace(/\r\n/g, '\n')), all = form.replace(/\r\n/g, '\n')
  return head ? `${head[0].trimEnd()}\n\n${said}\n\n${all.slice(head[0].length).trim()}`.trim() : `${said}\n\n${all.trim()}`
}
/// A name that Git takes for a branch.
const goodName = (n: string) => !!n && !/[\s~^:?*[\]\\\x00-\x1f]|\.\.|@\{|\/\/|^[/.-]|[/.]$|\.lock$/.test(n) && n !== 'main' && n !== 'master'

export function ToPull({ id }: { id: Id }) {
  const task = useTask(id)
  return task ? <Page key={id} task={task} /> : <div className="empty">This task is gone.</div>
}
function Page({ task }: { task: Task }) {
  useUi()
  const k = 'send:' + task.id, [mine, put] = useState<Mine>(() => ({ ...fresh, ...keep.get<Mine | null>(k, null) })), [d, setD] = useState<PullDraft | null>(null), [problem, setProblem] = useState<Problem | null>(null), { files, state, problem: noFiles } = useFiles(task)
  const save = (m: Partial<Mine>) => { const n = { ...mine, ...m }; put(n); keep.set(k, n) }
  const [working, once] = useOnce(), [failed, setFailed] = useState<Problem | null>(null), [theirs, setTheirs] = useState<Theirs | null>(null), [see, setSee] = useState(false), box = useRef<HTMLDivElement>(null)
  const load = () => ask({ cmd: 'github.draft', args: { task: task.id } }).then((r) => { if (r.is === 'pull_draft') { setD(r.draft); setProblem(null) } }, (p: Problem) => setProblem(p))
  useEffect(() => { void load() }, [task.id, state, task.github?.branch, task.github?.pull])
  const on = task.github && !task.github.merged ? task.github : null, number = on?.pull ?? null, sent = number !== null && !!state && on?.state === state, who = agentName(task.agent), small = tight()
  const branch = (number === null ? mine.branch : undefined) ?? d?.branch ?? '', into = mine.into ?? d?.into ?? 'main', title = mine.title ?? d?.title ?? '', message = mine.message ?? title, text = mine.text ?? d?.text ?? [], form = mine.form ?? d?.template ?? null, posted = useMemo(() => whole(text, form), [text, form])
  const never = new Map(d?.never.map((x) => [x.path, x.why]) ?? []), all = files ?? [], can = all.filter((f) => !never.has(f.path)), inside = can.filter((f) => !mine.leave.includes(f.path)), out = can.filter((f) => mine.leave.includes(f.path))
  const wait = busy(task) ? `${who} still works on it` : task.state === 'question' ? `${who} waits for your answer first` : task.state === 'merging' ? 'This task is being merged' : task.running_checks ? 'The checks still run' : null
  const why = wait ?? (!d || !files || !state ? '' : !inside.length ? 'Nothing is ticked for the commit' : !message.trim() ? 'The commit needs a message' : number === null && !goodName(branch) ? `“${branch}” can’t be the name of a branch` : number === null && branch === into ? `The branch has to be another one than ${into}` : number === null && !title.trim() ? 'The pull request needs a title' : null)
  const leave = mine.leave.filter((p) => can.some((f) => f.path === p))
  const send = (after: string | null = null) => once(async () => {
    if (why !== null || !d || !state) return
    setFailed(null)
    try {
      const r = await ask(number === null
        ? { cmd: 'task.pull', args: { task: task.id, seen: state, repo: d.repo, branch_repo: d.branch_repo, branch, into, title: title.trim(), text: posted, message: message.trim(), leave, reviewers: mine.people, draft: mine.draft } }
        : { cmd: 'task.push', args: { task: task.id, seen: state, branch_repo: d.branch_repo, branch, message: message.trim(), leave, after } })
      if (r.is === 'theirs') { setTheirs(r.theirs); box.current?.scrollTo(0, 0); return }
      setTheirs(null); keep.set(k, null); put(fresh)
      const n = r.is === 'task' ? r.task.github?.pull ?? number : number
      say(number === null ? `Pull request #${n} is open` : `Pushed to #${n}`)
      void read(task.project, 'pulls', 'looked')
      if (n) go({ at: 'pull', project: task.project, number: n })
    } catch (p) { setFailed(p as Problem); setTheirs(null); box.current?.scrollTo(0, 0); if ((p as Problem).kind === 'github_signed_out' || (p as Problem).kind === 'github_missing') connect() }
  })
  const pushOnly = !!on?.branch && number === null && !!on.state && on.state === state, label = number !== null ? `Push to #${number}` : pushOnly ? 'Open pull request' : 'Push and open pull request'
  // The button that sends comes where Pull request was. Nothing goes out before you had a moment to see what goes.
  const shows = !!d && !!files && !!state
  useLayoutEffect(() => { if (shows) hold() }, [shows])
  useEffect(() => { act.focus = () => {}; return () => { act.focus = undefined } }, [])
  useEffect(() => { const key = (e: KeyboardEvent) => { if (e.key === 'Enter' && e.ctrlKey && !e.defaultPrevented && !sent && !theirs) { e.preventDefault(); if (why) say(why, { bad: true }); else late(() => void send())(e) } }; addEventListener('keydown', key); return () => removeEventListener('keydown', key) })

  const stop = problem && !d
  if (stop) return <div className="review"><div className="gh-none"><span className="gh-none-i"><GhIcon n="pull" z={26} /></span><h2>{problem.kind === 'github_none' ? 'This project isn’t on GitHub' : 'It can’t go to GitHub now'}</h2><p>{problem.text}</p><div>{problem.kind === 'github_missing' || problem.kind === 'github_signed_out' ? <B k="pri" h={34} onClick={connect}>Connect GitHub</B> : <B h={34} onClick={() => void load()}>Try again</B>}<B k="gho" h={34} onClick={() => go({ at: 'review', task: task.id })}>Back to the changes</B></div></div><ConnectHost /></div>
  const line = (path: string, inn: boolean) => { const f = can.find((x) => x.path === path)!, name = shownName(path); return <button key={path} type="button" className="check gh-file" role="checkbox" aria-checked={inn} title={name} onClick={() => save({ leave: inn ? [...leave, path] : leave.filter((p) => p !== path) })}><i className={cx(inn && 'in')}>{inn && <Icon n="check" z={13} />}</i><code>{name}</code><Pm a={f.added} d={f.removed} /></button> }
  const checks = task.checks.filter((c) => !c.edited_after), old = task.checks.length - checks.length
  const side = <div className="scroll gh-l" tabIndex={-1}>
    <h3>In the commit<Pm a={inside.reduce((n, f) => n + f.added, 0)} d={inside.reduce((n, f) => n + f.removed, 0)} /></h3>
    {inside.map((f) => line(f.path, true))}{files && !inside.length && <p className="dim">Nothing is ticked.</p>}{noFiles && <p role="alert">{noFiles.text}</p>}
    {out.length + never.size > 0 && <h3>Left out<small>{out.length > 0 ? 'tick it to add it' : ''}</small></h3>}
    {out.map((f) => line(f.path, false))}
    {[...never].map(([path, reason]) => <div key={path} className="gh-file never" title={`${shownName(path)}: ${reason}`}><Icon n="lock" z={15} /><code>{shownName(path)}</code><small>{reason}</small></div>)}
    <h3>Checked before this</h3>
    {checks.map((c) => <div key={c.step + c.command} className="gh-file" title={c.command}><Mark s={c.ok ? 'ready' : 'fail'} /><span>{checkName[c.kind]} {c.ok ? 'passed' : 'failed'}</span><small>{took(c.ms)}</small></div>)}
    {!checks.length && <div className="gh-file"><Mark s="warn" /><span>{old ? 'Files changed after the last check' : 'Nothing was run yet'}</span></div>}
    <B k="gho" h={30} icon="eye" className="gh-rev" onClick={() => go({ at: 'review', task: task.id })}>Read the changes</B>
  </div>
  const first = theirs?.commits[0], by = first ? person(first.by) : 'Someone', safe = theirs && !theirs.clash.length && number !== null
  return <div className="review gh-send">
    <div className="review-m">{!small && <div className="review-l" data-part="panel">{side}</div>}
      <div className="review-r"><div className="review-d scroll bare" ref={box} tabIndex={-1} data-part="chat"><Over><div className="gh-steps">
        <Step mark={sent ? <Mark s="ready" /> : <Dot />} title="Commit" note={sent ? `pushed at ${clock(on!.pushed!)}` : `${count(inside.length, 'file')} in one commit, made when you press the button`}>
          <Grow mono value={message} label="Commit message" hint="What changed, in one line" set={(message) => save({ message })} off={sent} />
        </Step>
        <Step mark={failed && !theirs ? <Mark s="fail" /> : theirs ? <Mark s="fail" /> : sent || pushOnly ? <Mark s="ready" /> : <Dot />} title="Push" note={theirs ? 'GitHub has commits that you don’t have here' : sent || pushOnly ? `to ${branch}, at ${clock(on!.pushed!)}` : d ? `to ${d.branch_repo}` : ''}>
          {theirs ? <div className="gh-theirs" role="alert">
            <div><h4>{theirs.commits.length === 1 ? `${by} pushed to this branch before you` : `${count(theirs.commits.length, 'commit')} came on this branch before yours`}</h4>
              {theirs.commits.slice(0, 4).map((c) => <p key={c.commit}><b>{person(c.by)}</b>, {clock(c.at)}: “{shownText(c.title)}”<small>{c.files.slice(0, 3).map(shownName).join(', ')}{c.files.length > 3 && ` and ${c.files.length - 3} more`}</small></p>)}
              <p>{theirs.clash.length ? `You both changed the same lines in ${theirs.clash.map(shownName).join(', ')}.` : `Yours is safe${number === null ? '.' : ', and you changed different lines.'}`}</p></div>
            {number !== null && !theirs.clash.length && <Graph who={by} />}
            <div className="ov-acts">{safe && <B k="pri" h={30} icon="git-branch" off={working} onClick={() => send(theirs.head)}>{working ? 'Pushing' : `Put mine after ${theirs.commits.length === 1 ? 'that one' : 'those'} and push`}</B>}
              {number === null && <B k="pri" h={30} icon="git-branch" onClick={() => { save({ branch: nextName(branch) }); setTheirs(null) }}>Use the branch {nextName(branch)}</B>}
              {theirs.clash.length > 0 && number !== null && <B k="pri" h={30} off={working} onClick={() => once(() => tell({ cmd: 'task.solve', args: { task: task.id, text: null } }).then((r) => { if (r) go({ at: 'chat', task: task.id }) }))}>Let {who} combine them</B>}
              {number !== null && on?.url && <B h={30} icon="eye" onClick={() => visit(`${on.url}/commits`)}>See {theirs.commits.length === 1 ? 'that commit' : 'those commits'}</B>}<B k="gho" h={30} onClick={() => setTheirs(null)}>Not now</B></div>
            <small>{safe ? 'The tests don’t run again after that by themselves. ' : theirs.clash.length && number !== null ? `${who} puts both together in the copy of this task. You look at it before you push. ` : ''}Nothing of {by} is ever overwritten.</small></div>
            : failed ? <div className="gh-theirs" role="alert"><div><h4>{failed.text}</h4>{failed.detail && <p className="mono"><Linked text={failed.detail} /></p>}</div><div className="ov-acts"><B h={30} off={working} onClick={() => send()}>Try again</B></div></div>
              : number === null ? <label className="gh-row"><span>Branch</span><Icon n="git-branch" z={15} /><input className="mono" size={Math.max(12, branch.length)} value={branch} spellCheck={false} aria-label="Name of the branch" disabled={!!on?.branch} onChange={(e) => save({ branch: e.target.value.replace(/\s+/g, '-') })} /></label> : <p className="gh-say"><code>{branch}</code>{on?.theirs && ' is someone else’s branch. Your commit goes on top of theirs.'}</p>}
        </Step>
        {number !== null ? <Step last mark={<Mark s="ready" />} title="Pull request" note={`#${number} is open, and shows your new commit by itself`}><div className="ov-acts"><B h={30} icon="eye" onClick={() => go({ at: 'pull', project: task.project, number })}>Open #{number}</B>{on?.url && <B k="gho" h={30} icon="external-link" onClick={() => visit(on.url!)}>Open on GitHub</B>}</div></Step>
          : <Step last mark={<Dot />} title="Pull request" note="opens after the push" act={<>{(mine.title !== undefined || mine.text || mine.form !== undefined) && <B k="gho" h={28} icon="undo-2" onClick={() => { const was = mine; save({ title: undefined, text: undefined, form: undefined }); say('Written again from the changes', { undo: () => save(was) }) }}>Write again</B>}<B k="gho" h={28} icon={see ? 'pencil' : 'eye'} aria-pressed={see} onClick={() => setSee(!see)}>{see ? 'Change it' : 'See what is posted'}</B></>}>
            {!d ? <div className="gh-load"><i style={{ width: '50%' }} /><i style={{ width: '80%' }} /></div> : see ? <pre className="gh-posted" tabIndex={0}><b>{title}</b>{'\n\n'}<Linked text={posted || 'No text.'} /></pre> : <>
              <Grow big value={title} label="Title" hint="What it does, in one line" set={(title) => save({ title })} />
              <div className="gh-text">{text.map((x, i) => <div key={i}><Grow value={x.text} label={`Part ${i + 1} of the text`} hint="" set={(t) => save({ text: text.map((y, n) => (n === i ? { ...y, text: t } : y)) })} /><small title={x.from}><GhIcon n={/message/.test(x.from) ? 'log' : 'label'} z={13} />{x.from}</small><B k="gho" h={24} icon="x" lab={`Leave part ${i + 1} out`} onClick={() => { const was = text; save({ text: text.filter((_, n) => n !== i) }); say('Left out', { undo: () => save({ text: was }) }) }} /></div>)}
                <B k="gho" h={28} icon="plus" onClick={() => save({ text: [...text, { text: '', from: 'you' }] })}>Add something</B></div>
              {form !== null && <div className="gh-text form"><h4>The form of this project<small>your words come under its first heading</small></h4><Grow mono value={form} label="The form of this project" hint="" set={(form) => save({ form })} /></div>}
            </>}
            <label className="gh-row"><span>Into</span><Icon n="git-branch" z={15} /><input className="mono" size={Math.max(8, into.length)} value={into} spellCheck={false} aria-label="Into which branch" onChange={(e) => save({ into: e.target.value.trim() })} /><small>in {d?.repo}</small></label>
            <div className="gh-row"><span>Reviewers</span><People all={d?.people ?? []} on={mine.people} set={(people) => save({ people })} /></div>
            <div className="gh-row"><span>Start as</span><StartAs draft={mine.draft} set={(draft) => save({ draft })} /><small>{mine.draft ? 'Nobody is asked to look yet' : mine.people.length ? `GitHub tells ${mine.people.length === 1 ? person(mine.people[0]) : `${mine.people.length} people`} as soon as it opens` : 'Others can review it at once'}</small></div>
            {d?.has_ci && <div className="gh-row"><span>CI</span><small>Runs on GitHub after the push. A result comes back here</small></div>}
          </Step>}
        {small && side}
      </div></Over></div></div></div>
    <footer className="bar"><B k="gho" icon="message-square" onClick={() => go({ at: 'chat', task: task.id })}>{medium() ? 'Chat' : 'Back to the chat'}</B><span className="gap" />{!small && <small>{sent ? `Everything is in #${number}` : why || 'Everything here is saved if you leave'}</small>}
      {sent ? <B k="pri" icon="eye" onClick={() => go({ at: 'pull', project: task.project, number: number! })}>Open #{number}</B> : <B k="pri" off={why !== null || working || !!theirs} title={why || `Goes to ${d?.branch_repo}, branch ${branch}`} keys={medium() ? undefined : 'Ctrl Enter'} onClick={late(() => void send())}><GhIcon n={number === null ? 'pull' : 'push'} z={14} />{working ? (number === null ? 'Opening' : 'Pushing') : label}</B>}</footer>
    <ConnectHost />
  </div>
}
const nextName = (b: string) => { const m = /^(.*)-(\d+)$/.exec(b); return m ? `${m[1]}-${+m[2] + 1}` : `${b}-2` }
const Dot = () => <svg aria-hidden className="i" width="14rem" height="14rem" viewBox="0 0 14 14" fill="none"><circle cx="7" cy="7" r="5.4" stroke="var(--chk)" strokeWidth="1.3" /></svg>
const Step = ({ mark, title, note, act, last, children }: { mark: ReactNode; title: string; note: string; act?: ReactNode; last?: boolean; children?: ReactNode }) => <section className={cx('gh-step', last && 'last')}><span className="gh-step-m">{mark}</span><header><h3>{title}</h3><small>{note}</small><span className="gap" />{act}</header><div className="gh-step-b">{children}</div></section>
/// A field as high as its words.
const Grow = ({ value, label, hint, set, mono, big, off }: { value: string; label: string; hint: string; set: (v: string) => void; mono?: boolean; big?: boolean; off?: boolean }) => <textarea rows={1} dir="auto" className={cx('gh-grow', mono && 'mono', big && 'big')} value={value} aria-label={label} placeholder={hint} disabled={off} spellCheck={!mono} onChange={(e) => set(big ? e.target.value.replace(/\n/g, ' ') : e.target.value)} onKeyDown={(e) => { if (big && e.key === 'Enter' && !e.ctrlKey) e.preventDefault() }} />
/// Two lines that split, and the same work in one line. Says the same as the words next to it.
const Graph = ({ who }: { who: string }) => <svg className="gh-graph" aria-hidden viewBox="0 0 290 78" width="290rem" height="78rem" fill="none"><g stroke="var(--q)" strokeWidth="2"><path d="M14 45h18c14 0 10-16 26-16h20M32 45c14 0 10 18 26 18h20" /><path d="M188 45h92" /><path d="M130 45h16m-5-5l5 5-5 5" stroke="var(--d)" strokeWidth="1.6" /></g>
  <g fill="var(--d)"><circle cx="12" cy="45" r="4.5" /><circle cx="80" cy="29" r="4.5" /><circle cx="186" cy="45" r="4.5" /><circle cx="232" cy="45" r="4.5" /></g><g fill="var(--ion)"><circle cx="80" cy="63" r="4.5" /><circle cx="280" cy="45" r="4.5" /></g>
  <g fill="var(--s)" fontSize="11.5"><text x="8" y="10" fill="var(--d)">Now</text><text x="182" y="10" fill="var(--d)">After</text><text x="91" y="33">{who.slice(0, 9)}</text><text x="91" y="67">You</text><text x="232" y="66" textAnchor="middle">{who.slice(0, 9)}</text><text x="280" y="66" textAnchor="middle">You</text></g></svg>
function People({ all, on, set }: { all: string[]; on: string[]; set: (p: string[]) => void }) {
  const [open, setOpen] = useState(false), rest = all.filter((p) => !on.includes(p))
  return <span className="gh-ppl">{on.map((p) => <span key={p} className="gh-by"><Who who={p} /><b>{person(p)}</b><B k="gho" h={24} icon="x" lab={`Don’t ask ${person(p)}`} onClick={() => set(on.filter((x) => x !== p))} /></span>)}
    {rest.length > 0 ? <span className="drop"><B k="gho" h={28} icon="plus" aria-haspopup="menu" aria-expanded={open} data-opens={open ? 'on' : undefined} onClick={() => setOpen(!open)}>Add</B>{open && <Menu label="Reviewers" close={() => setOpen(false)} items={rest.map((p) => ({ t: person(p), lead: <Who who={p} />, do: () => set([...on, p]) }))} />}</span> : !on.length && <small>Nobody else works in this repository</small>}</span>
}
function StartAs({ draft, set }: { draft: boolean; set: (d: boolean) => void }) {
  const [open, setOpen] = useState(false), words = (d: boolean) => (d ? 'Draft' : 'Ready for review')
  return <span className="drop"><Pick aria-haspopup="menu" aria-expanded={open} data-opens={open ? 'on' : undefined} aria-label={`Start as: ${words(draft)}`} onClick={() => setOpen(!open)}>{words(draft)}</Pick>{open && <Menu label="Start as" close={() => setOpen(false)} items={[false, true].map((d) => ({ t: words(d), sub: d ? 'Others see it, but nobody is asked yet' : 'The people you chose are asked to look', radio: true, on: d === draft, do: () => set(d) }))} />}</span>
}
