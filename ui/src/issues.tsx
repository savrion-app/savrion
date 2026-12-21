import './overview.css'
import { issueScope, issueRevision, matchesIssue, classify } from './issue-review'
import { type KeyboardEvent as Key, memo, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { useOnce } from './ask'
import { type Choice, ModelMenu } from './composer'
import { icons, ModeMenu } from './mode'
import { TitleBar } from './frame'
import { ConnectHost } from './ghconnect'
import { Find, GhIcon, GhLogo, Nothing, Open, Troubles, useGate, Views, visit, Who } from './ghkit'
import { Quoted, startTask, useChoice, useQuote } from './ghstart'
import { hubs, issuesOf, person, post, read, readable, shownProjects, taskOf, useFresh, useIssue } from './github'
import { AgentLogo, ago, B, clock, count, cx, Dialog, Icon, Mark, Menu, type MenuItem, Pick, signOf } from './kit/kit'
import { Markdown } from './md'
import { ovOnly } from './nav'
import { Gate } from './pulls'
import { shownText } from './shown'
import { agentName, keep, modelLabel, sAny, settingName, Signal, useSignal, useWorld, world } from './store'
import type { GitHub, GitHubPart, Id, Issue, Task } from './types'
import { go, layerOpen, medium, openTask, say, useUi } from './ui'

/// Issues: the list on the left, the one you read on the right, and below it what has to be true when it's done. From there a task
/// starts. Nothing of that reaches GitHub.

type Order = 'new' | 'old' | 'talked'
const mem = { find: '', label: null as string | null, order: 'new' as Order, at: null as string | null, top: 0, more: 0, write: false, page: new Map<Id, number>() }, sMem = new Signal()
const put = (m: Partial<typeof mem>) => { Object.assign(mem, m); sMem.fire() }
type Line = { g: GitHub; i: Issue; t?: Task }
const key = (l: Line) => `${l.g.project} ${l.i.number}`, PAGE = 100, finder: { f?: () => void } = {}
export const showIssue = (project: Id, number: number) => { put({ at: `${project} ${number}` }); go({ at: 'issues' }) }
const stateName = { starting: 'Working', working: 'Working', question: 'Asks you', stopped: 'Paused', failed: 'Failed', ready: 'Ready', answered: 'Answered', done: 'Answered', merging: 'Merging', merged: 'Merged' } as const
const day = new Intl.DateTimeFormat('en', { day: 'numeric', month: 'long' })
const long = (at: string) => { const a = ago(at); return a === 'now' ? 'just now' : /d$/.test(a) ? count(parseInt(a), 'day') : a }

function lists(): { mine: Line[]; free: Line[]; busy: Line[]; others: Line[]; labels: string[] } {
  // A link to an issue is as good as its number.
  const link = /^https:\/\/github\.com\/([\w.-]+\/[\w.-]+)\/issues\/(\d+)/i.exec(mem.find.trim()), q = link ? link[2] : mem.find.trim().toLowerCase().replace(/^#/, '')
  const all = issuesOf(shownProjects()), labels = [...new Set(all.flatMap((x) => x.i.labels))].sort((a, b) => a.localeCompare(b))
  const some = all.filter(({ g, i }) => (!mem.label || i.labels.includes(mem.label)) && (!q || (`${i.number}` === q && (!link || g.repo?.toLowerCase() === link[1].toLowerCase())) || (!link && `${i.title} ${i.author} ${i.labels.join(' ')}`.toLowerCase().includes(q))))
    .map(({ g, i }): Line => { const t = taskOf(g.project, i.number, true); return { g, i, t: t?.github?.repo === g.repo ? t : undefined } }).sort((a, b) => (mem.order === 'old' ? a.i.opened.localeCompare(b.i.opened) : mem.order === 'talked' ? b.i.updated.localeCompare(a.i.updated) : b.i.opened.localeCompare(a.i.opened)))
  return { busy: some.filter((l) => l.t && l.t.state !== 'merged'), mine: some.filter((l) => !(l.t && l.t.state !== 'merged') && l.i.mine), free: some.filter((l) => !(l.t && l.t.state !== 'merged') && !l.i.mine && !l.i.people.length), others: some.filter((l) => !(l.t && l.t.state !== 'merged') && !l.i.mine && l.i.people.length > 0), labels }
}
const Row = memo(({ l, on, many, pick }: { l: Line; on: boolean; many: boolean; pick: (l: Line) => void }) => {
  const t = shownText(l.i.title), p = shownText(world.projects.get(l.g.project)?.name ?? '')
  return <button type="button" className={cx('is-l', on && 'on')} data-key={key(l)} aria-current={on || undefined} title={t} tabIndex={on ? 0 : -1} onClick={() => pick(l)}>
    <GhLogo z={15} /><span dir="auto">{t}</span><small title={`${p} #${l.i.number}`}>{many ? `${p} #${l.i.number}` : `#${l.i.number}`}</small>
    {l.t && l.t.state !== 'merged' ? <em><Mark s={signOf(l.t.state)} />{stateName[l.t.state]}</em> : <em className="dim" title={clock(l.i.opened)}>{long(l.i.opened)}</em>}</button>
})
function Choose({ lab, text, items }: { lab: string; text: string; items: MenuItem[] }) {
  const [open, set] = useState(false)
  return <span className="drop down"><Pick aria-label={`${lab}: ${text}`} aria-haspopup="menu" aria-expanded={open} data-opens={open ? 'on' : undefined} onClick={() => set(!open)}>{text}</Pick>{open && <Menu label={lab} items={items} close={() => set(false)} />}</span>
}

export function IssuesBar() { useSignal(sMem); useUi(); const can = shownProjects().some((p) => hubs.get(p)?.repo); return <TitleBar right={can && <B k="gho" icon="plus" lab={medium() ? 'New issue' : undefined} onClick={() => put({ write: true })}>{medium() ? undefined : 'New issue'}</B>}><Views on="issues" /></TitleBar> }
export function Issues() {
  const w = useWorld(); useSignal(sMem); useSignal(sAny); useUi(); const { busy, again } = useFresh('issues'), [back, setBack] = useState(!mem.at), list = useRef<HTMLDivElement>(null), small = medium()
  const only = shownProjects(), all = lists(), { labels } = all, groups = ([['Assigned to you', all.mine], ['Nobody is on it', all.free], ['Someone else is on it', all.others], ['Already has a task', all.busy]] as const).filter(([, l]) => l.length), flat = groups.flatMap(([, l]) => l), shows = flat.slice(0, PAGE + mem.more)
  const gate = useGate(busy, (id) => !!hubs.get(id)?.issues_at), when = only.map((id) => hubs.get(id)?.issues_at).filter((x): x is string => !!x).sort()[0] ?? null
  const cur = flat.find((l) => key(l) === mem.at) ?? (small ? undefined : flat[0]), many = only.filter((id) => hubs.get(id)?.repo).length > 1
  useLayoutEffect(() => { const b = list.current; if (b) b.scrollTop = mem.top; return () => { if (b) mem.top = b.scrollTop } }, [gate])
  const pick = useRef((l: Line) => { put({ at: key(l) }); setBack(false) }).current
  const move = (d: number) => { const i = cur ? shows.indexOf(cur) : -1, n = shows[Math.max(0, Math.min(shows.length - 1, i + d))]; if (n) { put({ at: key(n) }); requestAnimationFrame(() => { const el = list.current?.querySelector<HTMLElement>(`[data-key="${CSS.escape(key(n))}"]`); el?.scrollIntoView({ block: 'nearest' }); if (list.current?.contains(document.activeElement) && document.activeElement?.tagName !== 'INPUT') el?.focus({ preventScroll: true }) }) } }
  const arrows = (e: Key) => { const d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0; if (d) { e.preventDefault(); move(d) } }
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      if (layerOpen() || e.ctrlKey || e.metaKey || e.altKey || (e.target as Element).closest?.('input,textarea,[contenteditable]')) return
      const k = e.key.toLowerCase()
      if (k === 'j' || k === 'k') move(k === 'j' ? 1 : -1); else if (k === '/') finder.f?.(); else if (k === 'escape' && small && !back) setBack(true); else if (k === 'escape' && (mem.find || mem.label)) put({ find: '', label: null }); else if (k === 'escape' && ovOnly.id) ovOnly.set(null); else return
      e.preventDefault(); e.stopPropagation()
    }
    addEventListener('keydown', on, true); return () => removeEventListener('keydown', on, true)
  })
  const more = only.filter((id) => hubs.get(id)?.more_issues), left = !small || back, right = !small || !back
  const older = () => Promise.all(more.map((id) => { const n = (mem.page.get(id) ?? 1) + 1; mem.page.set(id, n); return read(id, 'issues', 'looked', n) }))
  const orders: Record<Order, string> = { new: 'Newest first', old: 'Oldest first', talked: 'Last changed first' }, project = ovOnly.id ? w.projects.get(ovOnly.id) : undefined
  const none = <Nothing icon={<GhIcon n="issue" z={26} className="grn" />} title="No open issues" text="When someone reports something on GitHub, it comes here. You can start a task on it.">{only.some((id) => hubs.get(id)?.repo) && <B h={34} icon="plus" onClick={() => put({ write: true })}>New issue</B>}</Nothing>
  if (gate) return <div className="ov gh" data-part="chat"><div className="ov-in"><Gate gate={gate} what="issues" again={again} /></div><ConnectHost />{mem.write && <Write />}</div>
  // Nothing is open and nothing is searched for: one calm page, without an order to choose or an empty half.
  if (!flat.length && !mem.find && !mem.label && !project && !more.length) return <div className="ov gh" data-part="chat"><div className="ov-in"><Troubles again={again} at={when} />{none}</div><ConnectHost />{mem.write && <Write />}</div>
  return <div className="iss">
    {left && <div className="is-a" data-part="panel">
      <div className="is-s"><Find value={mem.find} set={(find) => put({ find, more: 0 })} hint="Search issues, or paste a link" of={finder} /></div>
      <div className="is-f">
        {w.projects.size > 1 && <Choose lab="Project" text={project ? shownText(project.name) : 'All projects'} items={[{ t: 'All projects', radio: true, on: !project, do: () => ovOnly.set(null) }, null, ...[...w.projects.values()].filter((p) => hubs.get(p.id)?.repo).map((p) => ({ t: shownText(p.name), radio: true, on: p === project, do: () => ovOnly.set(p.id) }))]} />}
        {labels.length > 0 && <Choose lab="Label" text={mem.label ? shownText(mem.label) : 'Any label'} items={[{ t: 'Any label', radio: true, on: !mem.label, do: () => put({ label: null }) }, null, ...labels.map((l) => ({ t: shownText(l), radio: true, on: l === mem.label, do: () => put({ label: l }) }))]} />}
        <span className="gap" /><Choose lab="Order" text={orders[mem.order]} items={(Object.keys(orders) as Order[]).map((o) => ({ t: orders[o], radio: true, on: o === mem.order, do: () => put({ order: o }) }))} /></div>
      <div className="is-t"><Troubles again={again} at={when} /></div>
      <div className="scroll is-r" ref={list} role="group" aria-label="Issues" tabIndex={-1} onKeyDown={arrows}>
        {groups.map(([title, l]) => { const part = l.filter((x) => shows.includes(x)); return part.length > 0 && <section key={title}><h2 className="ov-h"><span>{title}</span><em>{l.length}</em></h2>{part.map((x) => <Row key={key(x)} l={x} on={x === cur} many={many} pick={pick} />)}</section> })}
        {!flat.length && (mem.find || mem.label ? <div className="ov-none"><span>Nothing found{mem.find && ` for “${mem.find}”`}.</span><B k="gho" h={30} onClick={() => put({ find: '', label: null })}>Show all</B></div> : none)}
        {(flat.length > shows.length || more.length > 0) && <B k="gho" h={30} className="is-m" onClick={() => { put({ more: mem.more + PAGE }); if (flat.length <= shows.length + PAGE) void older() }}>Show more</B>}
      </div></div>}
    {right && (cur ? <Read key={issueScope(cur.g, cur.i)} l={cur} back={small ? () => setBack(true) : undefined} /> : <div className="is-b" data-part="chat">{small && <B k="gho" icon="arrow-left" onClick={() => setBack(true)}>All issues</B>}</div>)}
    <ConnectHost />{mem.write && <Write />}
  </div>
}

/// `was`: how it stands in the issue, for a point that came from there.
type Point = { id: number; text: string; was?: string }
const unsaved = new Map<string, Point[]>()
function Read({ l, back }: { l: Line; back?: () => void }) {
  const { g, i, t } = l, { page, problem, again, revision } = useIssue(g.project, i.number), [c, set] = useChoice(), [open, setOpen] = useState<'mode' | 'model' | null>(null), [quoted, setQuoted] = useState(false), [working, once] = useOnce()
  const k = 'issue:v2:' + issueScope(g, i)
  const [legacy] = useState(() => keep.get<Point[] | null>(`issue:${g.project}:${i.number}`, null))
  const [points, setPoints] = useState<Point[] | null>(() => unsaved.get(k) ?? keep.get<Point[] | null>(k, null)), focusNew = useRef(false), list = useRef<HTMLDivElement>(null), p = world.projects.get(g.project), title = shownText(i.title)
  // Only what the issue itself has as a list. What you changed stays until the task starts.
  const now = points ?? page?.points.map((text, n) => ({ id: n, text, was: text })) ?? []
  const change = (n: Point[]) => {
    setPoints(n)
    if (keep.set(k, n)) unsaved.delete(k)
    else { unsaved.set(k, n); say('Points are only saved in this window. Copy them before closing.', { bad: true }) }
  }
  const { picked, yours, removed, rewritten } = classify(now, page?.points ?? [])
  const [approved, approve] = useState(''), review = JSON.stringify([revision, now])
  const needs = rewritten && approved !== review
  const add = () => {
    // A previous visit may already have saved custom points in this list.
    const id = now.reduce((next, point) => Math.max(next, point.id + 1), 1000)
    focusNew.current = true
    change([...now, { id, text: '' }])
  }
  useLayoutEffect(() => {
    if (!focusNew.current) return
    focusNew.current = false
    list.current?.querySelectorAll('textarea').item(points!.length - 1)?.focus()
  }, [points])
  const [part, setPart] = useState<GitHubPart | null>(null), selection = JSON.stringify(picked)
  const requested = part?.is === 'issue' && JSON.stringify(part.picked) === selection ? part : null
  const { quote, problem: quoteProblem } = useQuote(g.project, page && !removed ? requested : null, revision), n = page?.comments.length ?? i.comments, into = p?.base ?? 'main'
  // What goes along is written down a moment after you stop typing, so that it's there when you press Start.
  useEffect(() => { const x = setTimeout(() => setPart({ is: 'issue', number: i.number, picked }), part ? 400 : 0); return () => clearTimeout(x) }, [selection])
  const start = () => {
    const current = hubs.get(g.project)
    if (!revision || !page || current?.problem || revision !== issueRevision(current, i.number) || !matchesIssue(current, i.number, page)) { say('Refresh the issue and check the GitHub account first.', { bad: true }); return }
    if (needs || removed || !quote || !requested) { say('Check the points and wait for the GitHub quote.', { bad: true }); return }
    // Rejected keyboard submissions must not lock the next approved click.
    once(async () => {
      const text = `Solve issue #${i.number}.${picked.length ? ` It’s done when ${picked.length === 1 ? 'the point I picked from it is' : `the ${picked.length} points I picked from it are`} true.` : ''}${yours.length ? `\n\n${picked.length ? 'And also' : 'Done'} when:\n${yours.map((x) => `- ${x}`).join('\n')}` : ''}`
      if (await startTask({ project: g.project, number: i.number, pull: false, title: i.title }, c, text, quote.path, [])) {
        if (JSON.stringify(unsaved.get(k) ?? keep.get(k, null)) === JSON.stringify(points) && keep.set(k, null)) unsaved.delete(k)
      }
    })
  }
  const said = page ? [{ id: 'text', author: page.issue.author, at: page.issue.opened, text: page.text }, ...page.comments] : []
  return <div className="is-b" data-part="chat">
    <header>{back && <B k="gho" icon="arrow-left" lab="Back to the list, Esc" onClick={back} />}<h2 dir="auto">{title}</h2><Open url={i.url} lab={medium()} /></header>
    <p className="is-n"><GhLogo z={14} /><span>#{i.number} in {shownText(p?.name ?? g.repo ?? '')}</span>{i.labels.map((x) => <span key={x} className="gh-label">{shownText(x)}</span>)}<span>{count(n, 'comment')}</span>{!i.mine && i.people.length > 0 && <span>{i.people.map(person).join(', ')} {i.people.length === 1 ? 'is' : 'are'} on it</span>}</p>
    <div className="scroll is-x" tabIndex={-1}>
      {problem && !page && <div className="ov-none" role="alert"><Mark s="warn" /><span>{problem.text}</span><B k="gho" h={26} onClick={() => void again()}>Try now</B></div>}
      {!page && !problem && <div className="gh-load" role="status" aria-label="Asking GitHub"><i style={{ width: '70%' }} /><i style={{ width: '55%' }} /></div>}
      {said.map((x) => <article key={x.id} className="gh-said"><Who who={x.author} z={20} /><div><h3><b>{x.author === g.me ? 'You' : person(x.author)}</b><small title={clock(x.at)}>{day.format(new Date(x.at))}</small></h3>{readable(x.text) ? <Markdown text={readable(x.text)} /> : <p className="dim">Wrote nothing with it.</p>}</div></article>)}
      {page?.more && <p className="is-more"><span>There are more comments on GitHub.</span><B k="gho" h={26} onClick={() => visit(i.url)}>Read them there</B></p>}
    </div>
    {t && t.state !== 'merged' ? <div className="is-c has"><Mark s={signOf(t.state)} /><span><b dir="auto">{t.title}</b><small>{agentName(t.agent)} has a task on this. {stateName[t.state]}</small></span><B k="pri" h={30} icon="message-square" onClick={() => openTask(t)}>Go to its task</B></div>
      : !page ? null : <form className="is-c" aria-label="Start a task on this issue" onSubmit={(e) => { e.preventDefault(); start() }}>
        <h3>Done when<small>{page?.points.length ? 'taken from the issue, change what you like' : 'optional, the agent checks itself against it'}</small></h3>
        <div className="is-p" ref={list}>{now.map((x, n) => <div key={x.id}><i aria-hidden /><textarea rows={1} dir="auto" value={x.text} aria-label={`Point ${n + 1}`} placeholder="What has to be true" onChange={(e) => change(now.map((y) => (y.id === x.id ? { ...y, text: e.target.value } : y)))}
          onKeyDown={(e) => { if (e.nativeEvent.isComposing) return; if (e.key === 'Enter') { e.preventDefault(); if (e.ctrlKey) start(); else if (x.text.trim()) add() } else if (e.key === 'Backspace' && !x.text) { e.preventDefault(); change(now.filter((y) => y.id !== x.id)) } }} /><B k="gho" h={26} icon="x" lab={`Remove point ${n + 1}`} onClick={() => { const was = now; change(now.filter((y) => y.id !== x.id)); say('Point removed', { undo: () => change(was), as: 'point' }) }} /></div>)}
          <B k="gho" h={28} icon="plus" className="is-add" onClick={add}>Add one</B></div>
        {!!legacy?.length && <details><summary>Older local points from an unknown account or repository</summary><pre>{legacy.map(x => x.text).join('\n')}</pre></details>}
        {removed && <p role="alert">Some points changed on GitHub. Remove or rewrite them before starting.</p>}
        {rewritten && <label><input type="checkbox" checked={!needs} onChange={(e) => approve(e.target.checked ? review : '')} /> Send edited GitHub points as my instructions</label>}
        <Quoted quote={quote} problem={quoteProblem} open={quoted} set={setQuoted} who={agentName(c.agent)} />
        <p className="is-w">Nothing is posted on GitHub. If you merge it there, #{i.number} closes.</p>
        <div className="is-g"><span className="gh-from"><Icon n="git-branch" z={14} />from {into}</span>
          <span className="drop"><Pick lead={<AgentLogo a={c.agent} z={14} />} aria-haspopup="dialog" aria-expanded={open === 'model'} data-opens={open === 'model' ? 'on' : undefined} aria-label={`Model: ${modelLabel(c.agent, c.model, c.effort)}`} onClick={() => setOpen(open === 'model' ? null : 'model')}>{modelLabel(c.agent, c.model, c.effort)}</Pick>{open === 'model' && <ModelMenu value={c} fixed={false} set={set} close={() => setOpen(null)} />}</span>
          <span className="drop"><Pick lead={<Icon n={icons[c.setting]} z={14} />} aria-haspopup="menu" aria-expanded={open === 'mode'} data-opens={open === 'mode' ? 'on' : undefined} aria-label={`Setting: ${settingName[c.setting]}`} onClick={() => setOpen(open === 'mode' ? null : 'mode')}>{settingName[c.setting]}</Pick>{open === 'mode' && <ModeMenu value={c.setting} agent={agentName(c.agent)} set={(setting: Choice['setting']) => set({ setting })} close={() => setOpen(null)} />}</span>
          <span className="gap" /><B k="pri" h={30} icon="play" off={working || !page || !!g.problem || removed || needs || !quote} keys="Ctrl Enter" onClick={start}>Start task</B></div>
      </form>}
  </div>
}

/// A new issue. The button says where it goes, and nothing goes before it.
function Write() {
  const w = useWorld(), able = [...w.projects.values()].filter((p) => hubs.get(p.id)?.repo).sort((a, b) => b.used.localeCompare(a.used)), was = keep.get('new-issue', { title: '', text: '' })
  const [pid, setPid] = useState(ovOnly.id && able.some((p) => p.id === ovOnly.id) ? ovOnly.id : able[0]?.id ?? ''), [x, set] = useState(was), [working, once] = useOnce(), g = hubs.get(pid), close = () => put({ write: false })
  const change = (n: typeof x) => { set(n); keep.set('new-issue', n.title || n.text ? n : null) }
  const send = () => once(async () => { if (!g?.repo || !x.title.trim()) return; const r = await post(pid, g.repo, { is: 'issue', title: x.title.trim(), text: x.text }, 'The issue is on GitHub'); if (!r) return; keep.set('new-issue', null); close(); await read(pid, 'issues', 'again'); if (r.number) put({ at: `${pid} ${r.number}` }) })
  return <Dialog label="New issue" className="gh-s gh-w" close={close}>
    <h2>New issue</h2>
    {able.length > 1 && <p className="gh-w-p">In <Choose lab="Project" text={shownText(w.projects.get(pid)?.name ?? '')} items={able.map((p) => ({ t: shownText(p.name), sub: hubs.get(p.id)!.repo, radio: true, on: p.id === pid, do: () => setPid(p.id) }))} /></p>}
    <input data-first dir="auto" className="gh-in" value={x.title} placeholder="What is wrong, or what is missing" aria-label="Title" onChange={(e) => change({ ...x, title: e.target.value })} onKeyDown={(e) => { if (e.key === 'Enter' && e.ctrlKey) send() }} />
    <textarea dir="auto" className="gh-in" rows={6} value={x.text} placeholder="How do you see it? What did you expect?" aria-label="Text" onChange={(e) => change({ ...x, text: e.target.value })} onKeyDown={(e) => { if (e.key === 'Enter' && e.ctrlKey) { e.preventDefault(); send() } }} />
    <div className="acts"><small>{g?.repo ? `Goes to ${g.repo} as ${g.me ?? 'you'}` : ''}</small><B k="gho" h={32} keys="Esc" onClick={close}>Later</B><B k="pri" h={32} off={!x.title.trim() || working || !g?.repo} keys="Ctrl Enter" onClick={send}>{working ? 'Posting' : 'Post it on GitHub'}</B></div></Dialog>
}
