import { useEffect, useLayoutEffect, useState, type CSSProperties, type ReactNode } from 'react'
import './update.css'
import { Savrion, B, Dialog, Icon, cx } from './kit/kit'
import { Ring } from './kit/more'
import { hold, late } from './nav-more'
import type { Task } from './protocol'
import { busy, shell, useSignal, useWorld } from './store'
import { asked, installNow, looking, lookNow, notesOf, openNew, phaseOf, seenProblem, untilWords, update, type Updates, useUpdates, whyOf, type Why } from './updates'

/// The one quiet line in the sidebar, and what is new when you click on it. It never opens by itself.
/// A check or a download Savrion starts by itself stays out of sight, and so does a failure that only has to wait.
/// It rises when it is new, not again each time the sidebar comes back, as after a narrow window: a rise that hasn't started yet
/// still holds the line 6px low, over the line below it.
let risen = ''
export function UpdateLine() {
  const u = useUpdates(); useSignal(asked.s)
  const line = u && lineOf(u), t = line?.t ?? '', [known] = useState(() => !!t && t === risen)
  useEffect(() => { if (t) risen = t }, [t])
  return line && <button type="button" className={cx('nav upd', line.tone, !known && 'upd-new')} aria-haspopup="dialog" onClick={() => openNew()}>
    {line.mark}<span>{line.t}<small title={line.under}>{line.under}</small></span></button>
}
function lineOf(u: Updates): { t: string; under: string; mark: ReactNode; tone?: string } | null {
  const phase = phaseOf(u), why = u.problem ? whyOf(u.problem, u) : null
  if (phase === 'getting' && looking.asked) return { t: 'Downloading the new version', under: `${u.part}%. You can keep working`, mark: <Ring p={u.part} z={16} /> }
  if (phase === 'installing') return { t: 'Restarting', under: 'Savrion closes and opens again', mark: <Orb z={16} spin /> }
  if (phase === 'waiting') return { t: 'Waiting to restart', under: waits(u), mark: <Orb z={16} spin /> }
  // A draft that isn't saved yet only has to wait: a grey clock, not a red triangle.
  if (why && restartish(why) && u.problem !== seenProblem.at) return { t: why.title, under: why.kind === 'install' ? `You still have ${u.version}` : why.kind === 'drafts' ? 'Try again in a moment' : 'Nothing was installed', mark: <Icon n={why.calm ? 'clock' : 'triangle-alert'} />, tone: why.calm ? 'upd-calm' : 'upd-warn' }
  if (u.ready && u.on && u.doing === null) return { t: 'Restart to update', under: `Savrion ${u.ready.version} is ready`, mark: <Orb z={16} dot /> }
  if (u.done && !u.ready && !why) return { t: `Savrion is now ${u.done.version}`, under: 'See what is new', mark: <Orb z={16} dot /> }
  return null
}

/// Next to the screens and not in the sidebar, which goes away in a narrow window (main.tsx).
export function NewVersion() {
  const u = useUpdates(); useSignal(asked.s)
  return u && asked.open ? <WhatsNew u={u} close={() => {
    if (u.problem) seenProblem.at = u.problem
    openNew(false)
    if (!u.ready && u.done) void update({ do: 'seen' }); else if (u.calm && u.doing !== 'waiting') void update({ do: 'cancel' })
  }} /> : null
}
/// A restart that didn't happen, or an install that didn't work. Only these come to the sidebar: the rest waits in Settings.
const restartish = (why: Why) => why.kind === 'install' || why.kind === 'drafts' || why.kind === 'engine' || why.kind === 'quitting' || why.kind === 'start'
/// One name, and how many more.
const named = (all: string[]) => `“${all[0]}”${all.length > 1 ? ` and ${all.length - 1} more` : ''}`
const waits = (u: Updates) => (u.calm?.works.length ? `Until ${named(u.calm.works)} ${u.calm.works.length > 1 ? 'are' : 'is'} done` : 'Until you stop typing')

// Match the task checks in engine/src/hub.rs calm(). The engine checks again on click.
export const waitsForTask = (t: Task) => !t.deleted && (busy(t) || t.state === 'question' ||
  t.state === 'merging' || !!t.running_checks || !!t.setup?.running || !!t.setup?.waits)

/// The logo in a soft purple glow. `p`: a ring around it shows how much is here. `spin`: something happens that has no number.
export function Orb({ z, p, spin, dot, bad }: { z: number; p?: number; spin?: boolean; dot?: boolean; bad?: boolean }) {
  return <i className={cx('upd-orb', spin && 'upd-spin', dot && 'upd-dot', bad && 'upd-bad')} style={{ '--z': z, '--p': p ?? 0 } as CSSProperties} aria-hidden>
    {(p !== undefined || spin) && <i className="upd-orbit" />}<Savrion z={z} /></i>
}
/// How far the download is. Without a number it runs back and forth.
export const Bar = ({ p, label }: { p?: number; label: string }) =>
  <div className={cx('upd-bar', p === undefined && 'any')} role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={p}>
    <i style={p === undefined ? undefined : { width: `${Math.max(3, Math.min(100, p))}%` }} /></div>
export const Notes = ({ version }: { version: string }) =>
  <B k="gho" h={26} className="upd-link" icon="external-link" title={`What changed in Savrion ${version}, on GitHub`} onClick={() => void shell()?.openUrl(notesOf(version))}>Release notes</B>
/// What went wrong and the one safe next step, on a shade of its own.
/// `bare`: the title and the step are elsewhere already.
export function Problem({ why, u, first, bare }: { why: Why; u: Updates; first?: boolean; bare?: boolean }) {
  return <div className={cx('upd-why', why.calm && 'calm', bare && 'upd-bare')} role={why.calm ? 'status' : 'alert'}>
    <Icon n={why.kind === 'offline' ? 'globe' : why.calm ? 'clock' : 'triangle-alert'} />
    <div>{!bare && <b>{why.title}</b>}<p dir="auto">{why.text}</p></div>
    {why.step && !bare && <B k={first ? 'pri' : 'def'} h={30} data-first={first || undefined} off={!!u.doing}
      onClick={() => void (why.step!.do === 'install' ? installNow(false) : lookNow())}>{why.step.t}</B>}
  </div>
}

function WhatsNew({ u, close }: { u: Updates; close: () => void }) {
  const w = useWorld(), it = u.ready ?? u.done, all = [...w.tasks.values()].filter(waitsForTask), works = all.length > 0, asks = works && all.every((t) => t.state === 'question'), runs = u.doing === null && u.calm?.runs.length ? u.calm.runs : null
  const why = u.problem ? whyOf(u.problem, u) : null, getting = u.doing === 'getting' || u.doing === 'looking'
  // Nothing is left to show: it was seen, thrown away, or the problem went.
  const empty = !it && !why && !getting
  useEffect(() => { if (empty) openNew(false) }, [empty])
  // Its buttons change place and meaning: Fine and Don’t restart, or Restart anyway, come where Restart was.
  useLayoutEffect(() => hold(), [u.doing, !!runs])
  if (empty) return null
  if (!it) {
    // A download, or a failure without a new version on this disk.
    const label = getting ? 'Downloading the new version' : why!.title
    return <Dialog label={label} close={close} className="upd-d">
      <header><Orb z={44} p={getting ? u.part : undefined} spin={u.doing === 'looking'} bad={!getting} /><div><h2>{label}</h2><p>You have {u.version}</p></div></header>
      {getting ? <><Bar p={u.doing === 'getting' ? u.part : undefined} label="How much of the new version is downloaded" />
        <p className="upd-n" role="status">{u.doing === 'getting' ? `${u.part}% downloaded. ` : 'Asking GitHub for the newest version. '}{untilWords(u)} You can keep working.</p></>
        : <Problem why={why!} u={u} first />}
      <div className="acts"><B k={getting ? 'pri' : 'gho'} h={34} data-first={getting || undefined} onClick={close}>Close</B></div>
    </Dialog>
  }
  const waiting = u.doing === 'waiting', going = u.doing === 'installing', failed = why && restartish(why)
  const title = failed ? why.title : u.ready ? `Savrion ${it.version} is ready` : `Savrion is now ${it.version}`
  // Try again restarts Savrion: say so before the click, not after.
  const again = failed && why.step?.do === 'install'
  const stays = 'Your chats stay, and so does what you typed and didn’t send.'
  return <Dialog label={u.ready && !failed ? `What is new in Savrion ${it.version}` : title} close={close} className="upd-d">
    <header><Orb z={44} spin={going || waiting} dot={!going && !waiting && !failed} bad={!!failed && !why.calm} /><div><h2>{title}</h2>
      <p>{u.ready ? `You have ${u.version}` : null}<Notes version={it.version} /></p></div></header>
    {!failed && <ul>{it.news.map((n) => <li key={n} dir="auto">{n}</li>)}</ul>}
    {why && <Problem why={why} u={u} bare={!!failed} />}
    {going && <Bar label="Restarting" />}
    {u.ready && (!failed || again) && <p className="upd-n" role="status">{going ? `Savrion closes, ${u.admin ? 'your computer asks for your password, ' : ''}installs ${it.version} and opens again.`
      : waiting ? `${u.calm?.works.length ? `${named(u.calm.works)} ${asks && u.calm.works.every((x) => all.some((t) => t.title === x)) ? `wait${u.calm.works.length > 1 ? '' : 's'} for your answer` : 'isn’t done yet'}. ` : ''}Savrion restarts by itself when no agent works and you aren’t typing.`
      : runs ? `This ends ${named(runs)}, which an agent started. You can start it again from its chat.`
      : again ? `Trying again restarts Savrion${works ? ' once no agent works' : ''}. ${stays}`
      : works ? `An agent ${asks ? 'waits for your answer. Savrion restarts once it’s done' : 'is still working. Savrion restarts once none is'}. ${stays}`
      : u.admin ? `Your computer asks for your password first. ${stays}` : `${stays} Quitting Savrion installs it too.`}</p>}
    {!going && <div className="acts">{!u.ready ? <B k="pri" h={34} data-first onClick={close}>Close</B>
      : waiting ? <><B k="pri" h={34} data-first onClick={late(close)}>Fine</B><B k="gho" h={34} onClick={late(() => void update({ do: 'cancel' }))}>Don’t restart</B></>
      : failed && why.step ? <><B k="pri" h={34} data-first off={!!u.doing} onClick={() => void (why.step!.do === 'install' ? installNow(false) : lookNow())}>{why.step.t}</B><B k="gho" h={34} onClick={close}>Later</B></>
      : <><B k="pri" h={34} data-first off={!!u.doing} onClick={late(() => void installNow(!!runs))}>{runs ? 'Restart anyway' : works ? 'Restart when agents finish' : 'Restart now'}</B><B k="gho" h={34} onClick={close}>Later</B></>}</div>}
  </Dialog>
}
