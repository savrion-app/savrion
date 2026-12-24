import { Suspense, useState } from 'react'
import { B, Dialog, Icon } from './kit/kit'
import { later } from './part'
import { shownName } from './shown'
import { addProject } from './start'
import { ask, cloning, sCloning, shell, useSignal } from './store'
import type { Extras, Problem, Project } from './types'
import { onWindows } from './startup-label'

/// Adding a project: a folder you have, a clone, or a new one. Only loaded when it opens, because typing needs none of it.

const Folder = () => <svg aria-hidden width="24" height="24" viewBox="0 0 20 20" fill="none"><defs><linearGradient id="fsky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stopColor="#8FE0FF" /><stop offset="1" stopColor="#3BA4E8" /></linearGradient></defs>
  <path d="M2 6a2.2 2.2 0 0 1 2.2-2.2h3c.6 0 1.1.2 1.5.6l1.2 1.2h5.9A2.2 2.2 0 0 1 18 7.8v6.4a2.2 2.2 0 0 1-2.2 2.2H4.2A2.2 2.2 0 0 1 2 14.2z" fill="#3F7FE6" /><path d="M2 8.7h16v5.5a2.2 2.2 0 0 1-2.2 2.2H4.2A2.2 2.2 0 0 1 2 14.2z" fill="url(#fsky)" /></svg>

const GitHub = () => <svg aria-hidden width="22" height="22" viewBox="0 0 16 16" fill="currentColor"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38l-.01-1.49c-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.6 7.6 0 0 1 4 0c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48l-.01 2.2c0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8z" /></svg>
const Fresh = () => <svg aria-hidden width="22" height="22" viewBox="0 0 20 20"><rect x="2" y="2" width="16" height="16" rx="4" fill="#2FB36B" /><path d="M10 6v8M6 10h8" stroke="#fff" strokeWidth="2" strokeLinecap="round" /></svg>

/// A web address, git@host:path, owner/name or a folder: the engine knows them all. Refused here before the folder window opens: what surely is none of them, in words that say what is wrong.
export function repoProblem(u: string) {
  const s = u.trim(), part = /^[A-Za-z0-9_.][A-Za-z0-9_.-]*$/
  if (!s) return 'Paste an address first, such as github.com/name/project or name/project.'
  if (/\s/.test(s)) return 'An address has no spaces. Copy it again from the page of the repository.'
  if (/^-/.test(s) || /[/\\:]-/.test(s)) return `A name can’t start with “-”. Check “${s}” on the page of the repository.`
  if (/^http:\/\//i.test(s)) return 'This address starts with http://, which isn’t encrypted. Use the https:// address of the repository.'
  if (/^\\\\/.test(s)) return 'Savrion doesn’t clone from a network folder. Copy the repository to this computer first, or use its web address.'
  if (/^[A-Za-z]:[\\/]/.test(s)) return null
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(s)) {
    if (!/^(https|ssh|git):\/\//i.test(s)) return `Savrion can’t clone from a ${s.split(':')[0]}:// address. Use https:// or git@.`
    let url: URL; try { url = new URL(s) } catch { return 'This isn’t a whole address. Copy it again from the page of the repository.' }
    const bits = url.pathname.split('/').filter(Boolean)
    if (!url.hostname.includes('.') && url.hostname !== 'localhost') return `“${url.hostname}” isn’t a web address. It needs a dot, such as github.com.`
    if (bits.length < 2) return `After ${url.hostname} comes the owner and the name, such as ${url.hostname}/owner/name.`
    return bits.every((b) => part.test(b)) ? null : 'Part of this address has signs a repository name can’t have.'
  }
  const git = /^[\w.-]+@([\w.-]+):(.+)$/.exec(s)
  if (git) return git[2].split('/').filter(Boolean).length >= 2 && git[2].split('/').every((b) => !b || part.test(b)) ? null : `After ${git[1]}: comes the owner and the name, such as ${git[1]}:owner/name.git.`
  const bits = s.split('/').filter(Boolean)
  if (bits.length === 1) return part.test(s) ? `“${s}” is only one name. Write it as owner/name, such as your-name/${s}.` : `“${s}” isn’t a repository name. Copy the address from the page of the repository.`
  if (bits.length === 2 && bits[0].includes('.')) return `After ${bits[0]} comes the owner and the name, such as ${bits[0]}/owner/name.`
  if (!bits.every((b) => part.test(b))) return 'Part of this address has signs a repository name can’t have.'
  return null
}
/// A folder name Windows accepts. The other systems take more, but a project that goes to Windows then doesn’t.
export function nameProblem(n: string) {
  const s = n.trim()
  if (!s) return 'Give the project a name first.'
  if (/[<>:"/\\|?*\u0000-\u001f]/.test(s)) return 'A folder name can’t have < > : " / \\ | ? or *.'
  if (onWindows() && /^(con|prn|aux|nul|com\d|lpt\d)(\..*)?$/i.test(s)) return `Windows keeps “${s}” for itself. Choose another name.`
  if (/[. ]$/.test(s)) return 'A folder name can’t end with a dot or a space.'
  return null
}
const said = (p: unknown) => (p && typeof p === 'object' && 'text' in p ? (p as Problem).text : 'Something went wrong. Try again.')

/// Clones into a folder you pick. While it runs you see how far it is, and Stop ends it.
function FromGitHub({ done }: { done?: (p: Project, more?: Extras) => void }) {
  const [url, setUrl] = useState(''), [err, setErr] = useState(''), [run, setRun] = useState<string | null>(null), [stopping, setStopping] = useState(false)
  useSignal(sCloning)
  const at = run ? cloning.get(run) : undefined
  const start = async () => {
    const bad = repoProblem(url); setErr(bad ?? ''); if (bad) return
    const into = await shell()?.pickFolder(); if (!into) return
    const id = `clone-${Date.now().toString(36)}`; setRun(id); setStopping(false)
    try { const r = await ask({ cmd: 'project.clone', args: { id, url: url.trim(), into } }); if (r.is === 'project') { const x = await ask({ cmd: 'project.extras', args: { project: r.project.id } }).catch(() => null); done?.(r.project, x?.is === 'extras' && x.extras.large + x.extras.inside > 0 ? x.extras : undefined) } } catch (p) { setErr(stopped.has(id) ? 'The clone stopped.' : said(p)) } finally { cloning.delete(id); stopped.delete(id); setRun(null) }
  }
  const stop = () => { if (!run) return; stopped.add(run); setStopping(true); ask({ cmd: 'project.clone.stop', args: { id: run } }).catch(() => {}) }
  if (run) return <div className="first-r first-c" role="status" aria-label="Cloning" data-clone={run}><GitHub /><span><b>Cloning {url.trim()}</b><small>{stopping ? 'Stopping' : at ? `${at.phase}${at.percent !== null ? `, ${Math.round(at.percent)}%` : ''}` : 'Starting'}</small></span>
    <B h={34} off={stopping} onClick={stop}>Stop</B>
    <i className="first-bar" role="progressbar" aria-label="How far the clone is" aria-valuemin={0} aria-valuemax={100} aria-valuenow={at?.percent ?? undefined}><i style={{ width: `${at?.percent ?? 4}%` }} /></i></div>
  return <div className="first-r first-g"><GitHub /><b>From GitHub</b>
    <input type="text" spellCheck={false} aria-label="Address of the repository" aria-invalid={!!err} aria-describedby={err ? 'clone-err' : undefined} placeholder="github.com/name/project" value={url} onChange={(e) => { setUrl(e.target.value); setErr('') }} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void start() } }} />
    <B h={34} onClick={() => void start()}>Clone</B>
    {err && <p className="first-e" id="clone-err" role="alert">{err}</p>}</div>
}
const stopped = new Set<string>()

/// An empty folder with Git. The first empty commit only when you tick it.
function FromNothing({ done }: { done?: (p: Project) => void }) {
  const [open, setOpen] = useState(false), [name, setName] = useState(''), [into, setInto] = useState(''), [commit, setCommit] = useState(false), [err, setErr] = useState(''), [busy, setBusy] = useState(false)
  const pick = async () => { const f = await shell()?.pickFolder(); if (f) { setInto(f); setErr('') } }
  const make = async () => {
    const bad = nameProblem(name) ?? (into ? null : 'Choose where the new folder goes.'); setErr(bad ?? ''); if (bad) return
    setBusy(true)
    try { const r = await ask({ cmd: 'project.new', args: { into, name: name.trim(), commit } }); if (r.is === 'project') done?.(r.project) } catch (p) { setErr(said(p)) } finally { setBusy(false) }
  }
  if (!open) return <div className="first-r"><Fresh /><span><b>Start from nothing</b><small>an empty folder with Git</small></span><B h={34} onClick={() => setOpen(true)}>New folder</B></div>
  return <div className="first-r first-n" role="group" aria-label="Start from nothing"><Fresh /><b>Start from nothing</b>
    <label className="first-f"><span>Name</span><input type="text" autoFocus spellCheck={false} placeholder="my-project" value={name} onChange={(e) => { setName(e.target.value); setErr('') }} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void make() } else if (e.key === 'Escape') { e.stopPropagation(); setOpen(false) } }} /></label>
    <div className="first-f"><span>In</span><B h={34} k="gho" className="first-in-f" title={into || undefined} onClick={() => void pick()}>{into ? shownName(into) : 'Choose folder'}</B></div>
    <label className="first-k"><input type="checkbox" checked={commit} onChange={(e) => setCommit(e.target.checked)} /><span>Make a first empty commit<small>Then tasks have a branch to start from and merge into.</small></span></label>
    {err && <p className="first-e" role="alert">{err}</p>}
    <div className="first-a"><B h={34} k="gho" onClick={() => setOpen(false)}>Cancel</B><B h={34} k="pri" off={busy} onClick={() => void make()}>{busy ? 'Making it' : 'Make the folder'}</B></div></div>
}
const MoreToGet = later(() => import('./computer').then((m) => ({ default: m.MoreToGet })))
export default function AddDialog({ took, close }: { took: (p: Project) => void; close: () => void }) {
  const [more, setMore] = useState<{ p: Project; extras: Extras } | null>(null)
  if (more) return <Dialog label="What the clone didn’t bring" close={() => took(more.p)} className="add-p ask"><Suspense fallback={null}><MoreToGet {...more} done={() => took(more.p)} /></Suspense></Dialog>
  return <Dialog label="Add a project" close={close} className="add-p">
    <h2>Add a project</h2>
    <div className="first-l">
      <div className="first-r"><Folder /><span><b>Open a folder</b><small>with files you already have</small></span><B h={34} k="pri" data-first onClick={() => void addProject().then((p) => p && took(p))}>Choose folder</B></div>
      <FromGitHub done={(p, extras) => (extras ? setMore({ p, extras }) : took(p))} />
      <FromNothing done={took} />
    </div>
    <p className="add-f"><Icon n="shield-check" z={15} />Nothing happens in a folder until you ask for it, and almost every change can be undone.</p>
  </Dialog>
}

