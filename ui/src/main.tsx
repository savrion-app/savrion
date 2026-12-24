import './idle'
import './latin'
import { afterStart } from './after-start'
import { StrictMode, Suspense } from 'react'
import { createRoot } from 'react-dom/client'
import { HaltCard, NextStep, PlanRow, QuestionCard } from './ask'
import { Said } from './quotes'
import { Busy, ChatView, colours, Ghosts, History, Panel, Todo } from './chat-parts'
import { hearPages } from './browse'
import { ChecksHost } from './checks-open'
import { SetupHost } from './setup-open'
import { Chips } from './files'
import { part, piece } from './part'
import { moreIcons } from './kit/icons'
import { B, Menu } from './kit/kit'
// Of the code in a message (md.tsx). In the first styles, or a chat would wait for them before its own file is even asked for.
import './codebox.css'
import { readLists } from './composer'
import { Speak, TaskTitle, TitleBar, Toast } from './frame'
import { useKeys } from './keys'
import { connect, type Link, watchWindows } from './link'
// Its styles are needed for the first picture; the movement itself comes a moment later, in a file of its own.
import './where.css'
import './motion.css'
import { search, sSearch, toggle } from './nav'
import { laterBox } from './putaway'
import { DiffBox } from './row-tools'
import { NewTask } from './start'
import { FeedbackHost } from './feedback-open'
import { GoHost } from './going'
import { FolderHost, inPlace } from './where'
import { Safe } from './safe'
import { ProjectFilter, projectMenu, Sidebar, Usage } from './side'
import { chatOf, keep, mine, recall, Signal, sTrouble, sWorld, trouble, use, useSignal, world } from './store'
import type { BackingUp } from './backing-up'
import { begin, toldHours, useSettings } from './theme'
import { cols, go, leave, narrow, reopen, row, say, screens, ui, useUi, useView, view } from './ui'

// Only what the first screen needs is in the first file. The other screens come in files of their own, read as soon as the window is idle,
// so that opening them later doesn't wait.
const Settings = part(() => import('./settings').then((m) => m.Settings)), Overview = part(() => import('./overview').then((m) => m.Overview)), OverviewBar = part(() => import('./overview').then((m) => m.OverviewBar))
const Automations = part(() => import('./autos').then((m) => m.Automations)), Plugins = part(() => import('./plugins').then((m) => m.Plugins))
// Everything about GitHub is in files of its own too.
const Pulls = part(() => import('./pulls').then((m) => m.Pulls)), PullsBar = part(() => import('./pulls').then((m) => m.PullsBar)), Issues = part(() => import('./issues').then((m) => m.Issues)), IssuesBar = part(() => import('./issues').then((m) => m.IssuesBar)), PullView = part(() => import('./pull').then((m) => m.PullView)), PullBar = part(() => import('./pull').then((m) => m.PullBar)), ToPull = part(() => import('./topull').then((m) => m.ToPull))
const Review = part(() => import('./review').then((m) => m.Review)), Search = part(() => import('./palette').then((m) => m.Search))
const Split = part(() => import('./split').then((m) => m.Split))
// Find and the right click menu are only used after a key or a click, so they come with the rest.
const FindLater = part(() => import('./find').then((m) => m.FindInChat)), MenusLater = part(() => import('./menus').then((m) => m.RightClick)), KeysLater = part(() => import('./shortcuts').then((m) => m.Shortcuts))
const LaterBox = part(() => import('./later').then((m) => m.default))
function Shelf() { useSignal(laterBox.s); return laterBox.of ? <Suspense fallback={null}><LaterBox key={laterBox.of.join()} /></Suspense> : null }
const FindInChat = ({ id }: { id: string }) => <Suspense fallback={null}><FindLater id={id} /></Suspense>, RightClick = () => <Suspense fallback={null}><MenusLater /></Suspense>, Shortcuts = () => <Suspense fallback={null}><KeysLater /></Suspense>
// Pieces of a chat that not every chat shows. They are read with the rest, and a chat that opens before that waits for them.
const pieces = [ChatView, TaskTitle, Chips, Panel, QuestionCard, NextStep, HaltCard, PlanRow, Said, Todo, Busy]
// A chat is what people open first, so its files come before the other screens.
const warmChat = () => { for (const p of [{ wait: History.read }, ...pieces]) p.wait()?.catch(() => {}) }
// `data-parts` tells the tests that every screen can be drawn at once.
// A window with one chat only reads what it can show.
// Warm chat first once the composer has painted. Opening or restoring a chat can still request its pieces immediately.
const preload = async () => {
  // A slow history file should not hold up the composer or unrelated screens.
  const history = History.read().then(() => true, () => false)
  const chat = await Promise.allSettled(pieces.map(p => p.wait()))
  const rest = [...(mine ? [] : [Settings, Overview, OverviewBar, ProjectFilter, Usage, Automations, Plugins, Pulls, PullsBar, Issues, IssuesBar, PullView, PullBar, Search, Split, { read: () => import('./dragchat') }, { read: () => import('./agents-new').then((m) => m.begin()) }, { read: projectMenu }]), Menu, Review, ToPull, FindLater, MenusLater, KeysLater, LaterBox, DiffBox, colours, ...inPlace, { read: readLists }]
  // The rest waits for a quiet moment: read at once, all of it stands between a first click and its chat on a slow computer.
  await new Promise((r) => requestIdleCallback(r, { timeout: 2000 }))
  const screens = await Promise.allSettled(rest.map(p => p.read()))
  if (await history && [...chat, ...screens].every(p => p.status === 'fulfilled')) {
    document.documentElement.dataset.parts = ''
  }
}
screens.wait = (v) => { const l = v.at === 'chat' ? (row.ids.length > 1 ? [...pieces, Split] : pieces) : v.at === 'settings' ? [Settings] : v.at === 'overview' ? [Overview, OverviewBar, ProjectFilter] : v.at === 'review' ? [TaskTitle, Review] : v.at === 'pulls' ? [Pulls, PullsBar, ProjectFilter] : v.at === 'issues' ? [Issues, IssuesBar, ProjectFilter] : v.at === 'pull' ? [PullView, PullBar] : v.at === 'send' ? [TaskTitle, ToPull] : v.at === 'autos' || v.at === 'auto' ? [Automations] : v.at === 'plugins' ? [Plugins] : []; const w = l.map((x) => x.wait()).filter(Boolean); return w.length ? Promise.all(w) : null }
/// Search draws nothing while it's closed. Its keys live in useKeys.
function Find() { useSignal(sSearch); return search.open ? <Safe part="extra" name="search" off={() => toggle(false)}><Suspense fallback={null}><Search /></Suspense></Safe> : null }

/// What this computer lacks. Nearly always nothing, and then it isn't even loaded.
const ComputerLater = part(() => import('./computer').then((m) => m.default))
function Computer() { useSignal(sWorld); useSignal(sTrouble); return world.waits.length || trouble.now ? <Suspense fallback={null}><ComputerLater /></Suspense> : null }

/// What is new in a new version of Savrion.
const NewVersion = part(() => import('./update').then((m) => m.NewVersion)), NewHost = () => <Suspense fallback={null}><NewVersion /></Suspense>

/// Instead of the small messages, when their file can't be read while somebody works. It takes nothing away, and it's not in that file.
const Lost = () => <div className="toast lost" role="alert">Messages can’t be shown.<B h={26} onClick={() => location.reload()}>Load the window again</B></div>
/// Each of these by itself: when one can't be drawn it stays away until the next screen, and nothing else notices.
const Extras = ({ at, folder }: { at: string; folder?: boolean }) => <>{([['toast', Toast], ...(mine ? [] : [['computer', Computer] as const, ['new', NewHost] as const]), ['speak', Speak], ['shortcuts', Shortcuts], ['find', Find], ['later', Shelf], ['menus', RightClick], ['checks', ChecksHost], ['go', GoHost], ['feedback', FeedbackHost], ['setup', SetupHost], ...(folder ? [['folder', FolderHost] as const] : [])] as const).map(([name, X]) => <Safe key={name} at={at} part="extra" name={name} or={name === 'toast' && <Lost />}><X /></Safe>)}</>
/// Also on the screens before the first list. Without this, a file of the shortcuts that couldn't be read took the whole window.
/// Not so for Toast: without it there is no Undo and no question before deleting, so then the window has to say that it broke.
const Keys = () => <Safe part="extra" name="shortcuts"><Shortcuts /></Safe>
/// While the engine backs up the chats before this version changes how they are saved. Until then nothing can open, so
/// this screen comes even before a list that was kept: a window that shows chats but opens none looks as if it hangs.
let backingUp: BackingUp | null = null
const sBackup = new Signal()
// Its words and bar come in a file of their own: only an upgrade that backs up shows them, so the first script stays small.
const Backup = piece<{ b: BackingUp }>(() => import('./backup-screen').then((m) => m.Backup))
/// A chat whose files are still on their way from a slow disk: grey lines after a moment, instead of an empty window or the last chat.
const ChatWait = ({ id }: { id: string }) => { const t = world.tasks.get(id); return <div className="chat"><div className="chat-mid loading"><Ghosts chat={t && view().at === 'chat' ? chatOf(t) : undefined} /></div></div> }
function App() {
  useKeys(); useSignal(sWorld); useSignal(sBackup)
  const u = useUi(), v = useView(), right = useSettings().sidebar === 'right'
  // After every hook: a return before one of them crashed the page when the backup began (fewer hooks than before).
  if (!world.ready && backingUp?.on) return <main className="app first-app"><TitleBar bare /><Backup b={backingUp} /><Toast /><Keys /></main>
  const at = v.at === 'settings' ? v.at : JSON.stringify(v)
  if (v.at === 'settings') return <div className="app"><Safe key="settings" part="page" name="settings"><Suspense fallback={null}><Settings page={v.page} project={v.project} open={(page, project) => go({ at: 'settings', page, ...(project && { project }) })} leave={leave} /></Suspense></Safe><Extras at={at} /></div>
  // Before the engine answers, the last known list is there. Without one this stays empty instead of guessing.
  if (!world.ready && !world.projects.size && !world.tasks.size) return <main className="app first-app"><TitleBar bare /><Toast /><Keys /></main>
  // On the right the sidebar comes after the work in the page too, so that Tab and a screen reader go the way you see.
  const side = !mine && (narrow() ? u.over === 'side' : u.side) && <Safe key="side" at={at} part="side" name="side"><Sidebar /></Safe>
  return (
    <div className="app">
      {!right && side}
      {cols().length ? <Safe key="row" at="row" name="screen"><Suspense fallback={<main><TitleBar /><div className="body">{'task' in v && <ChatWait id={v.task} />}</div></main>}><Split /></Suspense></Safe> : v.at === 'autos' || v.at === 'auto' ? <Safe key={at} part="page" name="autos"><main><Suspense fallback={<TitleBar />}><Automations one={v.at === 'auto'} id={v.at === 'auto' ? v.id : undefined} /></Suspense></main></Safe> : v.at === 'plugins' ? <Safe key="plugins" at={at} part="page" name="plugins"><main><Suspense fallback={<TitleBar />}><Plugins item={v.item} /></Suspense></main></Safe> : <main>
        <Safe at={at} part="bar" name="bar">{v.at === 'overview' ? <Suspense fallback={<TitleBar />}><OverviewBar /></Suspense> : v.at === 'pulls' || v.at === 'issues' || v.at === 'pull' ? <Suspense fallback={<TitleBar />}>{v.at === 'pulls' ? <PullsBar /> : v.at === 'issues' ? <IssuesBar /> : <PullBar project={v.project} number={v.number} />}</Suspense> : v.at === 'new' ? <TitleBar /> : <TaskTitle key={v.task} id={v.task} />}</Safe>
        <div className="body"><Safe key={at} name="screen"><Suspense fallback={v.at === 'chat' || v.at === 'review' ? <ChatWait id={v.task} /> : null}>{v.at === 'overview' ? <Overview /> : v.at === 'pulls' ? <Pulls /> : v.at === 'issues' ? <Issues /> : v.at === 'pull' ? <PullView project={v.project} number={v.number} /> : v.at === 'send' ? <ToPull key={v.task} id={v.task} /> : v.at === 'new' ? <NewTask /> : v.at === 'chat' ? <ChatView key={v.task} id={v.task} /> : <Review key={v.task} id={v.task} file={v.file} />}</Suspense></Safe></div>
      </main>}
      {right && side}
      {v.at === 'chat' && <Safe at={at} part="extra" name="in chat"><FindInChat id={v.task} /></Safe>}
      <Extras at={at} folder />
    </div>
  )
}

begin()
// What was kept can come from another version. Without it the window starts like new, and the engine sends everything again.
try { recall(); reopen() } catch (e) { console.warn(e) }
afterStart(document.getElementById('root')!, () => view().at === 'new', preload,
  mine ? undefined : () => void import('./appicon').then((m) => m.follow()), warmChat)
if (!CSS.supports('field-sizing', 'content')) void import('./growing').then((m) => m.grow())
requestIdleCallback(() => void import('./motion').then((m) => m.beginMotion()), { timeout: 1000 })
// Whether this computer has a microphone. That only counts them, and opens none.
requestIdleCallback(() => void import('./dictation').then((m) => m.begin(), () => {}), { timeout: 3000 })
/// The clock setting of this computer can change while Savrion is open.
function followClock(l: Link) { const ask = () => void l.clockHours?.().then(toldHours, () => {}); ask(); addEventListener('focus', ask) }
async function draw() {
  // Messages that wait for their agent go on waiting.
  if (!mine && keep.get('early', null)) await import('./early').catch(() => {})
  if (!mine && keep.get('draft:interrupted', null)) {
    try { (await import('./follow-start')).recoverInterrupted() } catch { say('Check the last task before sending again', { bad: true }) }
  }
  createRoot(document.getElementById('root')!).render(<StrictMode><Safe part="whole" name="whole"><App /></Safe></StrictMode>)
}
// The screen you left is drawn at once and whole, so its files are read first. That takes a few milliseconds from the disk, and never more than half a second.
// The rows of a chat are waited for too, so that they don't come after its box.
const first = view().at === 'chat' ? Promise.all([screens.wait?.(view()), History.read().catch(() => {})]) : screens.wait?.(view())
// md.tsx needs its reader the moment it is there, so that an answer isn't shown as plain paragraphs first.
void import('./reader').catch(() => {})
void moreIcons()
if (first) void Promise.race([first, new Promise((r) => setTimeout(r, 500))]).then(draw, draw); else draw()
void connect().then((l) => { l.onBackup?.((b) => { backingUp = b; sBackup.fire() }); watchWindows(l, () => import('./windows')); use(l); hearPages(); followClock(l); if (ui.zoom !== 1) l.window.zoom(ui.zoom); void l.cameBack?.().then((was) => { if (was) say(was === 'page' ? 'The window had stopped. It’s back, with everything as it was' : 'The window had stopped and is back. What you typed in the last minutes may be gone', { bad: true }) }) })
