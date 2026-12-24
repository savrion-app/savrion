import { type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { useOnce } from './ask'
import { Diff, Lines } from './diff'
import { TitleBar } from './frame'
import { ConnectHost } from './ghconnect'
import { CiMark, GhIcon, Nothing, Open, Risk, visit, Who } from './ghkit'
import { agentNow, begin, BeginHost, solvePull } from './ghstart'
import { bad, hubs, canMerge, canWait, listOf, merge, names, person, post, pullScope, readable, runsNow, shownProjects, taskOf, undoPull, unread, useHubs, usePull, wayName, wayOf } from './github'
import { B, clock, count, cx, Dialog, Icon, Mark, Menu, took } from './kit/kit'
import { base, dir, Over, Pm } from './kit/more'
import { longDay } from './times'
import { Linked } from './linked'
import { Markdown } from './md'
import { type ChangePull, PullChange, reviewTarget } from './pull-change'
import { exactPull } from './pull-guard'
import { MergeSays, onCheck, onTask, pullItems } from './pulls'
import { Path } from './row-tools'
import { shown, shownName, shownText } from './shown'
import { agentName, ask, keep, sAny, useSignal, world } from './store'
import { keyOf } from './theme'
import type { Ci, CiWhy, GitHub, Id, LineComment, MergeWay, Problem, Pull, PullFile, PullPage, ReviewKind, Said, Talk } from './types'
import { act, go, layerOpen, medium, openTask, say, scale, speak, step, sView, tight, useUi } from './ui'

/// One pull request: what matters most to read, what CI says, what others wrote, and your answer. Everything you write stays here
/// until you press a button that says where it goes.

/// A comment of yours on a line. `code` is that line as you saw it: when it changes, the comment isn't posted on something else.
type Own = { id: number; file: string; line: number; old: boolean; code: string; text: string; open: boolean }
type Mine = { lines: Own[]; text: string }
const none: Mine = { lines: [], text: '' }
const find = (d: Diff, line: number, old: boolean) => d.num.findIndex((n, i) => n === line && d.sign[i] !== '@' && (d.sign[i] === '-') === old)
const diffs = new WeakMap<PullFile, Diff>()
const diffOf = (f: PullFile) => { if (f.diff === null) return null; let d = diffs.get(f); if (!d) diffs.set(f, (d = new Diff(f.diff, f.change.path))); return d }
const lost = (page: PullPage, c: Own) => { const f = page.files.find((x) => x.change.path === c.file), d = f && diffOf(f), i = d ? find(d, c.line, c.old) : -1; return i < 0 || d!.text[i] !== c.code }
const when = (at: string) => (new Date(at).toDateString() === new Date().toDateString() ? clock(at) : longDay(new Date(at)))
const ranFor = (c: Ci) => (c.state === 'running' ? 'runs' : c.state === 'waiting' ? 'waits' : c.state === 'skipped' ? 'skipped' : c.began && c.ended ? took(Date.parse(c.ended) - Date.parse(c.began)) : '')
const short = (t: string, n = 44) => (t.length > n ? t.slice(0, n - 1).trimEnd() + '…' : t)

export function PullBar({ project, number }: { project: Id; number: number }) {
  useHubs(); useSignal(sAny); const { pull: p, hub: g, page, problem, again } = usePull(project, number), [menu, setMenu] = useState(false), name = shownText(world.projects.get(project)?.name ?? '')
  const [change, setChange] = useState<ChangePull | null>(null)
  useLayoutEffect(() => {
    if (change && (change.reviewed.project !== project || change.reviewed.number !== number ||
      change.reviewed.repo !== g?.repo || change.reviewed.me !== g?.me || change.revision !== sView.get())) setChange(null)
  }, [change, project, number, g?.repo, g?.me])
  const reviewed = page && g && !problem ? reviewTarget(g, page) : null
  const items = g && p ? pullItems(g, p).slice(1) : []
  if (reviewed) items.push(null,
    { t: 'Draft changes', icon: 'square-pen', do: () => setChange({ action: 'edit', reviewed, revision: sView.get() }) },
    { t: 'Close on GitHub…', icon: 'external-link', do: () => setChange({ action: 'close', reviewed, revision: sView.get() }) })
  const next = listOf(shownProjects()).you.find((r) => !(r.g.project === project && r.p.number === number)), small = medium()
  return <><TitleBar right={<>
    {next && <B k="gho" icon="arrow-down" lab={small ? 'Next that needs you' : undefined} onClick={() => go({ at: 'pull', project: next.g.project, number: next.p.number })}>{small ? undefined : 'Next that needs you'}</B>}
    {g && p && p.number === number && exactPull(g, p) && <Open url={p.url} lab={small} />}
    {p && g && <span className="drop down"><B k="gho" icon="ellipsis" lab="More for this pull request" aria-haspopup="menu" aria-expanded={menu} data-opens={menu ? 'on' : undefined} onClick={() => setMenu(!menu)} />{menu && <Menu className="end" label="This pull request" items={items} close={() => setMenu(false)} />}</span>}
  </>}>
    <B k="gho" icon="arrow-left" lab={`Back, ${keyOf('back')}`} onClick={() => step(-1)} /><h1 dir="auto" title={p ? shownText(p.title) : undefined}>{p ? shownText(p.title) : `#${number}`}</h1><small title={`${name} #${number}`}>{name} #{number}</small>
  </TitleBar>
    {change && change.reviewed.project === project && change.reviewed.number === number && change.reviewed.me === g?.me && change.reviewed.repo === g.repo && <PullChange change={change} close={() => setChange(null)} refresh={() => void again()} />}
  </>
}

export function PullView({ project, number }: { project: Id; number: number }) {
  const { page, pull, hub, problem, again } = usePull(project, number)
  if (page && pull && hub && hub.me?.trim() && exactPull(hub, pull)) return <Whole key={pullScope(project, number, hub)} page={page} p={pull} g={hub} problem={problem} again={() => void again()} />
  if (page && !problem) return <div className="ov gh"><Nothing icon={<GhIcon n="pull" z={26} />} title="Check the repository and GitHub account" text="The destination of this review couldn’t be confirmed."><B h={34} onClick={() => void again()}>Try again</B></Nothing><ConnectHost /></div>
  if (problem) return <div className="ov gh" data-part="chat"><Nothing icon={<GhIcon n="pull" z={26} />} title={`#${number} can’t be shown`} text={problem.text}><B h={34} onClick={() => void again()}>Try now</B></Nothing><ConnectHost /></div>
  return <div className="ov gh" data-part="chat"><div className="gh-load" role="status" aria-label="Asking GitHub"><i style={{ width: '40%' }} /><i style={{ width: '65%' }} /><i style={{ width: '52%' }} /></div></div>
}

/// The commit of each pull request that you looked at. The page reads itself again, and a click is never for commits that came in by that.
const looked = new Map<string, string>()

// A failed local write must not lose a draft when switching accounts in this window.
type LocalReview = Mine | string | null
const unsaved = new Map<string, { value: LocalReview; disk: string | null | undefined }>()
const sending = new Map<string, { edited: boolean }>()
const settled = new Map<string, () => void>()
function disk(key: string) {
  try { return localStorage.getItem(key) } catch { return undefined }
}
function saved<T extends Mine | string>(key: string, empty: T): T {
  const local = unsaved.get(key)
  return local ? (local.value ?? empty) as T : keep.get(key, empty)
}
function remember(key: string, value: LocalReview) {
  const pending = sending.get(key)
  if (pending) pending.edited = true
  if (keep.set(key, value)) { unsaved.delete(key); return }
  if (!unsaved.has(key)) say('Couldn’t save your draft on disk. Keep this window open.', { bad: true })
  unsaved.set(key, { value, disk: disk(key) })
}
// A change of account can remount the same editor before the original answer arrives.
function useReviewDraft<T extends Mine | string>(key: string, empty: T) {
  const [value, set] = useState<T>(() => saved(key, empty))
  useLayoutEffect(() => {
    const read = () => set(saved(key, empty))
    settled.set(key, read)
    return () => { if (settled.get(key) === read) settled.delete(key) }
  }, [key, empty])
  return [value, set] as const
}
async function postDraft(key: string, submitted: Mine | string, left: LocalReview, send: () => Promise<unknown>) {
  if (sending.has(key)) return false
  const attempt = { edited: false }, local = unsaved.get(key)
  const before = local ? local.disk : disk(key)
  const matched = JSON.stringify(saved(key, typeof submitted === 'string' ? '' : none)) === JSON.stringify(submitted)
  sending.set(key, attempt)
  try {
    if (!await send() || attempt.edited) return false
    // A successful post owns only its snapshot, including when a failed save hid a newer disk copy.
    if (matched && before !== undefined && before === disk(key)) remember(key, left)
    else if (matched && !left) unsaved.delete(key)
    else if (left) return false
    settled.get(key)?.()
    return matched
  } finally { sending.delete(key) }
}
function stillHere(g: GitHub, p: Pull) {
  const now = hubs.get(g.project)
  if (now && !now.problem && now.me === g.me && now.repo === g.repo && exactPull(now, p)) return true
  say('Check the repository and GitHub account before posting.', { bad: true })
  return false
}

// Older drafts have no verified destination. Only show them on request as plain, local text.
function Earlier({ storage }: { storage: string }) {
  const [old] = useState(() => keep.get<Mine | string | null>(storage, null)), [open, show] = useState(false)
  if (!old) return null
  const text = typeof old === 'string' ? old : [old.text, ...(Array.isArray(old.lines) ? old.lines.map(c => c?.text) : [])].filter(t => typeof t === 'string').join('\n\n')
  if (!text) return null
  return <details data-older-review onToggle={e => show(e.currentTarget.open)}>
    <summary>Older local draft · account and repository unknown</summary>
    {open && <textarea className="gh-in" dir="auto" aria-label="Older local draft" readOnly value={text} />}
  </details>
}


function Whole({ page, p, g, problem, again }: { page: PullPage; p: Pull; g: GitHub; problem: Problem | null; again: () => void }) {
  useUi(); useSignal(sAny)
  const k = `pull:v2:${pullScope(g.project, p.number, g)}`, [mine, put] = useReviewDraft(k, none), box = useRef<HTMLDivElement>(null), save = (m: Mine) => { put(m); remember(k, m.lines.length || m.text ? m : null) }
  const files = page.files, matter = files.filter((f) => p.matter.includes(f.change.path)), other = files.filter((f) => !matter.includes(f)), [rest, setRest] = useState(false), shows = !matter.length ? other : rest ? [...matter, ...other] : matter
  const isRead = (f: PullFile) => p.read.includes(f.change.path), left = unread(p), open = p.state === 'open' || p.state === 'draft', t = taskOf(g.project, p.number), small = tight()
  const failed = p.ci.filter(bad), [check, setCheck] = useState<string | null>(null), cur = failed.find((c) => c.name === check) ?? failed[0], [checks, setChecks] = useState(p.mine || failed.length > 0), [posts, setPosts] = useState<ReviewKind | null>(null), [log, setLog] = useState<Ci | null>(null), [at, setAt] = useState('')
  const talks = page.talks.filter((x) => !x.solved), solved = page.talks.length - talks.length, ready = mine.lines.filter((c) => c.text.trim()), gone = ready.filter((c) => lost(page, c))
  const jump = (q: string) => { const b = box.current, el = b?.querySelector<HTMLElement>(q); if (b && el) b.scrollTop += el.getBoundingClientRect().top - b.getBoundingClientRect().top - (el.matches('.sect') ? 0 : 60 * scale()) }
  const unfold = (path: string) => { if (matter.length && other.some((f) => f.change.path === path)) setRest(true) }
  const show = (path: string) => { unfold(path); setAt(path); requestAnimationFrame(() => jump(`[data-path="${CSS.escape(path)}"]`)) }
  const mark = (f: PullFile, on = !isRead(f)) => {
    void ask({ cmd: 'github.seen', args: { project: g.project, number: p.number, head: page.pull.head, file: f.change.path, read: on } }).catch((x: Problem) => say(x.text, { bad: true }))
    if (on) { const i = shows.indexOf(f), n = [...shows.slice(i + 1), ...shows.slice(0, i)].find((x) => x !== f && !isRead(x)); if (n) show(n.change.path) }
  }
  const talkAt = useRef(-1)
  const toTalk = (x: Talk) => { talkAt.current = talks.indexOf(x); unfold(x.file); requestAnimationFrame(() => jump(`[data-talk="${CSS.escape(x.said[0]?.id ?? '')}"]`)) }
  const nextTalk = () => { if (talks.length) toTalk(talks[(talkAt.current + 1) % talks.length]) }
  const fix = () => { if (cur) onCheck(g, p, cur) }
  const now = page.pull.head, [seen, setSeen] = useState(() => { if (!looked.has(k)) looked.set(k, now); return looked.get(k)! }), fresh = open && seen !== now
  const sure = (f: () => void) => () => { if (!fresh) return f(); say('There are new commits. Look at them first', { bad: true }); if (box.current) box.current.scrollTop = 0 }
  const doMerge = sure(() => { if (canMerge(g, p)) void merge(g, p, false); else if (canWait(g, p)) void merge(g, p, true); else if (open && left.length) { say('Read the files that matter first'); show(left[0]) } })
  const here = shows.find((f) => f.change.path === at) ?? shows[0], toRead = here && !isRead(here) ? here : shows.find((f) => !isRead(f))
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      if (e.defaultPrevented || layerOpen()) return
      const key = e.key.toLowerCase(), typing = (e.target as Element).closest?.('input,textarea,[contenteditable]')
      const f = typing || e.ctrlKey || e.altKey || e.metaKey ? null
        : key === 'e' && toRead && open ? () => mark(toRead, true) : key === 'j' && talks.length ? nextTalk : key === 'f' && cur?.id && open ? fix : key === 's' && open && !p.mine ? sure(() => setPosts('changes_asked'))
        : key === 'z' && p.merging?.until && !p.merging.started ? () => void undoPull(g.project, p.number) : null
      if (f) { e.preventDefault(); if (!e.repeat) f() }
    }
    addEventListener('keydown', on); return () => removeEventListener('keydown', on)
  })
  useLayoutEffect(() => { act.merge = doMerge; return () => { act.merge = undefined } })
  // Which file you are at, for the list on the left and for E.
  useEffect(() => { const b = box.current!, on = () => { const top = b.getBoundingClientRect().top + 80 * scale(), x = [...b.querySelectorAll<HTMLElement>('.sect')].findLast((el) => el.getBoundingClientRect().top <= top); setAt(x?.dataset.path ?? '') }; b.addEventListener('scroll', on, { passive: true }); return () => b.removeEventListener('scroll', on) }, [])

  const heading = !open ? (p.state === 'merged' ? 'Merged' : 'Closed') : !matter.length ? `${count(other.length, 'file')} changed` : left.length ? (left.length === 1 ? 'Read this file' : `Read these ${left.length} files`) : matter.length === 1 ? 'The file that matters is read' : `All ${matter.length} files that matter are read`
  const card = (f: PullFile) => <Card key={f.change.path} f={f} on={here === f} read={isRead(f)} n={mine.lines.filter((c) => c.file === f.change.path).length} show={() => show(f.change.path)} mark={open ? () => mark(f) : undefined} />
  const runs = p.ci.some(runsNow)
  const ci = p.ci.length > 0 && <><button type="button" className="nav quiet gh-ci-h" aria-expanded={checks} onClick={() => setChecks(!checks)}><Icon n="chevron-right" className="tw" /><span>{failed.length ? `${failed.length} of ${count(p.ci.length, 'check')} failed` : runs ? `Checks, ${p.ci.filter((c) => !runsNow(c)).length} of ${p.ci.length} done` : p.ci.length === 1 ? 'The check passed' : `All ${p.ci.length} checks passed`}</span><Mark s={failed.length ? 'fail' : runs ? 'work' : 'ready'} /></button>
        {checks && [...failed, ...p.ci.filter((c) => !bad(c))].map((c, i) => { const name = shownText(c.name), can = bad(c) || c.id || c.url; return <button key={c.name + i} type="button" disabled={!can} className={cx('nav gh-ci', open && c === cur && 'on')} title={name} aria-current={(open && c === cur) || undefined} onClick={() => { if (bad(c) && open) { setCheck(c.name); if (box.current) box.current.scrollTop = 0 } else if (c.id) setLog(c); else if (c.url) visit(c.url) }}><CiMark c={c} /><span>{name}</span><small>{ranFor(c)}</small></button> })}</>
  const side = <>
    {!(open && failed.length) && <header><h2>{heading}</h2></header>}
    <div className="scroll" tabIndex={-1}>
      {/* What failed comes first. */}
      {open && failed.length > 0 && <>{ci}<header className="gh-2"><h2>{heading}</h2></header></>}
      {matter.map(card)}
      {p.risk !== 'low' && <div className="gh-risk"><Risk p={p} />{p.risk_why && <small title={p.risk_why}>{p.risk_why}</small>}</div>}
      {other.length > 0 && matter.length > 0 && <button type="button" className="nav quiet" aria-expanded={rest} onClick={() => setRest(!rest)}><Icon n="chevron-right" className="tw" /><span>{count(other.length, 'other file')}</span></button>}
      {(rest || !matter.length) && other.map(card)}
      {!(open && failed.length) && ci}
      {talks.length > 0 && <><h3 className="gh-h">To answer<small>{talks.length}</small></h3>{talks.map((x, i) => { const first = x.said[0], w = shownText(short(first ? readable(first.text).split('\n')[0] || 'A picture' : '')); return <button key={first?.id ?? i} type="button" className="nav gh-ci" title={w} onClick={() => toTalk(x)}><Mark s="ask" /><span dir="auto">{w}</span><small className="mono" title={shownName(x.file)}>{shownName(base(x.file))}</small></button> })}</>}
      {open && (p.mine || g.can_write) && <><h3 className="gh-h">Before it can merge</h3><ul className="gh-b">
        {p.ci.length > 0 && <Want ok={!failed.length && !runs} no={failed.length > 0} text="CI passes" />}
        <Want ok={p.verdict === 'approved' || p.verdict === 'none'} no={p.verdict === 'changes_asked'} text={p.verdict === 'changes_asked' ? `${names(p.changes_by) || 'A reviewer'} asks for changes` : p.verdict === 'approved' ? `Approved by ${names(p.approved_by) || 'a reviewer'}` : p.verdict === 'none' ? 'Nobody has to approve it' : p.asked.length ? `${names(p.asked)} approves` : 'Someone approves it'} />
        <Want ok={p.fits === 'clean' || p.fits === 'blocked'} no={p.fits === 'clash'} text={p.fits === 'clash' ? `Clashes with ${p.into}` : p.fits === 'behind' ? `Catches up with ${p.into}` : p.fits === 'unknown' ? 'GitHub looks if it fits' : 'Merges cleanly'} />
        {p.matter.length > 0 && <Want ok={!left.length} text={left.length ? `You read ${count(left.length, 'file')}` : 'You read what matters'} />}</ul></>}
    </div></>
  const whyNot = !g.can_write ? 'You may not merge in this repository' : left.length ? 'First read what matters' : canMerge(g, p) ? `${wayName[wayOf(g)]}, with 10 seconds to undo it` : canWait(g, p) ? 'Only while Savrion is open. New commits stop it' : ''
  const bar = !open ? <><small>{p.state === 'merged' ? `Merged${p.merged_by ? ` by ${p.merged_by === g.me ? 'you' : person(p.merged_by)}` : ''}${p.merged ? `, ${when(p.merged)}` : ''}` : 'This pull request is closed'}</small><span className="gap" />{t && <B k="gho" icon="message-square" onClick={() => openTask(t)}>Go to its task</B>}</>
    : p.merging ? <div className="gh-merging"><MergeSays g={g} p={p} /></div> : <>
      <B k="gho" icon={t ? 'message-square' : 'square-pen'} onClick={() => (t ? openTask(t) : onTask(g, p))}>{t ? 'Go to its task' : 'Open as a task'}</B>
      {talks.length > 0 && <B k="gho" icon="arrow-down" keys={medium() ? undefined : 'J'} onClick={nextTalk}>Next comment</B>}
      <span className="gap" />
      {p.mine ? <>{!medium() && <small>{whyNot}</small>}<B k="gho" onClick={() => setPosts('comment')}>Comment</B>{p.state === 'draft' ? <ReadyB g={g} p={p} /> : <MergeB g={g} p={p} go={doMerge} />}</>
        : <>{!medium() && <small>Your answer is posted on GitHub in your name</small>}<B k="gho" onClick={() => setPosts('comment')}>Comment</B><B k={ready.length ? 'def' : 'pri'} onClick={sure(() => setPosts('approved'))}>Approve</B><B k={ready.length ? 'pri' : 'def'} keys={medium() ? undefined : 'S'} onClick={sure(() => setPosts('changes_asked'))}>Ask for changes</B>{!p.asks_me && (canMerge(g, p) || canWait(g, p)) && <MergeB g={g} p={p} go={doMerge} />}</>}</>
  const words = [...page.reviews.filter((r) => r.said.text.trim() || r.kind !== 'comment').map((r) => ({ said: r.said, says: `${when(r.said.at)}, ${{ comment: 'commented', approved: 'approved it', changes_asked: 'asked for changes', dismissed: 'a review that no longer counts' }[r.kind]}` })), ...page.comments.map((c) => ({ said: c, says: when(c.at) }))].sort((a, b) => a.said.at.localeCompare(b.said.at))
  return <div className="review gh-p">
    <div className="review-m">
      {!small && <div className="review-l" data-part="panel">{side}</div>}
      <div className="review-r"><div className="review-d scroll bare" ref={box} tabIndex={-1} data-part="chat"><Over>
        {problem && <div className="gh-note" role="status"><Mark s="warn" /><span>{problem.text} This is how it was when it was last read.</span><B k="gho" h={26} onClick={again}>Try now</B></div>}
        <Earlier storage={`pull:${g.project}:${p.number}`} />
        {fresh && <div className="gh-note" role="status"><Mark s="warn" /><span>There are new commits since you looked. What you see here has them.</span><B h={26} onClick={() => { looked.set(k, now); setSeen(now) }}>I’ve seen them</B></div>}
        {p.stopped && <div className="gh-note" role="status"><Mark s="warn" /><span>{p.stopped}</span></div>}
        {open && p.fits === 'clash' && <div className="gh-note" role="status"><GhIcon n="clash" className="amber" /><span>Someone changed the same lines in {p.into}. An agent can put both together in a copy. You look at it, and push it yourself.</span><B h={26} onClick={() => void solvePull(g.project, p)}>Let {t ? agentName(t.agent) : agentNow()} solve it</B></div>}
        {cur && open && <Failed key={`${p.head} ${cur.name}`} g={g} p={p} c={cur} fix={fix} log={() => setLog(cur)} />}
        {small && <div className="gh-side">{side}</div>}
        <Word said={{ id: 'text', author: p.author, at: p.opened, text: page.text }} me={g.me} says={`${when(p.opened)}${p.asks_me ? ', asks you to review' : `, wants it in ${p.into}`}`} empty={p.mine ? 'You wrote nothing with it.' : 'Wrote nothing with it.'} />
        {words.map((x) => <Word key={x.said.id} said={x.said} me={g.me} says={x.says} />)}
        {shows.map((f) => <File key={f.change.path} f={f} g={g} p={p} page={page} read={isRead(f)} mark={open ? () => mark(f) : undefined} e={f === toRead} mine={mine} save={save} can={open} />)}
        {page.more && <p className="gh-note"><GhIcon n="pull" /><span>This one is larger than what is shown here.</span>{exactPull(g, p) && <B k="gho" h={26} onClick={() => visit(p.url + '/files')}>Read the rest on GitHub</B>}</p>}
        {solved > 0 && <p className="file-n gh-solved">{count(solved, 'conversation')} {solved === 1 ? 'is' : 'are'} solved.</p>}
      </Over></div></div>
    </div>
    <footer className="bar">{bar}</footer>
    {posts && <Posting key={posts} kind={posts} close={() => setPosts(null)} g={g} p={p} head={page.pull.head} mine={mine} lines={ready.filter((c) => !gone.includes(c))} lost={gone.length} save={save} done={again} />}
    {log && <Log g={g} c={log} close={() => setLog(null)} />}
    <ConnectHost /><BeginHost />
  </div>
}
const Want = ({ ok, no, text }: { ok: boolean; no?: boolean; text: string }) => <li>{ok ? <Mark s="ready" /> : no ? <Mark s="fail" /> : <svg className="i" role="img" aria-label="Not yet" width="14rem" height="14rem" viewBox="0 0 14 14" fill="none"><circle cx="7" cy="7" r="5.4" stroke="var(--chk)" strokeWidth="1.2" /></svg>}<span title={text}>{text}</span></li>

const Card = ({ f, on, read, n, show, mark }: { f: PullFile; on: boolean; read: boolean; n: number; show: () => void; mark?: () => void }) => {
  const c = f.change, name = shownName(base(c.path))
  return <div className={cx('fcard', on && 'on')}>
    {mark ? <button type="button" className={cx('check', read && 'in')} role="checkbox" aria-checked={read} aria-label={`${name} is read`} onClick={mark}><i>{read && <Icon n="check" z={13} />}</i></button> : <span className="check" />}
    <button type="button" className="fcard-b" title={shownName(c.path)} aria-current={on || undefined} onClick={show}><b>{name}</b><Pm a={c.added} d={c.removed} /><small>{f.why ? shownText(f.why) : `in ${shownName(dir(c.path).slice(0, -1)) || 'the top folder'}`}</small>{n > 0 && <em>{count(n, 'comment')}</em>}</button></div>
}

/// What someone wrote. Nothing in it can run, and pictures are links.
const Word = ({ said, says, me, empty }: { said: Said; says: string; me: string | null; empty?: string }) => { const text = readable(said.text); return <article className="gh-said"><Who who={said.author} z={22} /><div><h3><b>{said.author === me ? 'You' : person(said.author)}</b><small title={clock(said.at)}>{says}</small></h3>{text ? <Markdown text={text} /> : empty && <p className="dim">{empty}</p>}</div></article> }

// ---------- a failed check

function Failed({ g, p, c, fix, log }: { g: GitHub; p: Pull; c: Ci; fix: () => void; log: () => void }) {
  const [why, setWhy] = useState<CiWhy | null>(null), [problem, setProblem] = useState<Problem | null>(null), [busy, once] = useOnce(), t = taskOf(g.project, p.number), name = shownText(c.name)
  useEffect(() => { let on = true; if (c.id) ask({ cmd: 'github.why', args: { project: g.project, check: c.id } }).then((r) => { if (on && r.is === 'why') setWhy(r.why) }, (x: Problem) => { if (on) setProblem(x) }); return () => { on = false } }, [c.id])
  const located = why !== null && why.of > 0 && why.line !== null
  return <section className="gh-fail" aria-label={`${name} fails`}>
    <h2><span>{name} fails</span>{c.ended && <small>{when(c.ended)}</small>}</h2>{c.says && <p dir="auto"><Linked text={shownText(c.says)} /></p>}
    {c.id ? <div className="gh-err" aria-busy={!why && !problem}>
      <div><code title={why?.place ? shownName(why.place) : undefined}>{why?.place ? shownName(why.place) : why ? 'from the log' : ''}</code>{located && <><small>line {why.at.toLocaleString('en')} of {why.of.toLocaleString('en')}</small><i aria-hidden><i style={{ left: `${Math.min(98, (why.at / why.of) * 100)}%` }} /></i></>}</div>
      {why?.line ? <pre tabIndex={0}><b><Linked text={shown(why.line)} /></b>{why.after.map((l, i) => <span key={i}><Linked text={shown(l)} /></span>)}</pre> : why ? <p>No line in the log says clearly what went wrong.</p> : problem ? <p role="alert">{problem.text}</p> : <div className="gh-load"><i style={{ width: '64%' }} /><i style={{ width: '42%' }} /></div>}
    </div> : <p className="dim">Another service ran this check, so its log isn’t here.</p>}
    <div className="ov-acts">{c.id && <B k="pri" h={30} keys="F" onClick={fix}><GhIcon n="wrench" z={14} />{t ? `Let ${agentName(t.agent)} fix it` : 'Fix it'}</B>}{c.id ? <B h={30} onClick={log}><GhIcon n="log" z={14} />Open full log</B> : c.url && <Open url={c.url} text="See it there" h={30} />}
      {c.run && g.repo && <B k="gho" h={30} icon="refresh-cw" off={busy} onClick={() => once(() => post(g.project, g.repo!, { is: 'rerun', number: p.number, run: c.run! }, 'The failed checks run again'))}>Run CI again</B>}</div>
    {c.id && <p className="gh-fail-n">You first see what the agent gets: the error and the lines around it.</p>}
  </section>
}
function Log({ g, c, close }: { g: GitHub; c: Ci; close: () => void }) {
  const [d, setD] = useState<Diff | null>(null), [why, setWhy] = useState<CiWhy | null>(null), [problem, setProblem] = useState<Problem | null>(null), box = useRef<HTMLDivElement>(null), h = 20 * scale()
  useEffect(() => {
    let on = true
    ask({ cmd: 'github.log', args: { project: g.project, check: c.id! } }).then((r) => { if (on && r.is === 'text') setD(Diff.of(shown(r.text), 'log.txt')) }, (x: Problem) => { if (on) setProblem(x) })
    if (bad(c)) ask({ cmd: 'github.why', args: { project: g.project, check: c.id! } }).then((r) => { if (on && r.is === 'why' && r.why.line !== null) setWhy(r.why) }, () => {})
    return () => { on = false }
  }, [])
  const to = () => { if (box.current && why) box.current.scrollTop = Math.max(0, (why.at - 8) * h) }
  useLayoutEffect(() => { if (d && why) to() }, [d, why])
  return <Dialog label={`The log of ${shownText(c.name)}`} className="gh-log" close={close}><header><CiMark c={c} /><h2 title={shownText(c.name)}>{shownText(c.name)}</h2>{d && <small>{count(d.length, 'line')}</small>}<span className="gap" />{why && <B h={28} onClick={to}>To the error</B>}{c.url && <Open url={c.url} lab />}<B data-first k="gho" icon="x" lab="Close, Esc" onClick={close} /></header>
    <div className="scroll code" ref={box} tabIndex={0}>{d ? <Lines d={d} h={h} mark={why ? { a: why.at - 1, b: why.at - 1 } : null} /> : problem ? <p className="file-n" role="alert">{problem.text}</p> : <div className="gh-load"><i style={{ width: '60%' }} /><i style={{ width: '75%' }} /><i style={{ width: '48%' }} /></div>}</div></Dialog>
}

// ---------- the files

type FileProps = { f: PullFile; g: GitHub; p: Pull; page: PullPage; read: boolean; mark?: () => void; e: boolean; mine: Mine; save: (m: Mine) => void; can: boolean }
function File({ f, g, p, page, read, mark, e, mine, save, can }: FileProps) {
  const c = f.change, d = diffOf(f), k = scale(), h = 22 * k, gap = 28 * k, body: ReactNode[] = []
  const here = mine.lines.filter((x) => x.file === c.path), talks = page.talks.filter((t) => t.file === c.path && !t.solved), away = talks.filter((t) => !d || t.line === null || find(d, t.line, t.old) < 0), changed = here.filter((x) => lost(page, x))
  const now = useRef({ mine, save }); now.current = { mine, save }
  const tap = useMemo(() => (can && d ? (i: number) => {
    const { mine, save } = now.current, old = d.sign[i] === '-', line = d.num[i], was = mine.lines.find((x) => x.file === c.path && x.line === line && x.old === old)
    save({ ...mine, lines: was ? mine.lines.map((x) => (x === was ? { ...x, open: true } : x)) : [...mine.lines, { id: Date.now(), file: c.path, line, old, code: d.text[i], text: '', open: true }] })
  } : undefined), [d, can])
  const change = (x: Own | null, was: Own) => { const { mine, save } = now.current; save({ ...mine, lines: x ? mine.lines.map((y) => (y.id === was.id ? x : y)) : mine.lines.filter((y) => y.id !== was.id) }) }
  if (d) {
    const at = [...talks.filter((t) => !away.includes(t)).map((t) => ({ i: find(d, t.line!, t.old), el: <Talking key={t.said[0]?.id} t={t} g={g} p={p} /> })), ...here.filter((x) => !changed.includes(x)).map((x) => ({ i: find(d, x.line, x.old), el: <Yours key={x.id} c={x} change={change} /> }))].sort((a, b) => a.i - b.i)
    let from = 0
    const seg = (to: number) => { if (to > from) body.push(<Lines key={'s' + from} d={d} from={from} to={to} h={h} gap={gap} onLine={tap} />); from = Math.max(from, to) }
    for (const x of at) { seg(x.i + 1); body.push(x.el) }
    seg(d.length)
  }
  return <section className={cx('sect', read && 'read')} aria-label={shownName(c.path)} data-path={c.path}>
    <header><Path p={c.path} /><Pm a={c.added} d={c.removed} /><span className="gap" />{mark && <B icon={read ? 'check' : undefined} keys={read || !e ? undefined : 'E'} aria-pressed={read} onClick={mark}>{read ? 'Read' : 'Mark as read'}</B>}</header>
    {changed.map((x) => <Yours key={x.id} c={x} change={change} lost />)}{away.map((t) => <Talking key={t.said[0]?.id} t={t} g={g} p={p} away />)}
    {d ? d.length ? <div className="code">{body}</div> : <p className="file-n">{c.state === 'renamed' ? `Was called ${shownName(c.from ?? '')}.` : 'Nothing in its lines changed.'}</p> : <p className="file-n">{c.binary ? 'This file isn’t text, so its lines can’t be shown.' : 'GitHub doesn’t give the lines of a file this large.'} <button type="button" className="more" onClick={() => visit(`${p.url}/files`)}>See it on GitHub</button></p>}
  </section>
}
/// Your own comment on a line, which nobody else sees yet.
function Yours({ c, change, lost: moved }: { c: Own; change: (x: Own | null, was: Own) => void; lost?: boolean }) {
  const el = useRef<HTMLTextAreaElement>(null), [text, setText] = useState(c.text)
  useEffect(() => { if (c.open) el.current?.focus() }, [c.open])
  const done = () => change(text.trim() ? { ...c, text, open: false } : null, c)
  return <div className="comment"><div className="comment-h"><b>You</b><small>{moved ? 'the line changed, so this one isn’t posted' : `not posted yet, ${c.old ? 'removed ' : ''}line ${c.line}`}</small><span className="gap" />{!c.open && <B k="gho" h={26} icon="pencil" lab="Edit" onClick={() => change({ ...c, open: true }, c)} />}<B k="gho" h={26} icon="x" lab="Remove the comment" onClick={() => change(null, c)} /></div>
    {c.open ? <><textarea ref={el} rows={2} dir="auto" value={text} aria-label={`Comment on line ${c.line}`} placeholder="What should they know about this line?" onChange={(e) => { setText(e.target.value); change({ ...c, text: e.target.value }, c) }} onKeyDown={(e) => { if (e.nativeEvent.isComposing) return; if ((e.key === 'Enter' && !e.shiftKey) || e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); done() } }} />
      <div className="comment-f"><small>It’s posted with your answer, not before</small><span className="gap" /><B h={26} keys="Enter" off={!text.trim()} onClick={done}>Keep</B></div></> : <p dir="auto">{c.text}</p>}</div>
}
/// A conversation at a line. Your answer goes to GitHub with the button next to it, and not before.
function Talking({ t, g, p, away }: { t: Talk; g: GitHub; p: Pull; away?: boolean }) {
  const first = t.said[0], k = `answer:v2:${pullScope(g.project, p.number, g)}:${first?.id}`, [text, set] = useReviewDraft<string>(k, ''), [open, setOpen] = useState(!!text), [mine, setMine] = useState<Said[]>([]), [busy, once] = useOnce(), task = taskOf(g.project, p.number), el = useRef<HTMLTextAreaElement>(null)
  useEffect(() => { if (open && !text) el.current?.focus() }, [open])
  // Once GitHub gives the answer back, the one that was shown until then goes.
  useEffect(() => setMine((m) => m.filter((x) => !t.said.some((y) => y.author === x.author && y.text.trim() === x.text))), [t.said.length])
  if (!first) return null
  const change = (x: string) => { set(x); remember(k, x || null) }, said = [...t.said, ...mine], live = p.state === 'open' || p.state === 'draft'
  const send = () => once(async () => { const w = text.trim(); if (!w || !g.repo || !stillHere(g, p)) return; if (await postDraft(k, text, null, () => post(g.project, g.repo!, { is: 'answer', number: p.number, to: first.id, text: w }, 'Your answer is on GitHub'))) { setOpen(false); setMine((m) => [...m, { id: 'mine' + Date.now(), author: g.me ?? 'you', at: new Date().toISOString(), text: w }]) } })
  const look = () => begin({ project: g.project, number: p.number, pull: true, title: `A comment on ${base(t.file)} in #${p.number}`, head: `Look at what ${person(first.author)} asks`, line: `${agentNow()} gets its own copy of the branch. Nothing is pushed or answered before you do it.`, text: 'Look at this comment. When it’s right, change the code. When it isn’t, tell me why and leave the code as it is.', part: { is: 'talk', number: p.number, id: first.id } })
  return <div className="comment gh-talk" data-talk={first.id}>
    <Earlier storage={`answer:${g.project}:${first?.id}`} />
    {(away || t.outdated) && <small className="gh-old">{t.line === null || away ? 'About a line that isn’t there anymore' : 'From before the last changes'}</small>}
    {said.map((x) => <Word key={x.id} said={x} me={g.me} says={when(x.at)} />)}
    {open ? <div className="gh-ans"><textarea ref={el} rows={2} dir="auto" value={text} aria-label={`Answer to ${person(first.author)}`} placeholder={`Answer ${person(said.at(-1)!.author)}`} onChange={(e) => change(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); setOpen(false) } else if (e.key === 'Enter' && e.ctrlKey) { e.preventDefault(); send() } }} />
      <div className="comment-f"><small>Goes to {g.repo} #{p.number} as {g.me ?? 'you'}</small><span className="gap" /><B k="gho" h={26} onClick={() => setOpen(false)}>Later</B><B h={26} keys="Ctrl Enter" off={!text.trim() || busy} onClick={send}>{busy ? 'Posting' : 'Post answer'}</B></div></div>
      : <div className="comment-f"><B h={26} onClick={() => setOpen(true)}>Answer</B>{live && <B k="gho" h={26} onClick={look}>Let {task ? agentName(task.agent) : agentNow()} look at it</B>}</div>}
  </div>
}

// ---------- posting and merging

const kinds: Record<'comment' | 'approved' | 'changes_asked', [string, string, string]> = { comment: ['Comment', 'Post comment', 'Your comment is on GitHub'], approved: ['Approve', 'Approve it', 'Approved on GitHub'], changes_asked: ['Ask for changes', 'Ask for changes', 'You asked for changes on GitHub'] }
/// Everything that goes to GitHub, once more in one place, with where it goes.
function Posting({ kind, close, g, p, head: now, mine, lines, lost, save, done }: { kind: ReviewKind; close: () => void; g: GitHub; p: Pull; head: string; mine: Mine; lines: Own[]; lost: number; save: (m: Mine) => void; done: () => void }) {
  // What you looked at when you opened this. A newer commit doesn't get your yes.
  const [head] = useState(now), [title, button, said] = kinds[kind as 'comment'], [busy, once] = useOnce(), text = mine.text.trim(), some = kind === 'approved' || !!text || lines.length > 0
  const send = () => once(async () => {
    if (!some || !g.repo || !stillHere(g, p)) return
    const what = lines.map((c): LineComment => ({ file: c.file, line: c.line, old: c.old, text: c.text.trim() }))
    const remaining = mine.lines.filter(c => !lines.includes(c))
    const key = 'pull:v2:' + pullScope(g.project, p.number, g)
    if (!await postDraft(key, mine, remaining.length ? { text: '', lines: remaining } : null, () => post(g.project, g.repo!, kind === 'comment' && !what.length ? { is: 'comment', number: p.number, text } : { is: 'review', number: p.number, head, kind, text, lines: what }, said))) return
    close(); done()
  })
  return <Dialog label={title} className="gh-s gh-w" close={close}><h2>{title}</h2>
    <textarea data-first className="gh-in" rows={4} dir="auto" value={mine.text} aria-label="Your words" placeholder={kind === 'approved' ? 'Say something with it, if you like' : kind === 'comment' ? 'What do you want to say?' : 'What should change?'} onChange={(e) => save({ ...mine, text: e.target.value })} onKeyDown={(e) => { if (e.key === 'Enter' && e.ctrlKey) { e.preventDefault(); send() } }} />
    {lines.length > 0 && <ul className="gh-go">{lines.map((c) => <li key={c.id}><code title={shownName(c.file)}>{shownName(base(c.file))}:{c.line}</code><span dir="auto">{c.text}</span></li>)}</ul>}
    {lost > 0 && <p className="gh-c-w"><Mark s="warn" /><span>{count(lost, 'comment')} {lost === 1 ? 'is' : 'are'} about a line that changed, so {lost === 1 ? 'it stays' : 'they stay'} here.</span></p>}
    <div className="acts"><small>Goes to {g.repo} #{p.number} as {g.me ?? 'you'}</small><B k="gho" h={32} keys="Esc" onClick={close}>Later</B><B k="pri" h={32} off={!some || busy} keys="Ctrl Enter" onClick={send}>{busy ? 'Posting' : button}</B></div></Dialog>
}
function MergeB({ g, p, go }: { g: GitHub; p: Pull; go: () => void }) {
  const [menu, set] = useState(false), [, again] = useState(0), now = canMerge(g, p), wait = canWait(g, p), on = now || wait, off = !g.can_write || (!on && !unread(p).length)
  return <span className="drop gh-mb"><B k={on ? 'pri' : 'def'} icon="git-merge" off={off} title={off ? 'See what it still needs under “Before it can merge”' : undefined} keys={on && !medium() ? keyOf('merge') : undefined} onClick={go}>{wait && !now ? 'Merge when CI passes' : `Merge into ${p.into}`}</B>
    {g.ways.length > 1 && g.can_write && <B k={on ? 'pri' : 'def'} icon="chevron-down" lab={`How to merge: ${wayName[wayOf(g)]}`} aria-haspopup="menu" aria-expanded={menu} data-opens={menu ? 'on' : undefined} onClick={() => set(!menu)} />}
    {menu && <Menu className="end" label="How to merge" close={() => set(false)} items={g.ways.map((x: MergeWay) => ({ t: wayName[x], radio: true, on: x === wayOf(g), do: () => { keep.set('merge-way:' + g.project, x); again((n) => n + 1); speak(wayName[x]) } }))} />}</span>
}
const ReadyB = ({ g, p }: { g: GitHub; p: Pull }) => { const [busy, once] = useOnce(); return <B k="pri" off={busy || !g.repo} title="Takes “draft” away on GitHub and tells the people who were asked" onClick={() => once(() => post(g.project, g.repo!, { is: 'ready', number: p.number }, 'It’s ready for review on GitHub'))}>Mark as ready on GitHub</B> }
