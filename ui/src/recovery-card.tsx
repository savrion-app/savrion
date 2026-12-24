import { type CSSProperties, type MouseEvent, useEffect, useId, useRef, useState } from 'react'
import { Chips } from './chips'
import { draftDestination, draftState, giveBack } from './composer'
import { AgentLogo, B, cx, Icon, Mark, Menu, type MenuItem, signOf } from './kit/kit'
import { clock as timeAndDay, wholeTime } from './times'
import type { IconName } from './kit/icons'
import { CopyB, copy as copyText } from './md'
import { searchFor } from './nav'
import { readSchedule } from './schedule-loader'
import { type Copy, type Where as Place, addBack, answeredHere, notOnDisk, readNewAgain, recoveryList, removeCopy, unsure } from './start-recovery'
import { agentName, elsewhere, modelOf, sAny, sWorld, useSignal, world } from './store'
import type { Task } from './types'
import { act, calm, go, say, view } from './ui'
import './recovery.css'

// One card per message that is kept aside. It answers three things at once:
// what wasn't confirmed, where it was going, and the one next step.
const { boxes, store, draft, pending, joined } = draftState
const files = (c: Copy) => c.files.filter((f): f is string => typeof f === 'string')
/// The engine makes the task within this long after the send, also when it first makes a working copy.
const LATE = 120_000
const firstLine = (c: Copy) => c.text.split('\n').map(s => s.trim()).find(Boolean) ?? files(c)[0]?.split(/[\\/]/).pop() ?? ''

/// The task a first message started. Null: no task began in that place at that moment, so it wasn't sent.
/// Undefined: Savrion can't tell (not loaded yet, a copy without a time, or a task from that moment with
/// other words, such as one renamed since). The engine keeps the send ID on the task, so a copy with one is
/// found for sure, also after a rename. Copies and tasks from before that go by words, place and time;
/// see docs/PARTS.md.
export function startedBy(c: Copy): Task | null | undefined {
  if (!world.ready) return undefined
  if (c.id) for (const t of world.tasks.values()) if (t.send === c.id) return t
  const at = Date.parse(c.at ?? ''), line = firstLine(c), w = c.where
  if (!(at > 0)) return undefined
  let found: Task | null = null, near = false
  for (const t of world.tasks.values()) {
    // It has the ID of another send, so it came from that one.
    if (t.send) continue
    // The engine makes the task the moment the message arrives: seconds after the send, never before it.
    const made = Date.parse(t.created)
    if (!(made >= at - 5_000 && made <= at + LATE)) continue
    if (w?.project !== undefined && t.project !== w.project) continue
    if (w?.agent && t.agent !== w.agent) continue
    near = true
    // The engine names a task after the first line, cut after about 60 characters.
    const title = t.title.replace(/…$/, '').trim()
    if (t.deleted || !title || !line.startsWith(title)) continue
    if (!found || made < Date.parse(found.created)) found = t
  }
  return found ?? (near ? undefined : null)
}

const clock = (iso?: string) => {
  return iso && !isNaN(Date.parse(iso)) ? timeAndDay(iso) : ''
}

/// The box goes to the same agent, account and folder. Unknown parts count as the same.
const samePlace = (w: Place, d: ReturnType<typeof draftDestination> | undefined) => !!d && w.agent === d.agent &&
  (w.project === undefined || w.project === d.project) && (!w.account || w.account === d.account) && (!w.model || w.model === d.model)
/// Into the New task box, in front of anything you typed since. Nothing is sent.
/// It goes where it was going, not to what is selected now: an empty box takes its place, a box with words for another place stays as it is.
function putBack(c: Copy) {
  if (pending.has('new')) { say('Wait until the message in the box has gone'); return false }
  const box = boxes.get('new')
  box?.flush()
  const now = box?.current() ?? draft('new'), f = files(c), w = c.where
  if (w?.agent && !samePlace(w, box?.where.current ?? draftDestination())) {
    if (now.text.trim() || now.files.length || readSchedule()) {
      say('The box has another message for a different place. Send or clear it first, your copy stays here', { bad: true })
      return false
    }
    const there = { agent: w.agent, model: w.model ?? null, effort: w.effort ?? null, setting: w.setting, account: w.account ?? '', project: w.project ?? '', works: w.works, fake: w.fake ?? world.agents.some(a => a.kind === 'fake') }
    if (!store('new', { text: c.text, files: f, texts: {}, born: null }, undefined, true, there)) {
      say('Couldn’t put it back, the disk may be full. Your copy stays here', { bad: true })
      return false
    }
    removeCopy(c)
    // New task reads the draft with its own place again, as when it opens. The empty box on screen
    // would otherwise be read first; it is gone with that screen and saved nothing since the flush.
    if (boxes.get('new') === box) boxes.delete('new')
    if (view().at === 'new' && readNewAgain.f) readNewAgain.f()
    else go({ at: 'new', project: there.project })
    say('It’s back in the box, going where it was going. Nothing was sent')
    return true
  }
  const back = { text: c.text, files: f, texts: {}, born: now.born, helper: now.helper }
  const text = c.text && now.text.trim() ? joined(c.text, now.text) : c.text || now.text
  if (!store('new', { ...now, text, files: [...new Set([...f, ...now.files])] }, undefined, true)) {
    say('Couldn’t put it back, the disk may be full. Your copy stays here', { bad: true })
    return false
  }
  // A scheduled draft keeps its time: add at the end there instead.
  if (box && readSchedule()) box.give(c.text, f)
  else box?.finish(back)
  removeCopy(c)
  say('It’s back in the box. Nothing was sent')
  act.focus?.()
  return true
}
/// Moves out of view first, then away. Undo brings the same words and files back.
function discard(c: Copy) {
  removeCopy(c)
  say('Copy discarded', { undo: () => addBack(c), as: 'recovery' })
}

/// No answer came, and the task could still appear.
const starting = (c: Copy) => !answeredHere(c) && Date.parse(c.at ?? '') + LATE > Date.now()
type Step = { t: string; icon: IconName; do: () => unknown }
type Plan = { icon: IconName; title: string; why: string; main?: Step; more?: Step; live?: boolean }
export function plan(c: Copy, found: Task | null | undefined, target: Task | undefined): Plan {
  const back: Step = { t: 'Put back in the box', icon: 'undo-2', do: () => putBack(c) }
  const open = (t: Task): Step => ({ t: 'Open task', icon: 'arrow-right', do: () => go({ at: 'chat', task: t.id }) })
  if (c.source) return { icon: 'paperclip', title: 'Attachment kept aside', why: c.source === 'Earlier draft' ? 'It belongs to an earlier draft. Check where it goes before you send it.' : 'The destination changed after you added it. Check where it goes before you send it.', main: back }
  if (c.unreadable) return { icon: 'clock', title: 'Earlier scheduled draft', why: 'Savrion couldn’t read all of it. The words it could read are kept here.', main: back }
  if (c.kind === 'edit') return { icon: 'pencil', title: 'Your edits, kept aside', why: 'Another window changed this draft. Your version is kept here.', main: back }
  if (c.kind === 'follow') {
    // A deleted task has no message box: words added there would stay out of sight until it's brought back.
    if (!target || target.deleted) return { icon: 'message-square', title: 'Follow-up not sent', why: target ? 'Its task is deleted. Your words are kept here.' : 'Its task is gone. Your words are kept here.', main: back }
    if (elsewhere(target.id)) return { icon: 'message-square', title: 'Follow-up not sent', why: 'Its task is open in another window. Add it there, or copy the words.', main: open(target) }
    return { icon: 'message-square', title: 'Follow-up not sent', why: 'Its task opened in another window before it went. Add it when you’re ready.',
      main: { t: 'Add to the task', icon: 'arrow-right', do: () => {
        if (giveBack(target.id, c.text, files(c), true)) { removeCopy(c); go({ at: 'chat', task: target.id }); return true }
        // It can be pressed again once there's room.
        say('Couldn’t add it, the disk may be full. Your copy stays here', { bad: true })
        return false
      } } }
  }
  if (found?.deleted) return { icon: 'trash', title: 'You deleted this task', why: 'Your message started it, and it was deleted after that. It isn’t started again by itself.', main: open(found), more: back }
  if (found) return { icon: 'check', title: 'Your message started a task', why: 'The reply never came, so Savrion kept this copy. Check the task before you send it again.', main: open(found), more: back }
  const who = c.where?.agent ? agentName(c.where.agent) : 'the agent'
  // After a crash the engine may still be starting it, for example while it makes a working copy.
  // Until the task would surely be there, putting it back could send it twice.
  if (found === null && starting(c)) return { icon: 'clock', title: 'Still starting', why: `It may still be on its way to ${who}. Savrion checks again in a moment, so it isn’t sent twice.`, live: true }
  if (found === null) return { icon: 'arrow-up', title: 'Your message wasn’t sent', why: `No task started with it, so nothing reached ${who}. Put it back in the box to send it.`, main: back }
  // Searching finds the words in every chat, also in a task that was renamed since.
  const look: Step = { t: 'Search your chats', icon: 'search', do: () => searchFor(firstLine(c).slice(0, 80)) }
  return { icon: 'arrow-up', title: 'Not confirmed as sent', why: 'Savrion can’t tell whether it went. Search your chats for it before you send it again.', main: c.text ? look : back, more: c.text ? back : undefined, live: true }
}

/// Where it went: the task it started or belongs to, else where it was going.
function Where({ c, task, found }: { c: Copy; task?: Task; found: boolean }) {
  const name = (p?: string) => p ? world.projects.get(p)?.name : 'No folder'
  if (task) return <p className="rc-to task"><span>{found ? 'Started' : 'For'}</span><Mark s={signOf(task.state)} /><b dir="auto" title={task.title}>{task.title}</b>
    <span className="rc-m">{[name(task.project), agentName(task.agent)].filter(Boolean).join(' · ')}</span></p>
  if (c.source && c.source !== 'Earlier draft') return <p className="rc-to"><span>Added for</span><b title={c.source}>{c.source}</b></p>
  const w = c.where
  if (!w?.agent) return null
  const a = world.agents.find(x => x.kind === w.agent), account = a?.accounts && a.accounts.length > 1 ? a.accounts.find(x => x.id === w.account)?.name : undefined
  return <p className="rc-to"><span>To</span><AgentLogo a={w.agent} z={14} /><b>{[agentName(w.agent), modelOf(w.agent, w.model ?? null)?.name, account].filter(Boolean).join(' · ')}</b>
    {w.project !== undefined && <span className="rc-m">{name(w.project)}</span>}</p>
}

function Card({ c, n }: { c: Copy; n: number }) {
  useSignal(sWorld); useSignal(sAny)
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null), [going, setGoing] = useState(false), done = useRef(false)
  const checks = unsure(c), found = checks ? startedBy(c) : undefined, target = c.task ? world.tasks.get(c.task) : undefined
  const p = plan(c, found, target), list = files(c), bad = c.files.length - list.length, task = found ?? (c.kind === 'follow' ? target : undefined)
  const [whole, setWhole] = useState(false), tall = c.text.split('\n').length > 6 || c.text.length > 520
  // A second click while it leaves or moves does nothing. Opening a task can be pressed again.
  const once = (f: () => unknown) => () => { if (done.current) return; done.current = true; if (f() === false) done.current = false }
  // Opening a task or searching can be pressed again.
  const main = !p.main ? undefined : p.main.t === 'Open task' || p.main.icon === 'search' ? p.main.do : once(p.main.do)
  // Still starting: look again once the task would surely be there. A new world also looks again.
  const [, again] = useState(0), wait = found === null && starting(c) ? Date.parse(c.at!) + LATE - Date.now() : 0
  useEffect(() => { if (wait <= 0) return; const t = setTimeout(() => again(n => n + 1), wait + 50); return () => clearTimeout(t) }, [wait > 0])
  const away = once(() => { setGoing(true); setTimeout(() => discard(c), calm() ? 0 : 260) })
  const right = (e: MouseEvent) => { if ((e.target as Element).closest('textarea')) return; e.preventDefault(); setMenu({ x: e.clientX, y: e.clientY }) }
  const items: MenuItem[] = p.main && main ? [{ t: p.main.t, icon: p.main.icon, do: main }] : []
  if (p.more) items.push({ t: p.more.t, icon: p.more.icon, do: once(p.more.do) })
  if (c.text) items.push({ t: 'Copy text', icon: 'copy', do: () => copyText(c.text) })
  items.push(null, { t: 'Discard', icon: 'trash', red: true, do: away })
  const id = useId()
  return <section data-recovered-start data-state={c.source ? 'file' : c.unreadable ? 'damaged' : c.kind ?? (found ? 'found' : found === null ? 'unsent' : 'unsure')} className={cx('rc', going && 'leaving')} aria-labelledby={id} onContextMenu={right} style={{ '--n': n } as CSSProperties}>
    <div className="rc-h">
      <span className={cx('rc-mark', p.live && 'live')} aria-hidden><Icon n={p.icon} z={15} /></span>
      <div className="rc-t"><h3 id={id}>{p.title}</h3><p>{p.why}</p></div>
      {c.at && <time dateTime={c.at} title={wholeTime(new Date(c.at))}>{clock(c.at)}</time>}
    </div>
    {notOnDisk() && <p className="rc-disk" role="alert"><Icon n="triangle-alert" z={14} />Only in this window: Savrion couldn’t save it, the disk may be full. Copy the words before you close Savrion.</p>}
    {(c.text || list.length > 0 || bad > 0) && <div className={cx('rc-q', tall && !whole && 'clamp')}>
      {c.text && <textarea readOnly aria-label={c.kind === 'follow' ? 'Follow-up you wrote' : 'Message you wrote'} value={c.text} dir="auto" rows={1} spellCheck={false} />}
      {tall && <button type="button" className="rc-more" aria-expanded={whole} onClick={() => setWhole(!whole)}>{whole ? 'Show less' : 'Show all'}<Icon n="chevron-down" z={13} /></button>}
      {list.length > 0 && <Chips files={list} />}
      {bad > 0 && <small className="rc-bad"><Icon n="triangle-alert" z={13} />{bad === 1 ? 'One attachment can’t be read' : `${bad} attachments can’t be read`}</small>}
    </div>}
    <Where c={c} task={task} found={!!found} />
    <div className="rc-a">
      {p.main && <B k="pri" className="rc-go" h={30} icon={p.main.icon === 'arrow-right' ? undefined : p.main.icon} after={p.main.icon === 'arrow-right' && <Icon n="arrow-right" z={14} />} onClick={main}>{p.main.t}</B>}
      {p.more && <B k="gho" h={30} icon={p.more.icon} onClick={once(p.more.do)}>{p.more.t}</B>}
      <span className="gap" />
      {/* When it isn't saved, copying is the step that keeps the words: it says so in words. */}
      {c.text && (notOnDisk() ? <B k="gho" h={30} icon="copy" onClick={() => copyText(c.text)}>Copy text</B> : <CopyB lab="Copy text" text={() => c.text} h={30} />)}
      <B k="gho" h={30} icon="trash" onClick={away}>Discard</B>
    </div>
    {menu && <Menu label="Kept message" className="at" style={{ left: menu.x, top: menu.y }} items={items} close={() => setMenu(null)} />}
  </section>
}

export default function Cards({ all }: { all: Copy[] }) {
  return <div className="rcs" role="region" aria-label={all.length === 1 ? 'A message kept aside' : `${all.length} messages kept aside`}>
    {all.map((c, i) => <Card key={typeof c.revision === 'string' ? c.revision : i} c={c} n={i} />)}
  </div>
}

// You chose to keep the copy: this window doesn't ask again.
const kept = new Set<Copy>()
/// In the chat that a kept first message started. Seeing it here is the check.
export function Check({ task }: { task: string }) {
  useSignal(sWorld); useSignal(sAny)
  const [, again] = useState(0), gone = useRef<Copy>(undefined), c = recoveryList().filter(unsure).find(c => !kept.has(c) && startedBy(c)?.id === task)
  if (!c) return null
  return <div className="strip rc-check" role="status">
    <span className="rc-mark sm" aria-hidden><Icon n="check" z={13} /></span>
    <span className="rc-ct"><b>Your message from {clock(c.at)} started this task</b><small>New task still keeps a copy of “<span dir="auto">{firstLine(c)}</span>”. If you see it in this chat, the copy isn’t needed.</small></span>
    <span className="gap" />
    <B k="gho" h={30} onClick={() => { kept.add(c); again(n => n + 1) }}>Keep copy</B>
    <B k="pri" className="rc-go" h={30} onClick={() => { if (gone.current !== c) { gone.current = c; discard(c) } }}>Discard copy</B>
  </div>
}
