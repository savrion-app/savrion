import { lazy, memo, type ReactNode, Suspense, useState, useSyncExternalStore } from 'react'
import { B, clock, count, cx, Icon, Mark, took } from './kit/kit'
import { base, fileIcon, Pm } from './kit/more'
import type { IconName } from './kit/icons'
import { CopyB, Markdown } from './md'
import { brief, isTerm, pageLine } from './plain'
import { type Item, readRun, type Row, type Work } from './rows'
import { part, piece } from './part'
import { DiffBox, Timer } from './row-tools'
import { checkName, Path } from './row-parts'
import { shown, shownName } from './shown'
import { ask, type Chat, useSignal, world } from './store'
import type { StepKind } from './types'
import { settings, useSettings } from './theme'
import { ui } from './ui'
import { inline, Linked } from './linked'
import { canUndo, PlanRow, sLately, undoAnswer } from './ask'
import { UndoTurn } from './ask-more'
import { putText } from './composer'
import { MORE, offline, Waiting } from './queue'
import { branch } from './goopen'
import { editing } from './editkept'
import { answerAt, BringPart, EditMe, FromChat, MeActs } from './goopen-chat'
import { brought, direct, undoWork } from './works'
import { DoneLine } from './where'
import { Said } from './quotes'
import { allPictures, WithPictures } from './answerpic'
import { Chips } from './files'
import { isShot } from './files-show'
// What you can do with a message that couldn't be sent comes when there is one.
const NotSent = lazy(() => import('./unsent').then((m) => ({ default: m.NotSent })))
// A line of its height stands there until it's read, the first time.
const HelperLine = part(() => import('./subagents-line').then((m) => m.HelperLine))
// Files to use that were made in a project, under the last answer.
const MadeCards = lazy(() => import('./made').then((m) => ({ default: m.MadeCards })))
const Made = lazy(() => import('./connect-made').then((m) => ({ default: m.Made })))
const ReadyRow = lazy(() => import('./ready').then((m) => ({ default: m.ReadyRow })))

// Pictures come when there is one.
const Shots = piece(() => import('./shots').then((m) => m.Shots))

type OpenAt = (f: () => void) => void
const kinds: Record<StepKind, IconName> = { read: 'eye', edit: 'file-diff', command: 'square-terminal', web: 'globe', tool: 'component', plan: 'list-checks', picture: 'image', page: 'globe', make: 'image' }
const lines = (diff: string | null): [number, number] => {
  let a = 0, d = 0
  for (const l of diff?.split('\n') ?? []) if (l[0] === '+' && !l.startsWith('+++')) a++; else if (l[0] === '-' && !l.startsWith('---')) d++
  return [a, d]
}
export function StepLine({ it, chat, live, n, openAt }: { it: Extract<Item, { k: 'step' }>; chat: Chat; live: boolean; n: number; openAt: OpenAt }) {
  const { step: s, state } = it, run = state === 'run', key = 'x' + it.id
  const [full, setFull] = useState<string | null>(null), [busy, setBusy] = useState(false)
  const out = full ?? it.output, said = s.kind === 'command' ? brief(s.title) : s.title, has = !!out || !!s.diff || (s.kind === 'command' && (!!s.why || said !== s.title || s.title.length > 100))
  const open = has && (chat.open.get(key) ?? (run || (live && state === 'fail') || ui.detail === 'all'))
  const file = s.kind === 'edit' ? s.file ?? s.title : null
  const [a, d] = file ? lines(s.diff) : [0, 0]
  const c = it.check, name: ReactNode = c ? <>{checkName[c.kind]} <code>{shown(s.title)}</code></> : file ? <>{run ? 'Writing ' : state === 'cut' ? 'Was writing ' : state === 'fail' ? 'Couldn’t change ' : state === 'not' ? 'Didn’t change ' : 'Changed '}<code>{shownName(file)}</code></>
    : s.kind === 'read' ? <>{run ? 'Reading ' : state === 'not' ? 'Didn’t read ' : 'Read '}<code>{shownName(s.title)}</code></>
    : s.kind === 'page' || s.kind === 'make' ? shownName(pageLine(s.title, state))
    : s.why ?? (said !== s.title ? shownName(said) : <code>{shownName(s.title)}</code>)
  const info = run ? <span className="nums">{n > 1 && !c && <i>Step {n}</i>}<Timer from={it.from} /></span> : state === 'cut' ? 'cut off here' : state === 'not' ? 'not done' : c ? <span className={cx(state === 'fail' && 'bad')}><Mark s={state === 'fail' ? 'fail' : 'ready'} z={12} />{c.ended ? c.ended.replace(/\.$/, '') : state === 'fail' ? 'failed' : 'passed'}, {took(it.ms)}</span> : state === 'fail' ? <span className="bad"><Mark s="fail" z={12} />failed</span> : it.back ? 'put back' : file ? <Pm a={a} d={d} /> : it.ms >= 1000 ? took(it.ms) : null
  const all = async () => {
    setBusy(true)
    const r = await ask({ cmd: 'chat.output', args: { chat: chat.id, full: it.full! } }).catch(() => null)
    setBusy(false)
    if (r?.is === 'text') openAt(() => setFull(r.text))
  }
  return (
    <div className={cx('step', run && 'run')}>
      <button type="button" className="line" aria-expanded={has ? open : undefined} aria-disabled={!has || undefined} title={shown(file ?? s.why ?? said)} onClick={() => { if (has) openAt(() => chat.open.set(key, !open)) }}>
        {run ? <Mark s="work" /> : <Icon n={state === 'cut' ? 'pause' : state === 'not' ? 'x' : c ? 'list-checks' : isTerm(s) ? 'square-terminal' : kinds[s.kind]} z={16} className="wide" />}<span className="line-t">{name}</span>{it.free && state !== 'not' && <span className="line-f" title={`You allowed this ${it.free === 'task' ? 'in this task' : 'in this project'}. It’s in Settings, Permissions`}><Icon n="shield-check" z={12} />Allowed before</span>}<span className="line-r">{info}</span>
      </button>
      {seen(it) && <Shots of={[it]} chat={chat} />}
      {open && (s.diff && (!out || state === 'not') ? <>{state === 'not' && out && <p className="step-n"><Linked text={out} /></p>}<DiffBox raw={s.diff} name={file ?? ''} /></> : (
        <div className={cx('out', run && 'live')}>
          {s.kind === 'command' && !c && <div className="out-c"><i>$ </i>{shown(s.title)}</div>}
          {out && <pre><Linked text={out} />{run && <i className="cursor" />}</pre>}
          {state === 'fail' && <div className="out-e"><Mark s="fail" z={12} />{c?.ended ?? (c ? 'It failed' : 'It didn’t work')}</div>}
          {it.full && !full && <button type="button" className="more" disabled={busy} onClick={() => void all()}>Show all of it</button>}
        </div>))}
    </div>
  )
}
/// It has a picture, or words about one that isn't shown.
const seen = (x: Item) => x.k === 'step' && (x.pics || (isShot(x) && x.step.file))
function Think({ it, chat, openAt }: { it: Extract<Item, { k: 'think' }>; chat: Chat; openAt: OpenAt }) {
  const open = chat.open.get('x' + it.id) ?? ui.detail === 'all'
  return <div className="step">
    <button type="button" className="line" aria-expanded={open} onClick={() => openAt(() => chat.open.set('x' + it.id, !open))}>
      {it.live ? <Mark s="work" /> : <Icon n="clock" z={16} className="wide" />}<span className="line-t">{it.live ? 'Thinking' : `Thought for ${took(it.ms)}`}</span></button>
    {open && it.text && <div className="note" dir="auto">{it.text}</div>}
  </div>
}
/// The line of a run of files that were read: the first names, and how many more.
function Reads({ list, at, chat, openAt }: { list: Item[]; at: number; chat: Chat; openAt: OpenAt }) {
  const names: string[] = []
  for (let i = at; readRun(list, i) === at; i++) { const s = list[i]; if (s.k === 'step') names.push(shownName(base(s.step.title))) }
  const t = names.length > 3 ? `${names.slice(0, 2).join(', ')} and ${names.length - 2} more` : `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`
  return <div className="step"><button type="button" className="line" aria-expanded={false} title={names.join('\n')} onClick={() => openAt(() => chat.open.set('g' + list[at].id, true))}>
    <Icon n="eye" z={16} className="wide" /><span className="line-t">Read <code>{t}</code></span></button></div>
}
const items = (chat: Chat, list: Item[], live: boolean, from: number, openAt: OpenAt) => list.map((it, i) => {
  const run = live ? -1 : readRun(list, i)
  if (run >= 0 && !chat.open.get('g' + list[run].id)) return run === i ? <Reads key={it.id} list={list} at={i} chat={chat} openAt={openAt} /> : <div key={it.id} className="step" hidden />
  switch (it.k) {
    case 'step': return <StepLine key={it.id} it={it} chat={chat} live={live} n={from + i + 1} openAt={openAt} />
    case 'note': return <div key={it.id} className="note" data-note={it.id}><WithPictures chat={chat} of={it.id}><Markdown text={it.text} /></WithPictures></div>
    case 'think': return <Think key={it.id} it={it} chat={chat} openAt={openAt} />
    case 'helper': return <Suspense key={`${it.id} ${i}`} fallback={<div className="line" />}><HelperLine it={it} task={chat.task} /></Suspense>
  }
})
/// What the folded line says: first what changed, then what was run, then what was read.
function summary(list: Item[]): [IconName, string][] {
  const steps = list.flatMap((x) => (x.k === 'step' ? [x] : [])), s = steps.filter((x) => x.state !== 'not'), not = steps.length - s.length, out: [IconName, string][] = []
  const edits = s.filter((x) => x.step.kind === 'edit' && x.state !== 'fail'), back = new Set(edits.filter((x) => x.back).map((x) => x.step.file ?? x.step.title))
  const files = new Set(edits.filter((x) => !back.has(x.step.file ?? x.step.title)).map((x) => x.step.file ?? x.step.title)).size
  const cmds = s.filter((x) => x.step.kind === 'command').length, read = new Set(s.filter((x) => x.step.kind === 'read').map((x) => x.step.title)).size
  const pics = s.reduce((n, x) => n + (x.pics?.files.length ?? +!!(x.step.kind === 'picture' && seen(x))), 0), term = s.filter((x) => isTerm(x.step)).length, page = s.filter((x) => x.step.kind === 'page').length - term, bad = s.filter((x) => x.state === 'fail').length, help = list.filter((x) => x.k === 'helper').length, web = s.filter((x) => x.step.kind === 'web').length
  if (files) out.push(['file-diff', `${count(files, 'file')} edited`])
  if (back.size) out.push(['undo-2', `${count(back.size, 'file')} put back`])
  if (cmds) out.push(['square-terminal', count(cmds, 'command')])
  if (read && out.length < 2) out.push(['eye', `${count(read, 'file')} read`])
  if (pics) out.push(['image', count(pics, 'picture')])
  if (page) out.push(['globe', `${count(page, 'step')} in the browser`])
  if (term) out.push(['square-terminal', 'your terminal read'])
  if (web && out.length < 2) out.push(['globe', count(web, 'website')])
  if (help) out.push(['bot', count(help, 'subagent')])
  if (bad) out.push(['triangle-alert', `${bad} failed`])
  if (not) out.push(['x', `${not} not done`])
  return out
}
const SHOWN = 4
/// Your own checks in the chat: one quiet line for the run, the checks under it as steps.
function OwnRow({ r, chat, openAt }: { r: Work; chat: Chat; openAt: OpenAt }) {
  const s = r.items.flatMap((x) => (x.k === 'step' ? [x] : [])), bad = s.filter((x) => x.state === 'fail').length, run = s.some((x) => x.state === 'run')
  const open = chat.open.get(r.key) ?? (run || bad > 0 || ui.detail !== 'short')
  const t = run ? 'Running your checks' : s.at(-1)?.check?.ended === 'You stopped it.' ? 'You stopped your checks' : bad ? `${bad} of ${count(s.length, 'check')} failed` : s.length === 1 ? 'Your check passed' : `Your ${s.length} checks passed`
  return <div className={cx('work own-checks', run && 'run')}>
    <button type="button" className="sum" aria-expanded={open} onClick={() => openAt(() => chat.open.set(r.key, !open))}>
      <span><Icon n="chevron-right" z={14} className="tw" /><b>{t}</b></span>{!run && <span>{took(r.ms)}</span>}<span>run by you</span>
    </button>
    {open && <div className="work-in">{items(chat, r.items, run, 0, openAt)}</div>}
  </div>
}
function WorkRow({ r, chat, openAt }: { r: Work; chat: Chat; openAt: OpenAt }) {
  if (r.own) return <OwnRow r={r} chat={chat} openAt={openAt} />
  if (r.run) {
    // While it works you see the last steps. Earlier ones are one line.
    let cut = 0, n = 0
    for (let i = r.items.length - 1; i >= 0; i--) if (r.items[i].k !== 'note' && ++n === SHOWN) { cut = i; break }
    const key = r.key + 'e', all = chat.open.get(key) ?? ui.detail !== 'short', hidden = r.items.slice(0, cut), steps = hidden.filter((x) => x.k !== 'note').length
    if (cut && steps < 2) cut = 0
    return <div className="work run">
      {cut > 0 && <button type="button" className="line" aria-expanded={all} onClick={() => openAt(() => chat.open.set(key, !all))}><Icon n="chevron-right" z={14} className="tw" /><span className="line-t dim">{count(steps, 'earlier step')}</span></button>}
      {cut > 0 && all && items(chat, hidden, true, 0, openAt)}
      {items(chat, r.items.slice(cut), true, cut, openAt)}
    </div>
  }
  const open = chat.open.get(r.key) ?? (r.end !== 'done' || ui.detail !== 'short')
  const t = r.end === 'stopped' ? 'Stopped after' : r.end === 'failed' ? 'Failed after' : 'Worked'
  return <div className="work">
    <button type="button" className="sum" aria-expanded={open} onClick={() => openAt(() => chat.open.set(r.key, !open))}>
      <span><Icon n="chevron-right" z={14} className="tw" /><b>{t} {took(r.ms)}</b></span>{summary(r.items).map(([i, s]) => <span key={s}><Icon n={i} z={13} />{s}</span>)}
    </button>
    {open && r.items.length > 0 && <div className="work-in">{items(chat, r.items, false, 0, openAt)}</div>}
    {/* Pictures stay in sight when the steps are folded. */}
    {!open && r.items.some(seen) && <Shots of={r.items} chat={chat} folded />}
  </div>
}

const lineIcon: Record<Extract<Row, { k: 'line' }>['icon'], IconName> = { place: 'folder', commit: 'git-branch', yes: 'check', no: 'x', fold: 'fold-vertical', set: 'arrow-right', merge: 'git-merge', undo: 'undo-2', fail: 'x', what: 'circle-dot', note: 'circle-dot' }

/// Next to your answer. First Undo, and after that a message that says what should be different.
function TakeBack({ q, chose, alone }: { q: string; chose?: string; alone?: boolean }) {
  useSignal(sLately)
  if (canUndo(q)) return <B k="gho" h={26} icon="undo-2" keys="Ctrl Z" onClick={() => void undoAnswer()}>Undo</B>
  return chose ? <B k="gho" h={26} className="change" onClick={() => putText.f?.(alone ? `About “${chose}”, I choose: ` : `Instead of “${chose}”: `, [])}>Change</B> : null
}

/// Next to an Undo of files, as long as nothing came after it.
function Redo({ chat, id, one }: { chat: Chat; id: string; one: boolean }) {
  useSignal(chat.signal)
  const t = world.tasks.get(chat.task)
  return t && chat.rows.list.at(-1)?.key === id ? <B k="gho" h={26} icon="undo-2" onClick={() => void import('./folder').then((m) => m.redo(t))}>{one ? 'Bring it back' : 'Bring them back'}</B> : null
}

/// What a command was going to delete.
function PutBack({ task, paths }: { task: string; paths: string[] }) {
  const [gone, setGone] = useState(false)
  return gone ? null : <B k="gho" h={26} icon="undo-2" onClick={() => void import('./away').then((m) => m.putBack(task, paths)).then(setGone)}>Put back</B>
}

/// Your message. One that waits is the same bubble, calmer, with when it goes and a way to cancel it where a sent one has its time.
/// It stays the same element when its turn comes, so only its colour changes.
function Yours({ r, chat, openAt }: { r: Row & { k: 'me' }; chat: Chat; openAt: OpenAt }) {
  const [edit, setEdit] = useState<string | null>(null), w = r.waits, q = w?.q
  return <><div className={cx('me', r.unsent && 'unsent', w && 'q waits', w && edit !== null && 'edit', q && (q.schedule || q.until != null || offline(world.tasks.get(chat.task)!, q)) && 'held')} data-q={q?.id} role={w ? 'group' : undefined} aria-label={w ? 'Waiting message' : undefined}>
    {w ? <Waiting w={w} chat={chat} edit={edit} setEdit={setEdit} /> : !r.unsent && <div className="me-a"><span>{clock(r.at)}</span>{!chat.helper && <MeActs r={r} chat={chat} openAt={openAt} />}<CopyB lab="Copy the message" text={() => r.text} /></div>}
    {(!w || edit === null) && <div className={cx('bubble', !r.text && 'bare')} dir="auto"><Chips files={r.files} all={() => allPictures(chat.rows.list, chat.task)} /><Said text={r.text} /></div>}{r.unsent && <Suspense fallback={<div className="ns" />}><NotSent m={r.unsent} chat={chat} /></Suspense>}</div>
    {w?.more && <button type="button" className="q-more" aria-expanded={w.more.open} onClick={() => openAt(() => chat.open.set(MORE, !w.more!.open))}><Icon n="chevron-right" z={14} className="tw" />{w.more.open ? 'Show fewer' : `${w.more.n} more waiting`}</button>}</>
}
export const RowView = memo(({ r, chat, last, openAt }: { r: Row; chat: Chat; last: boolean; openAt: OpenAt; /** Goes up when something is opened or folded, so that the rows look again. */ opened: number }) => {
  // Its times change with the clock setting.
  useSettings()
  const [undo, setUndo] = useState(false)
  // Only this answer matters here, so that typing in one message doesn't draw every row again.
  const edits = useSyncExternalStore(editing.s.sub, () => r.k === 'me' && !r.unsent && !chat.helper && r.seq !== undefined && editing.open(chat.task)?.message === r.id)
  switch (r.k) {
    case 'me': return edits ? <div className="me"><Suspense fallback={<div className="bubble">{r.text}</div>}><EditMe id={chat.task} openAt={openAt} /></Suspense></div> : <Yours r={r} chat={chat} openAt={openAt} />
    case 'work': return <WorkRow r={r} chat={chat} openAt={openAt} />
    case 'ready': return <Suspense fallback={<div className="ready-w" />}><ReadyRow r={r} chat={chat} openAt={openAt} /></Suspense>
    // All at once: while it is being written you only see that, then the whole answer at once.
    case 'say': return <div className="say">{r.live && settings.answers === 'once' ? <p className="writing" role="status">Writing the answer…</p> : <WithPictures chat={chat} of={r.key} live={r.live}><Markdown text={r.text} live={r.live} /></WithPictures>}</div>
    case 'pics': return <div className="work"><Shots of={[r]} chat={chat} /></div>
    case 'plan': return <WithPictures chat={chat} of={r.key}><PlanRow title={r.title} text={r.text} chat={chat} /></WithPictures>
    case 'line': {
      if (r.made) return <Suspense fallback={null}><Made m={r.made} at={r.at} chat={chat} /></Suspense>
      const open = chat.open.get(r.key) ?? false, back = brought.has(r.after), redo = r.undone && !back && <span><Redo chat={chat} id={r.key} one={/^1 /.test(r.text)} /></span>, inner = <>{r.icon === 'fail' ? <Mark s="fail" /> : <Icon n={lineIcon[r.icon]} z={16} className={cx('wide', r.icon === 'yes' && 'grn', r.icon === 'merge' && 'vio')} />}<span>{(back || r.soft) && <i>{back ? 'Brought back' : r.soft} </i>}<bdi>{r.code ? inline(r.text, !r.raw && !r.left) : shown(r.text)}</bdi></span><small>{clock(r.at)}</small></>
      return r.raw || r.left ? <div className={cx('info', r.icon)}><button type="button" aria-expanded={open} onClick={() => openAt(() => chat.open.set(r.key, !open))}>{inner}<Icon n="chevron-right" z={14} className="tw" /></button>{redo}{r.kept && <BringPart task={chat.task} kept={r.kept} />}{r.away && <span><PutBack task={chat.task} paths={r.away} /></span>}{open && (r.left ? <ul className="why-l">{r.left.map((x) => <li key={x.path}>{x.path && <Icon n={fileIcon(x.path)} z={14} />}<span>{x.path && <Path p={x.path} />}{x.why && <small>{shown(x.why)}</small>}</span></li>)}</ul> : <pre className="raw" tabIndex={0}><Linked text={r.raw ?? ''} /></pre>)}</div>
        : <div className={cx('info', r.icon)}>{inner}{r.q && <span className="take"><TakeBack q={r.q} chose={r.chose} alone={r.alone} /></span>}{redo}{r.kept && <BringPart task={chat.task} kept={r.kept} />}{r.from && <FromChat id={r.from} task={chat.task} />}{r.away && <span><PutBack task={chat.task} paths={r.away} /></span>}</div>
    }
    case 'foot': {
      const t = world.tasks.get(chat.task)
      const answer = () => { const l = chat.rows.list, i = l.indexOf(r), from = l.findLastIndex((x, n) => n < i && (x.k === 'me' || x.k === 'foot')); return l.slice(from + 1, i).flatMap((x) => (x.k === 'say' ? [x.text] : [])).join('\n\n') }
      // Files from before a merge don't go back: that would also take out what others did since.
      const before = () => { const l = chat.rows.list; return l.indexOf(r) < l.findLastIndex((x) => x.k === 'line' && x.icon === 'merge') }
      // In your own folder the work is done: the last answer says so in one line, with Undo. Older ones have it in their own line.
      const here = !!t && direct(t)
      return <>{t?.project && r.files > 0 && !chat.helper && !t.deleted && <Suspense fallback={null}><MadeCards task={t} chat={chat} foot={r} /></Suspense>}{here && last && r.files > 0 && <DoneLine task={t} commit={r.commit} last />}<div className={cx('foot', last && 'last')}><span>{clock(r.at)} · {took(r.ms)}</span>
        <CopyB lab="Copy the answer" text={answer} md />
        {t && !t.deleted && !chat.helper && <B k="gho" h={26} icon="git-branch" lab="New chat from here" onClick={() => { const l = chat.rows.list, id = answerAt(chat.rows, l.indexOf(r)); if (id) void branch(t, id) }} />}
        {r.commit && r.files > 0 && t && t.state !== 'merged' && t.state !== 'merging' && !before() && !(here && last) && (here ? <B k="gho" h={26} icon="history" lab="Undo everything from this message on" onClick={() => undoWork(t, r.commit)} /> : <span className="drop"><B k="gho" h={26} icon="history" lab="Put the files back as they were before this" data-opens={undo ? 'on' : undefined} onClick={() => setUndo(!undo)} />
          {undo && <UndoTurn task={t} commit={r.commit} files={r.files} close={() => setUndo(false)} />}</span>)}
      </div></>
    }
  }
})
