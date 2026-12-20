import { useEffect } from 'react'
import { type At, hasSite, lastAt, openHere, openLink, sites, sWeb } from './browse'
import { Icon, Mark } from './kit/kit'
import { shownText } from './shown'
import { shell, useSignal } from './store'
import type { Program, Task } from './types'
import { pageOf, sPage } from './webpage'

/// "Run it" in Review: what the task made, to try before you merge. Only what Savrion already knows: a website or program that the
/// agent started, a page the task's browser showed before, or a page of the project. Nothing is started by looking at it.

const alive = (p: Program) => p.state === 'running' || p.state === 'starting'
/// The website first, and of those the one that runs.
const siteOf = (t: Task) => { const l = (t.programs ?? []).filter((p) => p.address); return l.find(alive) ?? l[0] }
/// Where Run it goes: a website that runs, the page you saw last, or the first page of the project.
function whereTo(t: Task): { url: string } | { path: string } | null {
  const p = siteOf(t), last: At | undefined = lastAt(t.id), page = sites.get(t.id)?.find((x) => /\.html?$/i.test(x))
  if (p?.address && alive(p)) return { url: p.address }
  if (last?.url) return { url: last.url }
  if (last?.path) return { path: last.path }
  if (page) return { path: page }
  return p?.address ? { url: p.address } : null
}
export const canRun = (t: Task) => !t.deleted && (!!siteOf(t) || (hasSite(t) && !!whereTo(t)))
/// Opens it in the browser next to the chat, or else in your own browser.
export function runIt(t: Task) {
  const to = whereTo(t)
  if (!to) return
  if ('path' in to) openHere(to)
  else openLink(to.url)
}

/// The slot under the files: a picture of the page when there is one, else the address. A click opens it. `small`: only its line,
/// while your comments need the room.
export function RunIt({ task, small }: { task: Task; small?: boolean }) {
  useSignal(sWeb); useSignal(sPage)
  const browser = !!shell()?.browser, page = browser ? pageOf(task) : null, p = siteOf(task), to = whereTo(task)
  useEffect(() => { void page?.readLast() }, [page])
  if (!to) return null
  const name = p ? shownText(p.name) : 'url' in to ? shownText(to.url.replace(/^https?:\/\//, '').replace(/\/$/, '')) : shownText(to.path)
  const on = !p || alive(p), pic = page?.picture
  const state = !p ? 'A page of this project' : p.state === 'running' ? (p.command ? `Running, ${shownText(p.command)}` : 'Running') : p.state === 'starting' ? 'Starting' : p.state === 'other' ? 'Another program is there now' : 'Not running now'
  return (
    <section className="runit" aria-label={`Run it: ${name}, ${state.toLowerCase()}`}>
      <button type="button" className="runit-b" title={`Open ${name}`} onClick={() => runIt(task)}>
        {!small && <span className="runit-pic" data-live={on || undefined}>
          {pic ? <img src={pic.src} alt="" draggable={false} /> : <span className="runit-ph" aria-hidden><Icon n={p && !p.address ? 'monitor' : 'globe'} z={22} /><code>{name}</code></span>}
        </span>}
        <span className="runit-f">
          <span className="runit-go"><Icon n="play" z={13} /></span>
          <span className="runit-t"><span className="runit-n"><b>Run it</b><code title={name}>{name}</code></span><small title={state}>{state}</small></span>
          {p?.state === 'starting' ? <Mark s="work" /> : <span className="runit-dot" data-on={on && p?.state !== 'other' ? 'on' : undefined} aria-hidden />}
        </span>
      </button>
    </section>
  )
}
