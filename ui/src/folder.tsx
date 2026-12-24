import { useEffect, useRef, useState } from 'react'
import { canLook, stopLook } from './ai-review'
import { tell, useOnce } from './ask'
import { pic, showPictures, shows, Thumb, useGone } from './files-show'
import { agentName, ask, busy, chatOf, shell, useSignal, world } from './store'
import { B, clock, count, cx, Dialog, Icon, Menu, type MenuItem } from './kit/kit'
import { base, fileIcon, Pm } from './kit/more'
import { useFiles } from './panel'
import { Path } from './row-parts'
import { shown, shownName } from './shown'
import { showsHere } from './see'
import { addProject } from './start'
import { short } from './tasks'
import type { CommitDraft, FileChange, LeftAlone, Problem, Project, Task, Undo, WorksIn } from './types'
import { act, go, openTab, openTask, say, showFile, told, unsay } from './ui'
import { treeOf } from './tree'
import { asked, brought, direct, openCommit, undoWork } from './works'
import { inFolders } from './system-words'
import './folder.css'

/// What you can do with work that is already in your own folder, or in a chat without one. Read when you first need it.

// ---------- Undo

const backs = (u: Undo) => u.back.length + u.part.length
/// First looks what would happen. Only when it can't put back everything there is a question.
export async function undo(t: Task, from: string | null, files: string[] | null) {
  // A second press on the same Undo does nothing. One on the next file does, however fast you go.
  const key = JSON.stringify([t.id, from, files])
  if (going.has(key)) return
  going.add(key)
  try { await look(t, from, files) } finally { setTimeout(() => going.delete(key), 400) }
}
const going = new Set<string>()
async function look(t: Task, from: string | null, files: string[] | null) {
  const r = await tell({ cmd: 'task.undo', args: { task: t.id, from, files, look: true } })
  if (r?.is !== 'undo') return
  // One file of the list of changes has these words right under its name already.
  const told = files?.length === 1 && t.works === 'folder'
  if (r.undo.left.length || (r.undo.maybe?.length && !told)) asked.set({ is: 'left', task: t.id, from, files, undo: r.undo })
  else if (!backs(r.undo)) say('There’s nothing left to put back')
  else await now(t, from, files)
}
/// Does it, and says it with a way back. That way back is an Undo too, of the moment right before this one.
async function now(t: Task, from: string | null, files: string[] | null) {
  const r = await tell({ cmd: 'task.undo', args: { task: t.id, from, files, look: false } })
  if (r?.is !== 'undo') return
  const n = backs(r.undo), part = r.undo.part
  if (!n) return say('There’s nothing left to put back')
  say(`${n === 1 ? `${shownName(base([...r.undo.back, ...part][0]))} is` : `${count(n, 'file')} are`} as before${part.length ? `. Later changes in ${part.length === 1 ? shownName(base(part[0])) : count(part.length, 'file')} stayed` : ''}`, { as: 'undo:' + t.id, undo: () => void redo(t) })
}
/// Takes the last Undo of this task back.
export async function redo(t: Task) {
  const e = chatOf(t).events.findLast((e) => e.type === 'files.undone')
  if (e?.type !== 'files.undone') return say('Savrion can’t find that moment in the chat anymore', { bad: true })
  // Before the call, because the line in the chat comes before the answer.
  brought.add(e.data.commit)
  const r = await tell({ cmd: 'task.undo', args: { task: t.id, from: e.data.commit, files: null, look: false } })
  if (r?.is !== 'undo' || !backs(r.undo)) brought.drop(e.data.commit)
  // Nothing happened, so the chat has no line about it. Then this says why.
  if (r?.is === 'undo' && !backs(r.undo)) return r.undo.left.length ? asked.set({ is: 'left', task: t.id, from: e.data.commit, files: null, undo: r.undo }) : say('There’s nothing left to bring back')
  if (r?.is === 'undo') say(r.undo.left.length ? `${count(r.undo.left.length, 'file')} couldn’t come back. The chat says why` : 'The changes are back', { bad: r.undo.left.length > 0, as: 'undo:' + t.id })
}

const Why = ({ l }: { l: LeftAlone[] }) => <ul className="why-l">{l.map((x) => <li key={x.path}><Icon n={fileIcon(x.path)} z={14} /><span><Path p={x.path} /><small>{shown(x.why)}</small></span></li>)}</ul>

function Left({ task, from, files, undo: u }: { task: Task; from: string | null; files: string[] | null; undo: Undo }) {
  // What changed while a command ran can be what you saved yourself at that moment. Only you know, so each can be left out.
  const maybe = u.maybe ?? [], [out, setOut] = useState<string[]>([]), all = backs(u), n = all - out.length, close = () => asked.set(null), one = u.left.length === 1, left = u.left.length > 0
  // A folder that Git leaves out comes as one line, with thousands of files in it.
  const dirs = u.left.filter((x) => x.path.endsWith('/')).length, what = !dirs ? 'file' : dirs === u.left.length ? 'folder' : 'place'
  // What can't go back is named as well, so that the line in the chat still says it.
  const go2 = () => { close(); void now(task, from, out.length ? [...u.back, ...u.part, ...u.left.map((x) => x.path)].filter((p) => !out.includes(p)) : files) }
  const title = !left ? `Undo ${count(all, 'file')}?` : all ? `${count(u.left.length, what)} can’t be put back` : one ? `This ${what} can’t be put back` : `These ${what}s can’t be put back`
  return <Dialog label={title} close={close} className="fold-d"><h2>{title}</h2>
    {left && <Why l={u.left} />}
    {maybe.length > 0 && <div role="group" aria-labelledby="may-t"><p id="may-t">{maybe.length === 1 ? 'This one changed while a command ran. If you saved it yourself, leave it out.' : 'These changed while a command ran. If you saved one of them yourself, leave it out.'}</p>
      <ul className="com-l">{maybe.map((p) => { const on = !out.includes(p); return <li key={p}><label><input type="checkbox" checked={on} onChange={() => setOut(on ? [...out, p] : out.filter((x) => x !== p))} /><Path p={p} /></label></li> })}</ul></div>}
    {left && n > 0 && <p>{n === 1 ? 'The other file goes' : `The other ${count(n, 'file')} go`} back to how {n === 1 ? 'it was' : 'they were'}. The chat stays.</p>}
    <div className="acts">{all > 0 ? <><B h={32} onClick={close}>Leave everything</B><B data-first k="pri" h={32} icon="undo-2" off={!n} onClick={go2}>{left ? `Undo the other ${n === 1 ? 'one' : n}` : `Undo ${count(n, 'file')}`}</B></> : <B data-first h={32} onClick={close}>Close</B>}</div></Dialog>
}

// ---------- Commit

type Me = { name: string; email: string; all: boolean }
function Who({ who, set, done }: { who: Me; set: (w: Me) => void; done: () => void }) {
  const first = useRef<HTMLInputElement>(null)
  useEffect(() => { first.current?.focus() }, [])
  const key = (e: React.KeyboardEvent) => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) { e.preventDefault(); done() } }
  return <div className="com-w" role="group" aria-labelledby="who-t" aria-describedby="who-s"><b id="who-t">Who are the commits from?</b><small id="who-s">They stand next to every commit, also for others who see the project.</small>
    <label><span>Name</span><input ref={first} className="com-i" type="text" autoComplete="off" spellCheck={false} value={who.name} onChange={(e) => set({ ...who, name: e.target.value })} onKeyDown={key} /></label>
    <label><span>Email</span><input className="com-i" type="email" autoComplete="off" spellCheck={false} value={who.email} onChange={(e) => set({ ...who, email: e.target.value })} onKeyDown={key} /></label>
    <label className="com-a"><input type="checkbox" checked={who.all} onChange={(e) => set({ ...who, all: e.target.checked })} /><span>Use for all my projects</span></label></div>
}
export function MergeName({ project, close, saved }: { project: string; close: () => void; saved: () => void }) {
  const [who, set] = useState<Me>({ name: '', email: '', all: false }), [bad, error] = useState(''), [going, once] = useOnce()
  const name = who.name.trim(), email = who.email.trim()
  const save = () => {
    if (!name || !email) return document.querySelector<HTMLInputElement>(name ? '.com-i[type=email]' : '.com-i')?.focus()
    once(() => ask({ cmd: 'git.name', args: { project, name, email, all: who.all } }).then(saved, (p: Problem) => error(p.text)))
  }
  return <Dialog label="Set Git name and email" close={() => { if (!going) close() }} className="fold-d"><h2>Git needs your name and email to merge</h2>
    <Who who={who} set={set} done={save} />
    {bad && <p className="fold-e" role="alert">{bad}</p>}
    <div className="acts"><span className="gap" /><B off={going} onClick={close}>Cancel</B><B k="pri" off={going || !name || !email} onClick={save}>Save and merge</B></div>
  </Dialog>
}
/// The text above it is made of the chat and costs nothing. This is the other way: the agent of the task writes one, after a click.
function WriteIt({ task, leave, text, set }: { task: Task; leave: string[]; text: string; set: (t: string) => void }) {
  const [on, setOn] = useState(false), [said, setSaid] = useState<string | null>(null), [before, setBefore] = useState<string | null>(null), now = useRef(text), here = useRef(true), who = agentName(task.agent)
  now.current = text
  // Closed while it writes: nobody reads it anymore, so it stops.
  const goes = useRef(false)
  useEffect(() => { here.current = true; return () => { here.current = false; if (goes.current) stopLook(task.id) } }, [])
  const a = world.agents.find((x) => x.kind === task.agent)
  if (!a || !canLook(a)) return null
  const write = async () => {
    if (goes.current) return
    goes.current = true; setOn(true); setSaid(null)
    try {
      const r = await ask({ cmd: 'task.commit.write', args: { task: task.id, leave } })
      if (r.is === 'text' && here.current) { setBefore(now.current); set(r.text) }
    } catch (p) { if (here.current) setSaid((p as Problem).text) } finally { goes.current = false; if (here.current) setOn(false) }
  }
  return <div className="com-g">
    {on ? <><span role="status">{who} writes a message…</span><B k="gho" h={26} icon="stop" onClick={() => stopLook(task.id)}>Stop</B></>
      : <><B h={26} icon="pencil" onClick={() => void write()}>Write it for me</B>{before !== null && before !== text && <B k="gho" h={26} icon="undo-2" onClick={() => { const t = before; setBefore(null); set(t) }}>Put my text back</B>}
        <span role={said ? 'status' : undefined}>{said ?? `${who} reads these changes and uses its plan. Nothing is committed yet.`}</span></>}
  </div>
}
function Commit({ task }: { task: Task }) {
  const [d, setD] = useState<CommitDraft | null>(null), [bad, setBad] = useState<Problem | null>(null), [text, setText] = useState<string | null>(null), [out, setOut] = useState<string[]>([]), [who, setWho] = useState<Me | null>(null), [going, once] = useOnce(), close = () => asked.set(null), el = useRef<HTMLTextAreaElement>(null)
  const read = () => ask({ cmd: 'task.commit.draft', args: { task: task.id } }).then((r) => { if (r.is === 'commit_draft') { setD(r.draft); setText((t) => t ?? r.draft.message) } }, (p: Problem) => setBad(p))
  useEffect(() => { void read() }, [])
  useEffect(() => { if (d) { el.current?.focus(); el.current?.setSelectionRange(0, 0) } }, [!d])
  const go2 = () => {
    if (!d || !text?.trim() || out.length === d.files.length) return
    const me = who && { name: who.name.trim(), email: who.email.trim() }
    if (me && (!me.name || !me.email)) return document.querySelector<HTMLInputElement>(me.name ? '.com-i[type=email]' : '.com-i')?.focus()
    once(() => (me ? ask({ cmd: 'git.name', args: { project: task.project, ...me, all: who!.all } }).then(() => { setWho(null); setBad(null) }) : Promise.resolve()).then(() => ask({ cmd: 'task.commit', args: { task: task.id, seen: d.state, message: text.trim(), leave: out } })).then(() => { close(); say(`Committed on ${shownName(d.branch)}`) }, (p: Problem) => {
      // Git has to know who a commit is from. That's asked here, once, and never guessed.
      if (p.kind === 'git_name') return setWho({ name: '', email: '', all: false }), setBad(null)
      setBad(p); return read()
    }))
  }
  const n = d ? d.files.length - out.length : 0
  return <Dialog label="Commit" close={close} className="fold-d commit"><h2>Commit{d && <small> on {shownName(d.branch)}</small>}</h2>
    {bad && <p className="fold-e" role="alert">{bad.text}</p>}
    {who && <Who who={who} set={setWho} done={go2} />}
    {!d && !bad && <p className="dim" role="status">Writing a message…</p>}
    {d && <>
      <textarea ref={el} data-first dir="auto" aria-label="Message" rows={Math.min(9, Math.max(3, (text ?? '').split('\n').length + 1))} value={text ?? ''} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && e.ctrlKey) { e.preventDefault(); go2() } }} />
      {d.files.length > out.length && <WriteIt task={task} leave={out} text={text ?? ''} set={setText} />}
      <ul className="com-l" aria-label="Files">{d.files.map((f) => { const on = !out.includes(f.path); return <li key={f.path}><label><input type="checkbox" checked={on} onChange={() => setOut(on ? [...out, f.path] : out.filter((x) => x !== f.path))} /><Path p={f.path} /><Pm a={f.added} d={f.removed} /></label></li> })}</ul>
      {d.left.length > 0 && <details><summary>{count(d.left.length, 'file')} {d.left.length === 1 ? 'stays' : 'stay'} out</summary><Why l={d.left} /></details>}
      {d.files.length === 0 && <p>There’s nothing of this task to commit.</p>}</>}
    <div className="acts"><span className="dim">Only what this task changed. Your own changes stay as they are.</span><span className="gap" /><B h={32} onClick={close}>{d?.files.length || !bad ? 'Cancel' : 'Close'}</B>{!!d?.files.length && <B k="pri" h={32} keys="Ctrl Enter" off={going || !text?.trim() || !n || (!!who && !(who.name.trim() && who.email.trim()))} onClick={go2}>{who ? 'Save and commit' : `Commit ${count(n, 'file')}`}</B>}</div></Dialog>
}

// ---------- what is new on GitHub, in your own folder

/// When it can't, nothing changed: not half of it either. Then you see which files are in the way.
export async function getNew(p: Project) {
  if (going.has('new')) return
  going.add('new'); say(`Getting what’s new in ${shownName(p.name)}`, { as: 'new' })
  try {
    const r = await ask({ cmd: 'project.pull', args: { project: p.id } })
    if (r.is === 'pulled') say(r.commits ? `${count(r.commits, 'commit')} from ${shownName(r.from)} ${r.commits === 1 ? 'is' : 'are'} in your folder now, ${count(r.files, 'file')} changed` : `You already have everything from ${shownName(r.from)}`, { as: 'new' })
  } catch (e) { const x = e as Problem; if (x.detail) { const old = told.find((y) => y.as === 'new'); if (old) unsay(old.id); asked.set({ is: 'new', task: '', project: p, problem: x }) } else say(x.text, { bad: true, as: 'new' }) } finally { going.delete('new') }
}
function NotNew({ p, problem }: { p: Project; problem: Problem }) {
  const close = () => asked.set(null), files = (problem.detail ?? '').split('\n').map((x) => x.trim()).filter(Boolean), clash = problem.kind === 'merge_conflict'
  return <Dialog label="Nothing changed in your folder" close={close} className="fold-d"><h2>Nothing changed in your folder</h2><p>{shown(problem.text)}</p>
    {files.length > 0 && <ul className="why-l">{files.map((f) => <li key={f}><Icon n={fileIcon(f)} z={14} /><span><Path p={f} /></span></li>)}</ul>}
    {clash && <p>Commit what you want to keep. Then bring both together with Git, or undo your change in {files.length === 1 ? 'this file' : 'these files'} and try again.</p>}
    <div className="acts"><B h={32} onClick={close}>Close</B><B data-first k="pri" h={32} onClick={() => { close(); void getNew(p) }}>Try again</B></div></Dialog>
}

export function Asked() {
  const it = asked.it, t = it && world.tasks.get(it.task)
  if (it?.is === 'new') return <NotNew p={it.project} problem={it.problem} />
  if (!t) return null
  return it.is === 'commit' ? <Commit task={t} /> : <Left task={t} from={it.from} files={it.files} undo={it.undo} />
}

// ---------- in the list of changes

/// Under the name of a file: only what you'd want to know before you count on Undo.
export function FileWords({ task, f }: { task: Task; f: FileChange }) {
  const no = task.no_undo.find((x) => x.path === f.path), others = task.also.filter((x) => x.path === f.path).map((x) => world.tasks.get(x.task)).filter((t): t is Task => !!t && !t.deleted)
  const own = f.maybe && !no && !others.length
  if (!no && !others.length && !own) return null
  return <p className="file-w">{no && <span>Undo can’t put this back. {shown(no.why)}</span>}
    {others.map((t) => <span key={t.id}>Also changed by <button type="button" title={t.title} onClick={() => openTask(t)}>{shown(short(t.title, 44))}</button></span>)}
    {own && <span>It changed while a command ran, so it can also be your own change.</span>}</p>
}
/// A line for a whole folder isn't one file to put back.
export const FileUndo = ({ task, f }: { task: Task; f: FileChange }) => f.path.endsWith('/') ? null : <B k="gho" h={26} icon="undo-2" className="file-u" lab={`Undo ${shownName(base(f.path))}`} onClick={() => undoWork(task, null, [f.path])} />
/// Where a copy has Review and Merge. Here the work is done, so these are only offers.
/// The same way as for a copy: nothing is sent by this click, the page shows first what goes.
function ToGitHub({ task, off }: { task: Task; off: boolean }) {
  const { state } = useFiles(task), g = task.github, open = g?.pull && !g.merged ? g.pull : null, sent = open !== null && g!.state === state
  return <B k="gho" off={off} title={off ? `You can send it as soon as ${agentName(task.agent)} is done` : undefined} onClick={() => go(sent ? { at: 'pull', project: task.project, number: open! } : { at: 'send', task: task.id })}>{open === null ? 'Pull request' : sent ? `Pull request #${open}` : `Push to #${open}`}</B>
}
export function DirectActs({ task }: { task: Task }) {
  // The commit status follows the chat: a commit comes in as one of its events.
  const chat = chatOf(task); useSignal(chat.signal)
  const on = busy(task) || task.state === 'question', git = task.works === 'folder' && world.projects.get(task.project)?.base, last = chat.events.findLast((e) => e.type === 'commit.done' || e.type === 'turn.done' || e.type === 'files.undone')
  return <><B icon="undo-2" off={on} title={on ? `You can undo it as soon as ${agentName(task.agent)} is done` : undefined} onClick={() => undoWork(task)}>Undo everything</B>
    {git && last?.type !== 'commit.done' && <B k="gho" icon="git-commit" off={on} onClick={() => openCommit(task)}>Commit</B>}
    {git && <ToGitHub task={task} off={on} />}
    {git && <small className="bar-s" role="status">{last?.type === 'commit.done' ? <>Committed on <bdi className="mono">{shownName(last.data.branch)}</bdi>, {clock(last.at)}</> : 'Nothing of this is committed yet'}</small>}</>
}

// ---------- the files of a chat without a folder

const fails = (f: Promise<void> | undefined, or: string) => void f?.catch((e: Problem) => say(e?.text ?? or, { bad: true }))
const open = (t: Task, f: FileChange) => fails(shell()?.openEditor({ task: t.id, path: f.path, own: true }), 'Couldn’t open the file')
const where = (t: Task, f: FileChange) => fails(shell()?.showFolder({ task: t.id, path: f.path }), 'Couldn’t open the folder')
/// Windows asks before it replaces a file, so the engine doesn't have to.
async function save(t: Task, f: FileChange) {
  const to = await shell()?.saveAs(base(f.path))
  if (to && (await tell({ cmd: 'task.save', args: { task: t.id, path: f.path, to, over: true } }))) say(`Saved as ${shownName(to.split(/[\\/]/).at(-1)!)}`)
}
const PAGE = /\.html?$/i, READS = /\.(md|txt|json|[jt]sx?|css|py|sql|ya?ml|toml|log|ps1|sh)$/i
/// What the window opens in a program of its own (`opening` in apps/desktop/src/files.rs). It only points at anything else, such as a
/// zip, and then the button says that.
const OPENS = /\.(html?|pdf|docx|xlsx|pptx|[ct]sv|markdown|png|jpe?g|gif|webp|bmp|svg|mp[34]|m4[av]|mov|webm|mkv|avi|wav|aac|og[ag]|opus|flac)$/i, SVG = /\.svg$/i
function Made1({ task, f }: { task: Task; f: FileChange }) {
  // A picture that can't be loaded gets the icon of a file, like everything else here. Its small place has no room for words.
  useGone()
  const [menu, setMenu] = useState(false), p = pic(f.path, task.id), picture = fileIcon(f.path) === 'image', image = picture && shows(p), lost = picture && !!p.src && !image, name = shownName(base(f.path))
  // Everything that can be shown opens next to the chat. The rest has a program of its own, and that one is always in the menu.
  const opens = OPENS.test(f.path) || READS.test(f.path), svg = SVG.test(f.path) && image, here = showsHere(f.path)
  const read = (code = false) => { const s = treeOf(task.id).source; if (code) s.add(f.path); else s.delete(f.path); showFile(task.id, f.path); openTab('files', false) }, look = () => { if (image) showPictures([p], 0); else if (here || READS.test(f.path)) read(); else use() }
  // A drawing shows here. Outside Savrion only a browser draws one, and that would run what is in it.
  const use = () => (svg ? showPictures([p], 0) : here ? read() : opens ? open(task, f) : where(task, f)), says = opens ? 'Open' : 'Show in folder'
  return <li className="made-f"><button type="button" className="made-b" title={shownName(f.path)} onClick={look}>{image ? <span className="made-p"><Thumb p={p} /></span> : <Icon n={iconOf(f.path)} z={18} />}<span><b dir="auto">{name}</b><small>{lost ? `${kind(f.path)}, can’t be loaded` : f.why ?? kind(f.path)}</small></span></button>
    <B k="gho" onClick={use} aria-label={`${says}, ${name}`}>{says}</B><B k="gho" className="made-s" onClick={() => void save(task, f)} aria-label={`Save as, ${name}`}>Save as</B>
    <span className="drop down"><B k="gho" icon="ellipsis" lab={`More for ${name}`} aria-haspopup="menu" aria-expanded={menu} data-opens={menu ? 'on' : undefined} onClick={() => setMenu(!menu)} />
      {menu && <Menu className="end" label={name} close={() => setMenu(false)} items={[...(here ? [{ t: 'Open next to the chat', icon: 'eye', do: () => read() } as const] : []), ...(opens ? [{ t: PAGE.test(f.path) ? 'Open in the browser' : here ? 'Open in its own program' : 'Open', icon: svg ? 'eye' : 'external-link', do: here ? () => open(task, f) : use } as const] : []), ...(PAGE.test(f.path) || svg ? [{ t: 'Look at the code', icon: 'file-code', do: () => read(true) } as const] : []), { t: 'Show in folder', icon: 'folder', do: () => where(task, f) }, { t: 'Save as', icon: 'copy', do: () => void save(task, f) }, ...(direct(task) ? [null, { t: 'Undo this file', icon: 'undo-2', do: () => undoWork(task, null, [f.path]) } as const] : [])]} />}</span></li>
}
/// What plays and what is packed has no icon of its own among the files of a project.
const iconOf = (p: string) => (/^(Sound|Video)$/.test(kind(p)) ? 'play' : /\.zip$/i.test(p) ? 'archive' : fileIcon(p))
const kinds: [RegExp, string][] = [[/\.docx?$/i, 'Word document'], [/\.(odt|rtf)$/i, 'Document'], [/\.ods$/i, 'Sheet'], [/\.odp$/i, 'Presentation'], [/\.xlsx?$/i, 'Excel sheet'], [/\.pptx?$/i, 'Presentation'], [/\.pdf$/i, 'PDF'], [/\.(png|jpe?g|gif|webp|avif|bmp|svg|tiff?|heic)$/i, 'Picture'], [/\.(mp3|wav|m4a|aac|og[ag]|opus|flac)$/i, 'Sound'], [/\.(mp4|m4v|mov|webm|mkv|avi)$/i, 'Video'], [/\.(md|txt)$/i, 'Text'], [/\.[ct]sv$/i, 'Table'], [/\.html?$/i, 'Web page'], [/\.zip$/i, 'Zip file']]
const kind = (p: string) => kinds.find(([r]) => r.test(p))?.[1] ?? `${(/\.(\w+)$/.exec(p)?.[1] ?? 'a').toUpperCase()} file`
export const MadeList = ({ task, files }: { task: Task; files: FileChange[] }) => <ul className="made" aria-label="Files in this chat">{files.filter((f) => f.state !== 'removed').map((f) => <Made1 key={f.path} task={task} f={f} />)}</ul>
/// Under the answer only the first few: the panel has them all.
export const MadeHere = ({ task, files }: { task: Task; files: FileChange[] }) => <div className="made-in"><MadeList task={task} files={files.filter((f) => f.state !== 'removed').slice(0, 3)} /></div>

// ---------- where a chat works

async function place(t: Task, p: Project | null, works: WorksIn, bring: boolean, words: string) {
  const was = { project: t.project, works: t.works }
  const r = await tell({ cmd: 'task.place', args: { task: t.id, project: p?.id ?? '', works, bring } })
  if (r?.is !== 'task') return
  // It replaces what was said before about where this chat works.
  say(words, { as: 'place:' + t.id, undo: () => void tell({ cmd: 'task.place', args: { task: t.id, ...was, bring } }) }); act.focus?.()
}
export const give = (t: Task, p: Project, bring = true) => place(t, p, 'folder', bring, `This chat now works in ${shownName(p.name)}`)
/// A folder that was dropped on a chat.
export async function giveFolder(t: Task, folder: string) { const r = await tell({ cmd: 'project.add', args: { folder } }); if (r?.is === 'project') await give(t, r.project) }
export const choose = (t: Task, bring = true) => void addProject().then((p) => p && give(t, p, bring))

const free = (t: Task) => !busy(t) && t.state !== 'question' && t.state !== 'merging' && !t.deleted
export function WhereMenu({ task, close }: { task: Task; close: () => void }) {
  const [bring, setBring] = useState(true), n = task.lines.files, off = !free(task), p = world.projects.get(task.project), list = [...world.projects.values()].filter((x) => x.id !== task.project).sort((a, b) => b.used.localeCompare(a.used))
  const x = (i: Exclude<MenuItem, null>): MenuItem => (off ? { ...i, off: true, do: undefined } : i), wait = off && <p className="menu-f">You can change this as soon as {agentName(task.agent)} is done.</p>
  if (!p) return <Menu className="projects" label="Give this chat a folder" close={close} head={<div className="menu-h">Give this chat a folder</div>}
    items={[...list.map((q) => x({ t: shownName(q.name), sub: shownName(q.folder), icon: 'folder', do: () => void give(task, q, bring) })), ...(list.length ? [null] : []), x({ t: 'Choose a folder', icon: 'folder', do: () => choose(task, bring) })]}
    foot={wait || (n > 0 ? <button type="button" role="menuitemcheckbox" aria-checked={bring} className="mi bring" onClick={() => setBring(!bring)}><span className={cx('tick', bring && 'on')}>{bring && <Icon n="check" z={12} />}</span><span className="mi-t"><b>Bring its {count(n, 'file')}</b></span></button> : undefined)} />
  return <Menu className="projects" label="Where this works" close={close} items={[{ t: `Show ${inFolders()}`, icon: 'folder', do: () => fails(shell()?.showFolder({ task: task.id }), 'Couldn’t open the folder') }, null,
    x({ t: 'Go on in its own copy', sub: n ? 'Its changes move there, until you merge them' : 'Nothing changes in the folder until you merge', icon: 'layers', do: () => void place(task, p, 'copy', true, 'This task now has its own copy') }),
    x({ t: 'Go on in another folder', sub: n ? `What it changed stays in ${shownName(p.name)}` : undefined, icon: 'arrow-right', do: () => choose(task, false) }),
    x({ t: 'Take the folder away', sub: 'The chat goes on without one. Your files stay', icon: 'x', do: () => void place(task, null, 'alone', false, 'This chat has no folder anymore') })]} foot={wait || undefined} />
}
