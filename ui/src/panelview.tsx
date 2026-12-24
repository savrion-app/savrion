import { lazy, type ReactNode, Suspense, useEffect, useLayoutEffect, useRef } from 'react'
import { agentAt, hasSite, sites, sWeb } from './browse'
import { B, count, cx, Icon } from './kit/kit'
import { Over, Pm } from './kit/more'
import type { IconName } from './kit/icons'
import { MergeLine, ReadyActs } from './merge'
import { Ghost, type Opened, useFiles } from './panel'
import { part } from './part'
import { ask, busy, shell, terms, sTerms, useSignal, world } from './store'
import { keyOf, onRight } from './theme'
import { spotName } from './spots'
import type { Spot, Task } from './types'
import { bigPanel, dragEdge, DUR, go, medium, move, openTab, panels, panelWidth, set, tabs, togglePanel, type Tab, useLayer, useUi } from './ui'
import { direct } from './works'

const elsewhereWords = (x: Spot) => (x.kind === 'cloud' ? 'This task runs in the cloud. You see its files on chatgpt.com/codex, or in the pull request that you ask it for.' : `This task runs on ${spotName(x)}, so its files are there. Ask the agent what it changed.`)
/// What a plan says itself about when it is done and which files it touches. Only from its own headings, never guessed.
const goalOf = (t: Task) => { const p = t.question?.kind === 'plan' ? t.question.plan : null; return p && (p.done_when?.trim() || p.will_change.length) ? p : null }
// The files and the terminals come when you first open them.
const Files = lazy(() => import('./filetab')), Term = lazy(() => import('./term')), Web = lazy(() => import('./web'))
// For a task in your own folder, or without one: Undo and Commit, and the files a chat made.
const DirectActs = part(() => import('./folder').then((m) => m.DirectActs)), MadeList = part(() => import('./folder').then((m) => m.MadeList))
// What stands in Changes. The panel itself is there at once.
const File = part(() => import('./changes').then((m) => m.File)), Goal = part(() => import('./changes').then((m) => m.Goal))
const CheckSummary = part(() => import('./changes').then((m) => m.CheckSummary)), DoneWhen = part(() => import('./changes').then((m) => m.DoneWhen)), Fits = part(() => import('./changes').then((m) => m.Fits))
const all: [Tab, string, IconName][] = [['changes', 'Changes', 'file-diff'], ['files', 'Files', 'file-code'], ['web', 'Browser', 'globe'], ['term', 'Terminal', 'square-terminal']]
/// Looks up once whether the project has pages. The tab is there for every task in a folder, where a website can run, and for a chat
/// without one only when it has something to show.
function useSite(t: Task, files: { path: string; state: string }[] | null) {
  useSignal(sWeb)
  const made = files?.filter((f) => f.state !== 'deleted' && /\.html?$/i.test(f.path)).map((f) => f.path).join('\n') ?? ''
  useEffect(() => {
    if (!shell()?.browser) return
    const set = (found: string[]) => { const now = [...new Set([...found, ...(made ? made.split('\n') : [])])]; if (now.join() !== (sites.get(t.id) ?? []).join()) { sites.set(t.id, now); sWeb.fire() } }
    if (!t.project) return set([])
    let on = true
    const find = (text: string) => ask({ cmd: 'files.find', args: { project: t.project!, task: t.id, text, first: [], limit: 20 } }).then((r) => (r.is === 'found' ? r.hits.map((h) => h.path) : []), () => [])
    // Only near the top: a page deep in a folder is mostly a template or a test, and one in a folder like dist was made by a tool.
    void Promise.all([find('.html'), find('package.json')]).then(([h, p]) => { if (!on) return; const pages = h.filter((x) => /\.html?$/i.test(x) && x.split('/').length < 3 && !/^(dist|build|out|coverage|target|node_modules|\.[^/]+)\//.test(x)); set([...pages, ...(pages.includes('index.html') ? p.filter((x) => x === 'package.json') : [])]) })
    return () => { on = false }
  }, [t.id, made])
  return hasSite(t)
}

export function Panel({ task, open, children }: { task: Task; open: Opened | null; children?: ReactNode }) {
  const { files, problem, state } = useFiles(task), el = useRef<HTMLElement>(null), over = medium()
  useUi(); useSignal(sTerms)
  const site = useSite(task, files), web = site || (!!shell()?.browser && task.works !== 'alone' && world.projects.has(task.project)), names = task.spot ? all.slice(0, 1) : web ? all : all.filter(([k]) => k !== 'web'), had = tabs.of.get(task.id), bySelf = site && agentAt.has(task.id), tab = task.spot ? 'changes' : had && (had !== 'web' || web) ? had : bySelf && !files?.length && !task.lines.files ? 'web' : 'changes', big = tabs.big && tab !== 'changes', live = [...terms.values()].filter((t) => t.task === task.id && t.alive).length
  useLayer(() => set('over', null), over)
  useLayer(() => bigPanel(false), big)
  // With the sidebar on the right it stands on the left: it comes from there, and its edge grows the other way.
  const out = onRight() ? -1 : 1
  useLayoutEffect(() => { if (over) move(el.current, [{ transform: `translateX(${40 * out}px)`, opacity: 0 }, {}], DUR.base) }, [])
  // The list is newer than the task's lines: Undo of an answer puts files back without changing them.
  const l = files ? files.reduce((n, f) => ({ files: n.files + 1, added: n.added + f.added, removed: n.removed + f.removed }), { files: 0, added: 0, removed: 0 }) : task.lines, ready = task.state === 'ready'
  // Until something changed there is nothing to show beside the chat. Opened by hand over a small window, it still says so.
  const bare = !l.files && !files?.length, goal = goalOf(task)
  const none = bare && !over && !children && !goal && !bySelf && !tabs.of.has(task.id)
  useLayoutEffect(() => { if (none) return; const n = (d: number) => { panels.n += d; panels.s.fire() }; n(1); return () => n(-1) }, [none])
  if (none) return null
  return <>
    {over && <div className="scrim panel-scrim" onPointerDown={() => set('over', null)} />}
    <aside ref={el} className={cx('panel', over && 'over', big && 'big', bare && 'bare-p')} style={{ width: over ? undefined : panelWidth(tab === 'term' || tab === 'web' || (tab === 'files' && tabs.file.has(task.id)) ? 588 : undefined) }} aria-label={names.find(([k]) => k === tab)![1]} data-part="panel">
      {!over && !big && <div className="grip" role="separator" aria-orientation="vertical" aria-label="Width of the panel" aria-valuenow={Math.round(panelWidth())} tabIndex={0} onPointerDown={(e) => { const w = panelWidth(); dragEdge(e, 'panelW', (d) => w - out * d) }} onDoubleClick={() => set('panelW', null)}
        onKeyDown={(e) => { const d = (e.key === 'ArrowLeft' ? 24 : e.key === 'ArrowRight' ? -24 : 0) * out; if (d) set('panelW', panelWidth() + d) }} />}
      <header className="panel-h"><div className={cx('tabs', (l.files > 9 || live > 1) && 'tight')} role="tablist" aria-label="Parts of the panel" onKeyDown={(e) => { const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0; if (!d) return; e.preventDefault(); const k = names[(names.findIndex(([x]) => x === tab) + d + names.length) % names.length][0]; openTab(k, false); e.currentTarget.querySelector<HTMLElement>(`[data-tab=${k}]`)?.focus() }}>
        {names.map(([k, name, icon]) => <button key={k} type="button" role="tab" data-tab={k} data-shot={k === 'changes' ? 'changes' : undefined} aria-selected={k === tab} tabIndex={k === tab ? 0 : -1} title={k === 'files' ? `Files, ${keyOf('files')}` : k === 'term' ? `Terminal, ${keyOf('term')}` : name} aria-label={k === 'changes' && l.files ? `Changes, ${count(l.files, 'file')}` : undefined} onClick={() => openTab(k, k !== 'files')}>
          <Icon n={icon} z={16} /><span>{k === 'changes' && task.works === 'alone' ? 'Made' : name}</span>{' '}{k === 'changes' && l.files > 0 ? <small>{l.files.toLocaleString('en')}</small> : k === 'term' && live > 1 ? <small>{live}</small> : null}</button>)}</div><span className="gap" />
        {over && <B k="gho" icon="x" lab="Close" onClick={togglePanel} />}</header>
      {tab !== 'changes' ? <Suspense fallback={<div className="panel-s"><Ghost /></div>}>{tab === 'files' ? <Files key={task.id} task={task} files={files} /> : tab === 'web' ? <Web key={task.id} task={task} /> : <Term key={task.id} task={task} />}</Suspense> : <><div className="panel-s scroll bare" tabIndex={-1}><Over>
        {problem && <p className="file-n">{problem.text}</p>}
        {!files && !problem && <Ghost n={2} />}
        {task.works === 'copy' && !!files?.length && task.state !== 'merging' && task.state !== 'merged' && <Suspense fallback={null}><Fits task={task} state={state} /></Suspense>}
        {goal ? <Suspense fallback={null}><Goal p={goal} /></Suspense> : <Suspense fallback={null}><DoneWhen task={task} files={!!files?.length} /></Suspense>}
        {task.works !== 'alone' && !!files?.length && (task.running_checks || !!task.checks?.length) && <Suspense fallback={null}><CheckSummary task={task} /></Suspense>}
        {task.works !== 'alone' && !!files?.length && <div className="sum-r"><span>{count(l.files, 'file')} changed</span><Pm a={l.added} d={l.removed} />{!ready && task.state !== 'merged' && <B k="gho" h={26} icon="eye" lab="Read the changes" onClick={() => go({ at: 'review', task: task.id })} />}</div>}
        {files?.length === 0 && !goal && <p className="nothing">{task.spot ? elsewhereWords(task.spot) : busy(task) ? 'Files appear here as soon as they change.' : 'Nothing has changed yet.'}</p>}
        {task.works === 'alone' && files && files.length > 0 ? <Suspense fallback={null}><MadeList task={task} files={files} /></Suspense> : files && files.length > 0 && <Suspense fallback={<Ghost />}>{files.map((f) => <File key={f.path} task={task} f={f} open={open?.path === f.path ? open : null} />)}</Suspense>}
      </Over></div>
      {direct(task) && l.files > 0 && <footer className="bar"><Suspense fallback={null}><DirectActs task={task} /></Suspense></footer>}
      {(ready || task.state === 'merging') && <footer className="bar">
        {ready ? <ReadyActs task={task} /> : <MergeLine task={task} chat />}</footer>}</>}
      {children}
    </aside>
  </>
}
