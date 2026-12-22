import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { hubs, read, signing, sSigning } from './github'
import { B, Dialog, Icon, Mark } from './kit/kit'
import { CopyB } from './md'
import { ask, shell, Signal, sWorld, useSignal, world } from './store'
import type { Problem } from './types'
import { GhLogo } from './ghkit'

/// Connecting GitHub. The sign-in belongs to GitHub's own program, which keeps it with Windows. Savrion never sees or stores it.

const shows = { on: false }, sShows = new Signal()
export const connect = () => { shows.on = true; sShows.fire() }
const close = () => { shows.on = false; sShows.fire(); if (signing.on) { signing.on = false; void ask({ cmd: 'github.signin.stop', args: {} as never }).catch(() => {}) } }
/// Stands once in every page about GitHub. The window hangs on the app and not in the page: a page slides in for a moment, and a
/// window in it would stand in the middle of that page first and then jump, away from under a click.
export function ConnectHost() { useSignal(sShows); return shows.on ? createPortal(<Connect />, document.body) : null }

const missing = () => [...hubs.values()].some((g) => g.problem?.kind === 'github_missing')
function Connect() {
  useSignal(sSigning); useSignal(sWorld)
  const [problem, setProblem] = useState<Problem | null>(null), [gone, setGone] = useState(missing), [looks, setLooks] = useState(false), opened = useRef(false), was = useRef(signing.done)
  useEffect(() => { if (signing.done > was.current) { shows.on = false; sShows.fire() } })
  // The page opens once by itself, as soon as there is a code for it.
  useEffect(() => { if (signing.on && signing.url && signing.code && !opened.current) { opened.current = true; shell()?.openUrl(signing.url) } })
  const start = () => {
    opened.current = false; setProblem(null); Object.assign(signing, { on: true, code: null, url: null, problem: null }); sSigning.fire()
    ask({ cmd: 'github.signin', args: {} as never }).catch((p: Problem) => { signing.on = false; if (p.kind === 'github_missing') setGone(true); else setProblem(p); sSigning.fire() })
  }
  const look = async () => { setLooks(true); const p = [...world.projects.keys()][0]; if (p) await read(p, 'pulls', 'again'); setLooks(false); const still = !!p && hubs.get(p)?.problem?.kind === 'github_missing'; setGone(still); if (!still && hubs.get(p)?.problem?.kind !== 'github_signed_out') close() }
  const wrong = problem ?? signing.problem
  if (signing.on) return <Dialog label="Waiting for your browser" className="gh-c small" close={close}>
    <div className="gh-c-h"><Mark s="work" z={18} /><div><h2>Waiting for your browser</h2><p>{signing.code ? 'GitHub asks for this code there. This window closes by itself when you’re done.' : 'One moment, GitHub makes a code for you.'}</p></div></div>
    <div className="gh-code" aria-live="polite">{signing.code ? <><b>{signing.code}</b><CopyB lab="Copy the code" text={() => signing.code ?? ''} /></> : <i />}</div>
    <div className="acts"><B k="gho" h={32} keys="Esc" onClick={close}>Cancel</B><B data-first h={32} icon="external-link" off={!signing.url} onClick={() => signing.url && shell()?.openUrl(signing.url)}>Open again</B></div></Dialog>
  return <Dialog label="Connect GitHub" className="gh-c" close={close}>
    <div className="gh-c-h"><GhLogo z={34} /><div><h2>Connect GitHub</h2><p>Needed for pull requests, issues and checks on GitHub.</p></div></div>
    {gone ? <div className="gh-c-o"><i className="gh-c-n">1</i><div><b>Get GitHub’s own program</b><p>It’s called GitHub CLI and it’s free. Savrion reaches GitHub through it, so your sign-in doesn’t pass through Savrion.</p></div><i className="gh-c-n">2</i><div><b>Then come back here</b><p>If it was just installed, Savrion finds it by itself.</p></div></div>
      : <div className="gh-c-o on"><div><b>Sign in through the browser</b><p>GitHub shows what you allow before you agree. The sign-in stays with GitHub’s own program on this computer.</p></div></div>}
    {wrong && <p className="gh-c-w" role="alert"><Mark s="warn" /><span>{wrong.text}</span></p>}
    <h3>What Savrion does with it</h3>
    <dl>
      <div><Icon n="eye" z={18} className="blu" /><dt>Reads pull requests, issues, comments and checks</dt><dd>Only while you look at them, or while a merge waits for CI</dd></div>
      <div><Icon n="git-branch" z={18} className="grn" /><dt>Pushes branches and opens pull requests</dt><dd>Every task on its own branch, not straight to main</dd></div>
      <div><Icon n="git-merge" z={18} className="vio" /><dt>Merges and comments when you click</dt><dd>You first see exactly what is posted. An agent can’t do it</dd></div>
    </dl>
    <p className="gh-c-l"><Icon n="lock" z={18} /><span>Savrion doesn’t see or keep your password or your key.</span></p>
    <div className="acts"><small>Without it you can still work and merge on this computer.</small><B k="gho" h={34} keys="Esc" onClick={close}>Not now</B>
      {gone ? <><B h={34} off={looks} onClick={() => void look()}>{looks ? 'Looking' : 'Look again'}</B><B data-first k="pri" h={34} icon="external-link" onClick={() => shell()?.openUrl('https://cli.github.com/')}>Get it</B></> : <B data-first k="pri" h={34} icon="external-link" onClick={start}>Open GitHub</B>}</div>
  </Dialog>
}
