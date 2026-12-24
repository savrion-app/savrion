import { useEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { tell, useOnce } from './ask'
import { B, Dialog, Icon, Mark } from './kit/kit'
import { ask, sWorld, shell, sTrouble, trouble, useSignal, world } from './store'
import './computer.css'
import type { Extras, Problem, Project } from './types'
import { Timer } from './row-tools'
import { say } from './ui'
import { toastPlace } from './toast-place'
import { onWindows } from './startup-label'
import { copy } from './md'
import { oldGit, untried } from './oldgit'

/// What this computer lacks, and what you can do about it: Git, a folder that Git doesn't trust, a project whose folder
/// moved, and work that doesn't end. Only loaded when one of them is there.

const GIT = 'https://git-scm.com/downloads'
const getGit = () => shell()?.openUrl(GIT)
/// Git's own logo, https://git-scm.com/downloads/logos
export const GitLogo = ({ z = 22 }: { z?: number }) => <svg aria-hidden width={`${z}rem`} height={`${z}rem`} viewBox="0 0 92 92"><path fill="#f03c2e" d="M90.156 41.965 50.036 1.848a5.918 5.918 0 0 0-8.372 0l-8.328 8.332 10.566 10.566a7.03 7.03 0 0 1 7.23 1.684 7.034 7.034 0 0 1 1.669 7.277l10.187 10.184a7.028 7.028 0 0 1 7.278 1.672 7.04 7.04 0 0 1 0 9.957 7.05 7.05 0 0 1-9.965 0 7.044 7.044 0 0 1-1.528-7.66l-9.5-9.497V59.36a7.04 7.04 0 0 1 1.86 11.29 7.04 7.04 0 0 1-9.957 0 7.04 7.04 0 0 1 0-9.958 7.06 7.06 0 0 1 2.304-1.539V33.926a7.049 7.049 0 0 1-3.82-9.234L29.242 14.272 1.73 41.777a5.925 5.925 0 0 0 0 8.371L41.852 90.27a5.925 5.925 0 0 0 8.37 0l39.934-39.934a5.925 5.925 0 0 0 0-8.371" /></svg>

const looks = () => ask({ cmd: 'git.check', args: {} }).catch(() => null)
/// Coming back from the installer is enough.
const useBack = (f: () => void) => useEffect(() => { addEventListener('focus', f); return () => removeEventListener('focus', f) }, [])

/// The command for a newer Git, to paste in a terminal. It has a line of its own: in the sentence it reads like more words.
const Typed = ({ type }: { type: string }) => <span style={{ display: 'block', marginTop: 6 }}><code>{type}</code> <B k="gho" h={26} icon="copy" onClick={() => copy(type)}>Copy the command</B></span>

/// Above the box of a new task. Chats work without it, so it only says what doesn't.
export function NoGit() {
  useSignal(sWorld); useBack(looks)
  const [busy, once] = useOnce()
  if (!world.git) return null
  const old = oldGit(world.git), not = untried(world.git)
  return <div className="first-r warn" role="status"><GitLogo /><span><b>{old?.title ?? world.git.text}</b>{!not && <small>{old ? <>You can chat and make files now. {old.how} {old.type && <Typed type={old.type} />}</> : 'You can chat and make files now. A project and Undo need Git. It’s free.'}</small>}</span>
    {!not && <B h={30} icon="external-link" onClick={getGit}>Get Git</B>}<B k="gho" h={30} off={busy} onClick={() => once(looks)}>{busy ? 'Looking' : 'Check again'}</B></div>
}

/// Work that Savrion waits for. It can be right in a large project, so it only says it, with a way to end it.
export function Waits() {
  useSignal(sWorld)
  const [off, setOff] = useState<string[]>([])
  return <>{world.waits.map((w) => <div key={w.id} className="toast" data-wait={w.id}><span className="toast-m"><Mark s="work" z={16} /></span><span>{w.text} <small><Timer from={w.at} /></small></span>
    <B h={26} off={off.includes(w.id)} onClick={() => { setOff([...off, w.id]); ask({ cmd: 'wait.stop', args: { id: w.id } }).catch(() => {}) }}>{off.includes(w.id) ? 'Stopping' : 'Stop'}</B></div>)}</>
}

/// Choose where the folder of a project is now. Its tasks, chats and settings stay.
export async function findFolder(p: Project): Promise<boolean> {
  const folder = await shell()?.pickFolder(); if (!folder) return false
  const r = await tell({ cmd: 'project.move', args: { project: p.id, folder } })
  if (r?.is !== 'project') return false
  say(`“${r.project.name}” works in ${r.project.folder} now`)
  return true
}

const said = (p: unknown) => (p as Problem)?.text ?? 'Something went wrong. Try again.'
/// What to do about a problem that has a way out. The call that met it goes again after that.
export function Trouble() {
  useSignal(sTrouble); useSignal(sWorld)
  const t = trouble.now, [busy, once] = useOnce(), [err, setErr] = useState('')
  const close = () => { setErr(''); trouble.now = null; sTrouble.fire() }
  useBack(() => { if (trouble.now?.problem.kind === 'git_missing') void looks() })
  const there = t?.problem.kind === 'git_missing' && !world.git
  if (!t) return null
  const { problem: p, again } = t, folder = p.detail ?? '', old = oldGit(world.git ?? p), not = untried(world.git ?? p)
  const go = () => { if (trouble.now === t) { again?.(); close() } }
  if (p.kind === 'git_missing') return <Dialog label="Git is missing" close={close} className="ask"><h2>{there ? 'Git is here' : old?.title ?? (not ? 'Git couldn’t be tried' : 'A project needs Git')}</h2>
    <p>{there ? 'Savrion found it. You can go on now.' : old ? <>{old.how} {old.type && <Typed type={old.type} />}</> : not ? (world.git ?? p).text : `${p.text} Savrion uses it to know what changed and to undo it. It’s free. Come back after you installed it. Until then you can chat and make files without a project.`}</p>
    {!there && old && <p>Come back after that.{old.at && ' If Savrion still finds this one, update or remove it:'}</p>}{!there && old?.at && <p><b className="path">{old.at}</b></p>}
    <div className="acts"><B h={34} k="gho" onClick={close}>Not now</B>{there ? <B data-first k="pri" h={34} onClick={go}>Go on</B> : <><B data-first={not || undefined} h={34} off={busy} onClick={() => once(looks)}>{busy ? 'Looking' : 'Check again'}</B>{!not && <B data-first k="pri" h={34} icon="external-link" onClick={getGit}>Get Git</B>}</>}</div></Dialog>
  if (p.kind === 'git_untrusted') return <Dialog label="Git doesn’t trust this folder" close={close} className="ask"><h2>Do you trust this folder?</h2>
    <p><b className="path">{t.folder || folder}</b></p><p>Another {onWindows() ? 'Windows account' : 'account on this computer'} owns it, so Git doesn’t work there. A project can start programs on your computer. Only trust it when you know where it comes from.</p>
    {err && <p role="alert">{err}</p>}
    <div className="acts"><B data-first h={34} onClick={close}>Don’t trust it</B><B h={34} off={busy} onClick={() => once(async () => { try { await ask({ cmd: 'git.trust', args: { folder: t.folder } }); go() } catch (e) { setErr(said(e)) } })}>{busy ? 'One moment' : 'Trust this folder'}</B></div></Dialog>
  const mine = t.project
  return <Dialog label="The folder is gone" close={close} className="ask"><h2>{mine ? `The folder of “${mine.name}” isn’t there` : 'The folder isn’t there'}</h2>
    <p><b className="path">{folder}</b></p><p>{mine ? 'Was it moved or renamed? Show where it is now, and its tasks and chats go on there. If it’s on a drive that isn’t connected, connect that first.' : 'Was it moved or renamed? Put it back to go on with this chat.'}</p>
    <div className="acts"><B h={34} k="gho" onClick={close}>Not now</B>{mine && <B data-first k="pri" h={34} icon="folder" off={busy} onClick={() => once(async () => { if (await findFolder(mine)) go() })}>Find the folder</B>}</div></Dialog>
}

export default function Computer() {
  // With the other small words, so nothing lies over anything.
  return <>{createPortal(<Waits />, toastPlace())}<Trouble /></>
}

/// After a clone: what it didn't bring along, and from where that comes. Nothing is fetched before a yes.
export function MoreToGet({ p, extras, done }: { p: Project; extras: Extras; done: () => void }) {
  const [left, setLeft] = useState(extras), [run, setRun] = useState<string | null>(null), [err, setErr] = useState(''), large = left.large > 0, inside = left.inside > 0
  const what = [large && `${left.large} large ${left.large === 1 ? 'file' : 'files'}`, inside && `${left.inside} other ${left.inside === 1 ? 'project' : 'projects'} inside it`].filter(Boolean).join(' and ')
  const get = async () => {
    const id = `extra-${Date.now().toString(36)}`; setErr(''); setRun(id)
    try {
      const r = await ask({ cmd: 'project.extras.get', args: { project: p.id, id } })
      if (r.is === 'extras') { if (!r.extras.large && !r.extras.inside) return done(); setLeft(r.extras); if (!(r.extras.large && !r.extras.lfs)) setErr('Not everything came. Try it again.') }
    } catch (e) { setErr(said(e)) } finally { setRun(null) }
  }
  const only = large && !left.lfs && !inside
  return <div className="more-g" role="group" aria-label="What the clone didn’t bring"><h2>“{p.name}” is here, but not all of it</h2>
    <p>It also has {what}. {left.from.length > 1 ? 'They come' : 'It comes'} from:</p>
    <ul>{left.from.map((f) => <li key={f}><Icon n="globe" z={15} />{f}</li>)}</ul>
    {large && !left.lfs && <p>The large files need Git LFS, which isn’t on this computer. Install it from git-lfs.com first.</p>}
    {err && <p role="alert" className="first-e">{err}</p>}
    <div className="acts">{run ? <B h={34} onClick={() => ask({ cmd: 'project.clone.stop', args: { id: run } }).catch(() => {})}>Stop</B> : <B h={34} k="gho" onClick={done}>Leave it</B>}
      {only ? <B data-first k="pri" h={34} icon="external-link" onClick={() => shell()?.openUrl('https://git-lfs.com')}>Get Git LFS</B> : <B data-first k="pri" h={34} off={!!run} onClick={() => void get()}>{run ? 'Getting it' : 'Get it'}</B>}</div></div>
}
