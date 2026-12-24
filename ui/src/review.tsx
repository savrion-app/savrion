import './review.css'
import { memo, type ReactNode, type RefObject, Suspense, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import { undoMerge } from './ask'
import { arrived, number, sendOnce } from './once'
import { MergeLine, offer, useMerge } from './merge'
import { type Diff, flowOf, Lines } from './diff'
import { Finding, type Hit, type Look, spots } from './find'
import { B, base, clock, count, cx, dir, Icon, Mark, Menu, type MenuItem, Over, Pm } from './kit/kit'
import { fold, late as rested, selected } from './nav'
import { noDiff, readDiff, useDiff } from './changes'
import { Ghost, useFiles } from './panel'
import { Path } from './row-tools'
import { shown, shown as plain, shownName } from './shown'
import { agentName, busy, chatOf, keep, useSignal, useTask, world } from './store'
import { clashing, intoOf, remove, short } from './tasks'
import { part, piece } from './part'
import { CopyB } from './md'
import { hubs, sHub } from './github'
import { direct } from './works'
import { keyOf, useSettings } from './theme'
import type { FileChange, Problem, ReviewFinding, Task } from './types'
import { Runs } from './runs-open'
import { editAt } from './goto'
import { canRun, oneRun, RunIt, runIt } from './review-run'
import { Checks, notNow, runChecks, stopChecks, useChecks } from './checks'
import { act, go, layerOpen, looked, medium, nextTask, readTo, say, scale, speak, tight, useUi, type View, view, waitingTasks } from './ui'

const AiReviewPart = piece(() => import('./ai-review-list').then((m) => m.AiReviewPart))
/// A line as you see it: its number, and whether it was taken away. The number stays right when the diff around it changes.
type At = { line: number; sign: string }
type Comment = At & { id: number; file: string; /** The last line, when there are more. */ to?: At; code: string; text: string; fix: boolean; open: boolean }
/// What you read and wrote stays on this computer until you send it.
/// `sent`: the comments that went without an answer, with their number. After a restart they can be there already.
type Mine = { read: string[]; comments: Comment[]; sent?: { send: string; text: string; of: Said[] } }
/// What a comment says to the agent. When one of these changed it is another message.
type Said = Pick<Comment, 'id' | 'text' | 'fix'>
const alike = (a: Said) => (b: Said) => a.id === b.id && a.text === b.text && a.fix === b.fix
const stamp = (f: FileChange) => `${f.path} ${f.added} ${f.removed} ${f.state}`
/// Files that a person rarely has to read. They stand under the others and don't count as unread.
const dull = (f: FileChange) => f.binary || /(^|\/)(package-lock\.json|pnpm-lock\.yaml|yarn\.lock|bun\.lockb?|Cargo\.lock|poetry\.lock|uv\.lock|go\.sum|composer\.lock|Gemfile\.lock)$|\.(snap|min\.js|map)$/i.test(f.path)

const indexOf = (d: Diff, c: At) => d.num.findIndex((n, i) => n === c.line && (d.sign[i] === '-') === (c.sign === '-') && d.sign[i] !== '@')
const atOf = (d: Diff, i: number): At => ({ line: d.num[i], sign: d.sign[i] })
const linesOf = (c: Comment) => (c.to ? `Lines ${c.line} to ${c.to.line}` : `Line ${c.line}`)

/// The line at the top of the view, and how far above the view it starts. It stays there whatever changes around it: a file that
/// is read, another width, a comment. It's also how you find your place again. Without a line: the top of the file.
type Place = { file: string; at: At | null; off: number }
const places = new WeakMap<View, Place>()
/// Its own name: the chat keeps the row you were at as `places`. Both once used that one, so a place from then is still found there.
const kept = () => keep.get<Record<string, Place> | null>('review-places', null) ?? Object.fromEntries(Object.entries(keep.get<Record<string, Place>>('places', {})).filter(([, p]) => p?.file))

export function Review({ id, file }: { id: string; file?: string }) {
  const task = useTask(id); useSignal(sHub)
  return task ? <Open key={task.id} task={task} file={file} /> : <div className="empty">This task is gone.</div>
}
/// Which changes you chose to see of a task, as long as the window is open.
const choice = new Map<string, string>()
function Open({ task, file }: { task: Task; file?: string }) {
  useUi()
  const [since, setSince] = useState<string | null>(choice.get(task.id) ?? null), { files, state, problem, again: readAgain } = useFiles(task, since), key = 'review:' + task.id, me = useRef(view()).current
  const [mine, setMine] = useState<Mine>(() => keep.get<Mine>(key, { read: [], comments: [] }))
  const save = (m: Mine) => { setMine(m); keep.set(key, m.read.length || m.comments.length ? m : null) }
  const toChat = () => { go({ at: 'chat', task: task.id }); setTimeout(() => act.focus?.(), 60) }
  const box = useRef<HTMLDivElement>(null), parts = useRef(new Map<string, Part>()).current
  const [cur, setCur] = useState<Sel | null>(null), [rest, setRest] = useState(false), [at, setAt] = useState(''), [sending, setSending] = useState(false), [wrap, setWrap] = useState(() => keep.get<boolean | null>('wrap', null)), [menu, setMenu] = useState(false)
  // Until you choose, long lines wrap when the code has little room, so that nothing scrolls sideways.
  const roomy = useRoomy(box), wraps = wrap ?? !roomy
  const main = useMemo(() => files?.filter((f) => !dull(f)) ?? [], [files]), other = useMemo(() => files?.filter(dull) ?? [], [files])
  const shown = useMemo(() => (rest ? [...main, ...other] : main.length ? main : other), [main, other, rest])
  const isRead = (f: FileChange) => mine.read.includes(stamp(f)), left = main.filter((f) => !isRead(f)).length
  const unsent = mine.comments.filter((c) => c.text.trim()), who = agentName(task.agent), ready = task.state === 'ready', waits = busy(task) || task.state === 'question', small = tight()
  useEffect(() => { looked(task); readTo(task) }, [task.seq])
  // Once it's merged you are back in the chat, to go on there. Not when you began to read or write something in the meantime.
  const hands = useRef(false), was = useRef(task.state)
  useEffect(() => {
    if (task.state === 'merging') hands.current = false
    else if (was.current === 'merging' && task.state === 'merged') { save({ ...mine, read: [] }); if (!hands.current && !unsent.length) toChat() }
    was.current = task.state
  }, [task.state])

  // ---------- your place
  const place = useRef<Place | null>(null), own = useRef(-1)
  const topOf = (el: HTMLElement) => el.getBoundingClientRect().top - box.current!.getBoundingClientRect().top + box.current!.scrollTop
  /// Puts the line of your place back at the top. A file that isn't read yet only has its own top, until it's there.
  const put = () => {
    const b = box.current, p = place.current, s = p && parts.get(p.file)
    if (!b || !p || !s) return
    let y = topOf(s.el)
    if (!p.at) y += p.off * scale()
    else if (s.d) { const i = indexOf(s.d, p.at); y += s.y(i < 0 ? Math.max(0, s.d.num.findIndex((n) => n >= p.at!.line)) : i) + p.off * scale() }
    if (Math.abs(b.scrollTop - y) > 0.5) { b.scrollTop = y; own.current = b.scrollTop }
  }
  const note = () => {
    const y = box.current!.scrollTop, f = shown.findLast((x) => { const p = parts.get(x.path); return p && topOf(p.el) <= y + 1 }), s = f && parts.get(f.path)
    if (!s) return
    const rel = y - topOf(s.el), l = s.d && rel > 46 * scale() ? s.at(rel) : null
    place.current = l ? { file: f.path, at: atOf(s.d!, l[0]), off: l[1] / scale() } : { file: f.path, at: null, off: Math.max(0, rel) / scale() }
  }
  const bring = (p: Place) => { place.current = p; put(); setAt(p.file) }
  const show = (path: string) => bring({ file: path, at: null, off: 0 })
  const again = useRef(put); again.current = put
  // Before the window draws, so you never see anything jump.
  useLayoutEffect(() => {
    // A file that is read gets another height, and then another header can stand at the bottom edge.
    const b = box.current!, ro = new ResizeObserver(() => { again.current(); peek() }); ro.observe(b); for (const c of b.children) ro.observe(c)
    return () => ro.disconnect()
  }, [])
  useLayoutEffect(() => { again.current(); peek() })
  /// The header of the next file doesn't peek over the bottom edge with half a button: it shows once there is room for all of it.
  const peek = () => {
    const b = box.current
    if (!b) return
    const end = b.getBoundingClientRect().bottom
    // All places first, then the marks: a mark set between two reads would make the window lay out the review again for the next one.
    const all = [...b.querySelectorAll<HTMLElement>('.sect > header')].map((h) => { const r = h.getBoundingClientRect(); return [h, r.top < end && r.bottom > end] as const })
    for (const [h, on] of all) if (on !== h.hasAttribute('data-peek')) h.toggleAttribute('data-peek', on)
  }
  // Where you were the last time. When you come from a file somewhere else, that file.
  useLayoutEffect(() => {
    if (!files?.length || place.current) return
    const was = places.get(me) ?? (file ? null : kept()[task.id]), to = was && files.some((f) => f.path === was.file) ? was : file && files.some((f) => f.path === file) ? { file, at: null, off: 0 } : { file: shown[0].path, at: null, off: 0 }
    if (main.length && other.some((f) => f.path === to.file)) setRest(true)
    bring(to)
  }, [files])
  useEffect(() => {
    const off = () => { const p = place.current; if (!p) return; places.set(me, p); keep.set('review-places', { ...Object.fromEntries(Object.entries(kept()).filter(([id]) => world.tasks.has(id))), [task.id]: p }) }
    addEventListener('pagehide', off); return () => { removeEventListener('pagehide', off); off() }
  }, [])
  // What is kept, with the words of a comment that is still open. Only those: what was sent or read in the meantime stays as it's kept.
  const typed = useRef(mine); typed.current = mine
  const keptNow = (): Mine => { const now = keep.get<Mine>(key, { read: [], comments: [] }), open = typed.current.comments.filter((c) => c.open); return { ...now, comments: now.comments.map((c) => ({ ...c, text: open.find((o) => o.id === c.id)?.text ?? c.text })) } }
  useEffect(() => {
    const off = () => { const now = keptNow(); if (now.comments.some((c) => c.open)) keep.set(key, now) }
    // Closed: a message can still be on its way, and what is written after this is newer than what stood here.
    addEventListener('pagehide', off); return () => { removeEventListener('pagehide', off); off(); typed.current = { read: [], comments: [] } }
  }, [])
  useEffect(() => {
    const b = box.current!
    const on = () => {
      peek()
      // The last files can't reach the top of the view, so a scroll of our own doesn't decide which file is open.
      if (Math.abs(b.scrollTop - own.current) < 1) return
      own.current = -1; note()
      const p = shown.findLast((f) => { const x = parts.get(f.path); return x && topOf(x.el) <= b.scrollTop + 60 }); if (p) setAt(p.path)
    }
    b.addEventListener('scroll', on, { passive: true }); return () => b.removeEventListener('scroll', on)
  }, [shown])

  // ---------- what you do with it
  const read = (f: FileChange, on = !isRead(f)) => {
    save({ ...mine, read: on ? [...mine.read, stamp(f)] : mine.read.filter((x) => x !== stamp(f)) })
    if (on) { const i = shown.indexOf(f), n = [...shown.slice(i + 1), ...shown.slice(0, i)].find((x) => !isRead(x)); if (n) show(n.path) }
  }
  const comment = (file: string, x: number, y = x) => {
    const d = parts.get(file)?.d
    if (!d) return
    let a = Math.min(x, y), b = Math.max(x, y)
    while (a < b && d.sign[a] === '@') a++
    while (b > a && d.sign[b] === '@') b--
    if (d.sign[a] === '@') return
    const from = atOf(d, a), to = b > a ? atOf(d, b) : undefined, same = (p?: At, q?: At) => p?.line === q?.line && (p?.sign === '-') === (q?.sign === '-')
    const was = mine.comments.find((c) => c.file === file && same(c, from) && same(c.to, to))
    setCur({ file, a, b })
    if (was) save({ ...mine, comments: mine.comments.map((c) => (c === was ? { ...c, open: true } : c)) })
    else save({ ...mine, comments: [...mine.comments, { id: Date.now(), file, ...from, to, code: d.text.slice(a, b + 1).join('\n'), text: '', fix: true, open: true }] })
  }
  const change = (c: Comment | null, old: Comment) => save({ ...mine, comments: c ? mine.comments.map((x) => (x.id === old.id ? c : x)) : mine.comments.filter((x) => x.id !== old.id) })
  // One set for all files, that stays the same, so that a file is only drawn again when something in it changed.
  const acts = useRef<Acts>(null!), to = useRef<Acts>({ show: (path) => acts.current.show(path), mark: (path) => acts.current.mark(path), pick: (path, a, b, done) => acts.current.pick(path, a, b, done), change: (c, old) => acts.current.change(c, old) }).current
  acts.current = { show, change, mark: (path) => { const f = files?.find((x) => x.path === path); if (f) read(f) }, pick: (path, a, b, done) => { if (done) comment(path, a, b); else setCur({ file: path, a, b }) } }
  const onWay = useRef(false)
  /// Sends these as one message. Its number stays with them until the engine answers, also when the window closes.
  const post = async (list: Comment[], again?: Mine['sent']) => {
    const text = again?.text ?? list.map(asMessage).join('\n\n'), send = (world.once && again?.send) || number()
    if (send && !again) save({ ...keptNow(), sent: { send, text, of: list.map((c) => ({ id: c.id, text: c.text, fix: c.fix })) } })
    const over = () => { const { sent: _, ...rest } = keptNow(); return rest }
    if (!await sendOnce({ task: task.id, text, files: [], when: 'after_step' }, send, () => save(over()))) return false
    // What you wrote in the meantime wasn't sent, so that stays.
    const now = over(); save({ ...now, comments: now.comments.filter((c) => !list.some(alike(c))) })
    return true
  }
  const send = async () => {
    // A second press while the first is on its way would send everything twice.
    if (!unsent.length || onWay.current) return
    // As they are at the press: the words of one that is still open can change while they are on their way.
    const all = unsent.map((c) => ({ ...c }))
    onWay.current = true; setSending(true)
    // Those that may have arrived go first, with the number they had: the engine knows what came of it. When you changed or
    // took away one of them since, the chat tells whether they arrived, and what is left goes as a new message.
    const was = keptNow().sent, old = was ? all.filter((c) => was.of.some(alike(c))) : []
    const whole = !!was && old.length === was.of.length, there = !!was && !whole && await arrived(task, was.send)
    if (there === null) { onWay.current = false; setSending(false); say('Savrion couldn’t look whether your comments arrived. They are still here, so try it again.', { bad: true }); return }
    const rest = whole || there ? all.filter((c) => !old.includes(c)) : all
    if (there) { const { sent: _, ...now } = keptNow(); save({ ...now, comments: now.comments.filter((c) => !old.some(alike(c))) }) }
    const r = (!whole || await post(old, was)) && (!rest.length || await post(rest))
    onWay.current = false; setSending(false)
    if (!r) return
    const more = keptNow().comments.filter((c) => c.text.trim())
    const later = busy(task) ? ', for after this step' : ''
    // The agent can be at work on the first ones already, so you hear that those were there.
    if (there) say(rest.length ? `Your first message had arrived. Only what is new or changed went to ${who} now${later}` : 'Your first message had arrived, so nothing went now')
    else say(`${all.length === 1 ? 'Your comment went' : `${all.length} comments went`} to ${who}${later}`)
    const v = view(); if (!more.length && 'task' in v && v.task === task.id) go({ at: 'chat', task: task.id })
  }
  /// What changed after you looked: the engine then doesn't merge, and says which files. Also when that happened during the 10 seconds.
  const [late, setLate] = useState<Problem | null>(null)
  // A second press while the first is on its way does nothing: there is one merge, with one Undo. Free again when the engine says no,
  // or when the task is in another state.
  const pressed = useRef(false)
  useEffect(() => { pressed.current = false }, [task.state])
  // A Git name asked for afterwards opens its window: Merge is free again, as when the name was missing from the start.
  const git = useMerge(task, (p) => { pressed.current = false; if (p.detail) { setLate(p); speak(p.text) } else say(p.text, { bad: true }) }, undefined, () => { pressed.current = false })
  const newer = late ?? (ready && !git.needsName ? task.problem : null), fresh = newer?.detail?.split('\n').map((x) => x.trim()).filter(Boolean) ?? []
  const stuck = clashing(task), merge = () => {
    if (!ready || pressed.current) return
    if (stuck) return go({ at: 'chat', task: task.id })
    if (task.running_checks) { say('Merge waits until your checks are done'); return }
    // A merge takes everything, so first you see everything.
    if (since) { see(null); say('A merge takes everything, so here is all of it. Look, then merge'); return }
    // `state` belongs to the list on the screen. A new one, asked for right now, could hold something you never saw.
    if (!state || !files) return
    setLate(null); pressed.current = !git.needsName
    void git.merge(state)
  }
  /// The task goes, and with it what it changed in its own copy. Savrion first says what goes, and then there is Undo.
  const canDrop = !direct(task) && !task.deleted && task.state !== 'merging' && task.state !== 'merged', discard = () => remove([task])
  // The list is read again, and what changed isn't read anymore.
  useEffect(() => {
    if (!newer) return
    readAgain()
    const now = keptNow(); save({ ...now, read: now.read.filter((x) => !fresh.some((f) => x.startsWith(f + ' '))) })
  }, [newer])
  const showNew = () => { const f = files?.find((f) => fresh.includes(f.path)); if (f) { if (other.includes(f)) setRest(true); show(f.path); setCur(null); void diffOf(f).then((d) => { const i = d ? d.sign.findIndex((s) => s === '+' || s === '-') : -1; if (d && i >= 0) toLine(f.path, i, d) }) } }

  const diffOf = async (f: FileChange) => parts.get(f.path)?.d ?? (noDiff(f) ? null : readDiff(task, f, since).catch(() => null))
  const toLine = (file: string, a: number, d: Diff, b = a) => { setCur({ file, a, b }); bring({ file, at: atOf(d, a), off: (-box.current!.clientHeight * 0.3) / scale() }) }
  const jumps = useRef(0), lastJ = useRef(0)
  /// To the next place where a change starts, over all files, also the ones that aren't read yet.
  const jump = async (dir: 1 | -1) => {
    const turn = ++jumps.current, n = shown.length, from = Math.max(0, shown.findIndex((f) => f.path === (cur?.file ?? (at || shown[0]?.path))))
    for (let k = 0; k <= n; k++) {
      const f = shown[(((from + dir * k) % n) + n) % n], d = f && (await diffOf(f))
      if (turn !== jumps.current) return
      if (!d) continue
      const starts = d.sign.flatMap((s, i) => ((s === '+' || s === '-') && (i === 0 || d.sign[i - 1] === ' ' || d.sign[i - 1] === '@') ? [i] : [])), now = k === 0 && cur?.file === f.path ? cur.a : -1
      const i = now >= 0 ? (dir > 0 ? starts.find((x) => x > now) : starts.findLast((x) => x < now)) : dir > 0 || k === 0 ? starts[0] : starts.at(-1)
      if (i !== undefined) return toLine(f.path, i, d)
    }
  }
  const toComment = async (n: Comment | undefined) => {
    const f = n && files?.find((x) => x.path === n.file), d = f && (await diffOf(f))
    if (!n || !d) return
    if (other.includes(f) && main.length) setRest(true)
    lastJ.current = n.id; const a = Math.max(0, indexOf(d, n)); toLine(n.file, a, d, n.to ? Math.max(a, indexOf(d, n.to)) : a)
  }
  /// A line that an agent named. A number that isn't in the change brings you to the nearest one after it, or to the top of the file.
  const toFound = (n: ReviewFinding) => {
    const f = files?.find((x) => x.path === n.file)
    return f ? () => void diffOf(f).then((d) => {
      if (other.includes(f) && main.length) setRest(true)
      const i = d && n.line ? d.num.findIndex((x, k) => x >= n.line! && d.sign[k] !== '-' && d.sign[k] !== '@') : -1
      if (d && i >= 0) toLine(f.path, i, d); else { setCur(null); show(f.path) }
    }) : null
  }
  const nextComment = () => { const c = mine.comments; void toComment(c[(c.findIndex((x) => x.id === lastJ.current) + 1) % c.length]) }
  /// To the top of the next or the previous file. At the ends it stays where it is.
  const fileStep = (by: 1 | -1) => {
    const i = Math.max(0, shown.findIndex((f) => f.path === (at || shown[0]?.path))), f = shown[i + by]
    if (f) { setCur(null); show(f.path) }
  }
  /// Marks more or fewer lines, for a comment without a mouse.
  const grow = (by: 1 | -1) => {
    const d = cur && parts.get(cur.file)?.d
    if (!cur || !d) return
    const head = (cur.head ?? cur.b) + by, tail = cur.tail ?? cur.a
    if (d.sign[head] && d.sign[head] !== '@') setCur({ file: cur.file, a: Math.min(head, tail), b: Math.max(head, tail), head, tail })
  }
  const remark = (here: FileChange | undefined) => {
    const s = selected(), d = here && parts.get(here.path)?.d
    if (s) { getSelection()?.removeAllRanges(); comment(s.file, s.a, s.b) }
    else if (cur && (cur.file === here?.path || !at)) comment(cur.file, cur.a, cur.b)
    else if (d) comment(here.path, Math.max(0, d.sign.findIndex((x) => x === '+' || x === '-')))
  }
  const wrapping = (on: boolean) => { setWrap(on); keep.set('wrap', on) }

  useLayoutEffect(() => { act.merge = merge; act.comment = comment; return () => { act.merge = undefined; act.comment = undefined } })
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      if (e.defaultPrevented || layerOpen()) return
      const k = e.key.toLowerCase(), typing = (e.target as Element).closest?.('input,textarea'), here = shown.find((f) => f.path === at) ?? shown[0]
      // J and K go from file to file, N and P from change to change, as in most places where code is read. Shift N: your comments.
      const f = k === 'f7' ? () => void jump(e.shiftKey ? -1 : 1) : e.ctrlKey && e.shiftKey && k === 'm' ? merge : typing || e.ctrlKey || e.altKey ? null
        : e.shiftKey && (k === 'arrowdown' || k === 'arrowup') ? (cur ? () => grow(k === 'arrowdown' ? 1 : -1) : null)
        : e.shiftKey && k === 'n' ? (mine.comments.length ? nextComment : null) : e.shiftKey ? null
        : k === 'e' ? () => { const f = here && isRead(here) ? shown.find((x) => !isRead(x)) : here; if (f) read(f, true) }
        : k === 'c' ? () => remark(here) : k === 'j' || k === 'k' ? () => fileStep(k === 'j' ? 1 : -1) : k === 'n' || k === 'p' ? () => void jump(k === 'n' ? 1 : -1)
        : k === 's' ? () => void send() : k === 'w' ? () => wrapping(!wraps)
        : k === 'z' && task.state === 'merging' ? () => undoMerge(task) : null
      if (f) { e.preventDefault(); f() }
    }
    addEventListener('keydown', on); return () => removeEventListener('keydown', on)
  })
  useEffect(() => { if (task.state === 'merged') speak(`Merged into ${intoOf(task)}`) }, [task.state])

  // ---------- which changes you see, and how
  const cols = useCols(box, wraps), chat = chatOf(task)
  // Only what happens in the chat counts here, not the words of an answer that is still being written. What you type in a comment shows
  // beside the code too: it is in the comment already, and is seen when the next words come.
  useSyncExternalStore(chat.signal.sub, () => `${chat.state} ${chat.more} ${chat.events.length} ${chat.events.at(-1)?.seq} ${mine.comments.map((c) => c.text).join('\n')}`); useEffect(() => { void chat.load() }, [chat])
  // Before every message of yours the engine keeps how the files were. Since the first message is the same as everything.
  // After a merge it counts from the first message that came then: what is merged isn't a change anymore.
  const rows = chat.rows.list, mark = rows.findLastIndex((r) => r.k === 'me' && r.commit), cut = rows.findLastIndex((r, i) => i < mark && r.k === 'line' && r.icon === 'merge')
  const asks = rows.slice(cut + 1).flatMap((r) => (r.k === 'me' && r.commit ? [{ text: r.text.split('\n')[0], at: r.at, commit: r.commit }] : [])).slice(chat.more && cut < 0 ? 0 : 1).reverse()
  useEffect(() => { if (since && chat.state === 'ready' && cut >= 0 && !asks.some((m) => m.commit === since)) see(null) })
  // What you see here is what a merge from the chat may take too.
  useEffect(() => { if (ready && state && !since && chat.state === 'ready') offer(task, state) })
  const see = (commit: string | null) => { if (commit) choice.set(task.id, commit); else choice.delete(task.id); place.current = null; setCur(null); setSince(commit) }
  const items: MenuItem[] = [
    ...(asks.length ? [{ t: 'Everything this task changed', radio: true, on: !since, do: () => see(null) },
      ...asks.map((m, i) => ({ t: i ? `Since “${short(m.text, 40)}”` : 'Since your last message', sub: i ? undefined : short(m.text, 44), r: clock(m.at), radio: true, on: since === m.commit, do: () => see(m.commit) })), null] : []),
    { t: 'Wrap long lines', r: keyOf('wrap'), radio: true, on: wraps, do: () => wrapping(!wraps) }, null,
    { t: 'Find', icon: 'search', r: keyOf('find'), do: () => act.find?.() },
    ...(shown.length > 1 ? [{ t: 'Next file', icon: 'chevrons-down', r: keyOf('next-file'), do: () => fileStep(1) }, { t: 'Previous file', icon: 'chevrons-up', r: keyOf('prev-file'), do: () => fileStep(-1) }] as const : []),
    { t: 'Next change', icon: 'arrow-down', r: keyOf('next-change'), do: () => void jump(1) }, { t: 'Previous change', icon: 'arrow-up', r: keyOf('prev-change'), do: () => void jump(-1) },
    ...(mine.comments.length ? [{ t: 'Next comment', icon: 'message-square', r: keyOf('next-comment'), do: nextComment } as const] : []),
    ...(left ? [{ t: 'Mark all as read', icon: 'check', do: () => save({ ...mine, read: [...new Set([...mine.read, ...main.map(stamp)])] }) } as const] : []),
    ...(canDrop ? [null, { t: 'Discard this task', icon: 'trash', red: true, do: discard } as const] : []),
  ]
  const more = <span className="drop down"><B k="gho" h={26} icon="ellipsis" lab="Which changes you see, and how" aria-haspopup="menu" aria-expanded={menu} data-opens={menu ? 'on' : undefined} onClick={() => setMenu(!menu)} />{menu && <Menu className="see end" label="Which changes you see, and how" items={items} close={() => setMenu(false)} />}</span>

  const into = intoOf(task), mergeLab = git.needsName ? 'Set Git name' : `Merge into ${into}`, all = (main.length ? main : other).length
  // The heading says what is left to do. While the agent still works, only what it changed so far.
  const heading = !files ? '' : !files.length && !since ? 'No changes' : waits || task.state !== 'ready' ? `${count(files.length, 'file')} changed` : left ? (left === 1 ? 'Read this file' : `Read these ${left} files`) : `All ${count(all, 'file')} read`
  const [list, setList] = useState(false)
  // The menus stand somewhere else in a small window, so they close when it changes.
  useEffect(() => { setMenu(false); setList(false) }, [small])
  const fileItems: MenuItem[] = shown.map((f) => ({ t: shownName(base(f.path)), sub: f.why ? short(plain(f.why), 60) : sizeOf(f), lead: <i className={cx('mcheck', isRead(f) && 'in')}>{isRead(f) && <Icon n="check" z={11} />}</i>, on: f.path === at, do: () => show(f.path) }))
  // Only says it. Whether to read first is up to you.
  // Merge always works and looks like the way on, but it is only the bright button when nothing is left to read or to send.
  const calm = ready && !left && !unsent.length
  // While your checks run, the engine refuses a merge. The button says so and waits.
  const goes = !!task.programs?.length && !task.deleted && !task.put.archived, runs = canRun(task)
  const backLabel = sending ? 'Sending' : medium() ? `Send back ${count(unsent.length, 'comment')}` : `Send back ${count(unsent.length, 'comment')} to ${who}`
  const run = !!task.running_checks, ownN = useChecks(task.project)?.saved?.checks.length ?? 0
  const here = shown.find((f) => f.path === at) ?? shown[0], eFile = here && isRead(here) ? shown.find((x) => !isRead(x)) : here
  // What is left is in the heading and the circles; the bar only says when the agent still works.
  const says = waits ? `${who} is still busy with this` : '', notRead = ready && left ? `${count(left, 'file')} not read yet` : undefined
  const sinceText = since && <p className="since" data-since><span>Only since “{short(asks.find((m) => m.commit === since)?.text ?? 'an earlier message', 40)}”</span><button type="button" className="more" onClick={() => see(null)}>Show everything</button></p>
  const ai = !!files?.length && !since && !!state && !task.deleted && task.state !== 'merged' && task.state !== 'merging' && <AiReviewPart task={task} state={state} jump={toFound} />
  // Beside the sidebar: on the right it stands right of the code, also in the page, so that Tab goes the way you see.
  const tray = <Tray list={unsent} who={who} later={busy(task)} going={sending} fold={small} go={(c) => void toComment(c)} drop={(c) => change(null, c)} />
  // Nothing changed: no column of files, the middle says it and shows the way on.
  const right = useSettings().sidebar === 'right', cards = !small && !(files?.length === 0 && !since) && <div className="review-l" data-part="panel"><header><h2>{heading}</h2>{more}</header>
          {sinceText}
          <div className="scroll" tabIndex={-1}>
            {main.map((f) => <FileCard key={f.path} f={f} on={at === f.path || (!at && f === shown[0])} read={isRead(f)} n={mine.comments.filter((c) => c.file === f.path).length} to={to} />)}
            {other.length > 0 && main.length > 0 && <button type="button" className="nav quiet" aria-expanded={rest} onClick={() => setRest(!rest)}><Icon n="chevron-right" className="tw" /><span>{count(other.length, 'other file')}</span></button>}
            {rest && main.length > 0 && other.map((f) => <FileCard key={f.path} f={f} on={at === f.path} read={isRead(f)} n={0} to={to} />)}
            {(files?.length !== 0 || !!task.checks?.length) && <Checks task={task} />}
            {ai}
            {/* One website is the Run it line below. Several programs, or one without an address, stand here. */}
            {goes && !(runs && oneRun(task)) && <div className="runs-s"><Suspense fallback={null}><Runs task={task} /></Suspense></div>}
          </div>
          {/* Your comments and Run it stand below the list, outside its scroll: the files and checks keep their room, and the comments theirs. */}
          {(unsent.length > 0 || runs) && <div className="review-dock">{unsent.length > 0 && tray}{runs && <RunIt task={task} small={unsent.length > 0} />}</div>}</div>
  return (
    <div className="review">
      <div className="review-m" onWheel={() => { hands.current = true }} onPointerDown={() => { hands.current = true }} onKeyDown={() => { hands.current = true }}>
        {!right && cards}
        <div className="review-r">
          {small && <header className="review-top"><span className="drop"><button type="button" className="rtitle" aria-haspopup="menu" aria-expanded={list} data-opens={list ? 'on' : undefined} onClick={() => setList(!list)}><h2>{heading}</h2><Icon n="chevron-down" z={14} /></button>
            {list && <Menu className="see" label="Changed files" items={fileItems} close={() => setList(false)} />}</span><span className="gap" />{more}</header>}
          {small && sinceText}
          {small && <div className="checks-s"><Checks task={task} />{goes && <Suspense fallback={null}><Runs task={task} /></Suspense>}</div>}{small && ai && <div className="ai-s">{ai}</div>}
          <div className="review-d scroll bare" ref={box} tabIndex={-1} data-part="chat">
            <Over>{problem && <div className="empty"><p>{problem.text}</p></div>}
            {!files && !problem && <Ghost n={9} />}
            {files?.length === 0 && (since ? <div className="empty"><p>Nothing has changed since that message.</p></div>
              // A chat that only answered: nothing to read or merge, so the way on is the chat.
              : <div className="rv-none"><span className="rv-none-i"><Icon n="file-diff" z={22} /></span><h3>{waits ? `${who} hasn’t changed any files yet` : `${who} didn’t change any files`}</h3>
                <p>{waits ? 'What it changes shows up here as it works.' : 'Nothing to read or merge here. Ask for a change in the chat, and it shows up here.'}</p>
                {!waits && <B k="pri" icon="message-square" onClick={toChat}>Go on in the chat</B>}</div>)}
            {shown.map((f) => <Section key={f.path + since} as={waits ? null : state} task={task} f={f} from={since} box={box} parts={parts} read={isRead(f)} eKey={f === eFile ? keyOf('read') : null} k={scale()} who={who} to={to} cur={cur?.file === f.path ? cur : null} cols={cols}
              comments={mine.comments.filter((c) => c.file === f.path)} first={f === shown[0]} />)}</Over>
          </div>
          {small && unsent.length > 0 && <div className="review-dock small">{tray}</div>}
          <Finding box={() => box.current} look={reviewFinds(shown, diffOf, toLine)} stamp={`${since} ${task.lines.added} ${task.lines.removed} ${shown.length}`} />
        </div>
        {right && cards}
      </div>
      {newer && task.state === 'ready' && <div className="newer" role="status"><Mark s="warn" /><span title={fresh.join('\n')}>{newer.text}</span>{fresh.length > 0 && <B h={26} onClick={showNew}>Show {fresh.length === 1 ? 'what changed' : 'the first one'}</B>}</div>}
      {git.dialog}
      <footer className="bar">
        {direct(task) ? <><B k="gho" icon="message-square" onClick={() => go({ at: 'chat', task: task.id })}>Chat</B>{runs && <B k="gho" icon="play" title="Open what this task made, to try it" onClick={() => runIt(task)}>Run it</B>}<span className="gap" />{unsent.length > 0 && <B k="pri" icon="undo-2" off={sending} keys={sending ? undefined : keyOf('send-back')} onClick={() => void send()}><span>{sending ? 'Sending' : `Send ${count(unsent.length, 'comment')}`}</span></B>}<Suspense fallback={null}><DirectActs task={task} /></Suspense></> : task.state === 'merging' ? <MergeLine task={task} /> : <>
          {task.state !== 'merged' && <B k="gho" icon="message-square" onClick={() => go({ at: 'chat', task: task.id })}>Chat</B>}
          {/* With the column of files, Run it stands under them. Without it, here. */}
          {task.state !== 'merged' && runs && small && !goes && <B k="gho" icon="play" lab={tight() ? 'Run it' : undefined} title="Open what this task made, to try it before you merge" onClick={() => runIt(task)}>{tight() ? undefined : 'Run it'}</B>}
          {task.state !== 'merged' && <span className="gap" />}
          {task.state === 'merged' ? <><MergeLine task={task} />
            {tight() ? <B k="gho" icon="square-pen" lab="New task" onClick={() => go({ at: 'new' })} /> : <B k="gho" keys={medium() ? undefined : keyOf('new')} onClick={() => go({ at: 'new' })}>New task</B>}
            {waitingTasks().length > 0 && !tight() && <B k="gho" keys={medium() ? undefined : keyOf('next')} onClick={nextTask}>Next that needs you</B>}
            {unsent.length > 0 && <B k="gho" icon="undo-2" off={sending} onClick={() => void send()}>{sending ? 'Sending' : `Send ${count(unsent.length, 'comment')}`}</B>}
            <B k="pri" icon="message-square" onClick={toChat}>Go on in the chat</B></> : <>
            {says && !run && !(tight() && unsent.length) && <small>{says}</small>}
            {run ? <><small role="status">Merge waits for your checks</small><B k="gho" icon="pause" onClick={() => stopChecks(task)}>Stop checks</B></>
              : ownN > 0 && !waits && <B k="gho" icon="play" off={!!notNow(task)} title={notNow(task) ?? 'Runs the task’s changed code on this computer'} onClick={() => runChecks(task)}>Run checks</B>}
            {unsent.length > 0 && <B k="pri" icon="undo-2" off={sending} keys={sending ? undefined : keyOf('send-back')} onClick={() => void send()}><span key={unsent.length} className="rv-roll">{backLabel}</span></B>}
            {/* Where it can go besides your own folder. Nothing is sent by this click: the page shows first what goes. */}
            {!waits && task.lines.files > 0 && !tight() && hubs.get(task.project)?.problem?.kind !== 'github_none' && <B k="gho" onClick={() => (task.github?.pull && !task.github.merged && task.github.state === state ? go({ at: 'pull', project: task.project, number: task.github.pull }) : go({ at: 'send', task: task.id }))}>{task.github?.pull && !task.github.merged ? (task.github.state === state ? `Pull request #${task.github.pull}` : `Push to #${task.github.pull}`) : 'Pull request'}</B>}
            {files?.length === 0 && !since ? null : stuck ? <B k="pri" onClick={toChat}>{task.solve!.stage === 'found' ? `Clashes with ${task.solve!.into}` : 'Not put together yet'}</B> : !waits && <B k={calm && !run ? 'pri' : ready && !run && !unsent.length ? 'def' : 'gho'} className={ready && !run && !unsent.length ? undefined : 'quiet-b'} icon="git-merge" off={!ready || run || (!since && !state)} title={run ? 'Waits until your checks are done' : calm ? undefined : [`${mergeLab} (${keyOf('merge')})`, notRead].filter(Boolean).join('\n')} keys={!ready || run || medium() || !calm ? undefined : keyOf('merge')} onClick={rested(merge)}>{mergeLab}</B>}</>}
        </>}
      </footer>
    </div>
  )
}
/// Your comments, together, before they go: one message to the agent, with the file and line of each. A click shows the comment
/// in the code. "See the message" shows word for word what goes. `fold`: in a small window it is one line until you open it.
function Tray({ list, who, later, going, fold, go, drop }: { list: Comment[]; who: string; later: boolean; going: boolean; fold: boolean; go: (c: Comment) => void; drop: (c: Comment) => void }) {
  const [see, setSee] = useState(false), [shut, setShut] = useState(true), closed = fold && shut
  const where = list.map((c) => `${shownName(base(c.file))}:${c.line}`).join(', ')
  // How it goes says the header when you point at it; at rest only the comments show.
  const how = later ? `One message, for after ${who}’s current step.` : `One message, with the file and line of each.`
  return (
    <section className={cx('tray', fold && 'fold')} data-going={going || undefined} aria-label={`Comments for ${who}`} aria-description={how}>
      <header title={how}>{fold ? <button type="button" className="tray-t" aria-expanded={!shut} onClick={() => setShut(!shut)}><Icon n="chevron-right" z={16} className="tw" /><b className="tray-h">For {who}</b><em>{list.length}</em>{closed && <span className="tray-w" title={where}>{where}</span>}</button>
        : <><h3>For {who}</h3><em key={list.length} className="rv-roll">{list.length}</em></>}<span className="gap" />{!closed && <button type="button" className="more" aria-expanded={see} onClick={() => setSee(!see)}>{see ? 'Show the list' : 'See the message'}</button>}</header>
      {closed ? null : see ? <Preview list={list} who={who} />
        : <ol>{list.map((c) => <li key={c.id}><button type="button" className="tray-c" title={`${shownName(c.file)}, ${linesOf(c).toLowerCase()}\n${c.text.trim()}`} onClick={() => go(c)}><Icon n="message-square" z={16} /><code>{shownName(base(c.file))}:{c.line}{c.to ? `–${c.to.line}` : ''}</code><span dir="auto">{c.text.trim()}</span>{!c.fix && <small>Only an answer</small>}</button>
          <B k="gho" h={24} icon="x" lab="Remove the comment" onClick={() => drop(c)} /></li>)}</ol>}
    </section>
  )
}
/// The message as the agent will read it, drawn like a message in the chat: per comment the place, the code there in the colours
/// of code, and your words. What really goes is the text of `asMessage`; Copy gives exactly that.
function Preview({ list, who }: { list: Comment[]; who: string }) {
  const [paint, setPaint] = useState<((t: string, name: string) => ReactNode) | null>(null)
  useEffect(() => { void import('./hl').then((m) => setPaint(() => m.code)) }, [])
  return <div className="tray-p" aria-label={`The message to ${who}`}>
    <ol>{list.map((c) => {
      const lines = c.code.split(/\r\n|[\n\v\f\r\x85\u2028\u2029]/).map(shown), cut = Math.min(...lines.filter((l) => l.trim()).map((l) => /^\s*/.exec(l)![0].length)), code = lines.map((l) => l.slice(Number.isFinite(cut) ? cut : 0)), old = c.sign === '-' && (!c.to || c.to.sign === '-'), has = !!c.code.trim() && code.length <= 40
      return <li key={c.id} className="tray-pc">
        <span className="tray-chip" title={shownName(c.file)}><Icon n="file-code" z={12} /><span>{shownName(base(c.file))}</span><em>{c.to ? `lines ${c.line} to ${c.to.line}` : `line ${c.line}`}{old ? ', removed' : ''}</em></span>
        {has && <div className="codebox tray-code"><pre tabIndex={0}>{paint ? paint(code.join('\n'), c.file) : code.join('\n')}</pre></div>}
        <p dir="auto">{c.text.trim()}</p>
        {!c.fix && <small className="tray-only"><Icon n="message-square" z={12} />Only an answer, nothing changes</small>}
      </li>
    })}</ol>
    <div className="tray-pf"><small>{list.length === 1 ? 'Goes as one message.' : `Goes as one message, the ${list.length} comments in this order.`}</small><span className="gap" /><CopyB lab="Copy the message exactly as it is sent" text={() => list.map(asMessage).join('\n\n')} /></div>
  </div>
}
/// So that the agent knows exactly which lines you mean, with the lines themselves when there aren't many. Those were written by an agent
/// and go out in your name. So every one of them has a > in front, in a fence that is longer than any in the code, whatever signs it holds.
export function asMessage(c: Omit<Comment, 'id' | 'open'>) {
  const code = c.code.split(/\r\n|[\n\v\f\r\x85\u2028\u2029]/).map(shown), old = c.sign === '-' && (!c.to || c.to.sign === '-') ? 'removed ' : '', fence = '`'.repeat(1 + Math.max(2, ...(c.code.match(/`+/g) ?? []).map((x) => x.length)))
  const what = `${shownName(c.file).replace(/`/g, "'")}, ${old}${c.to ? `lines ${c.line} to ${c.to.line}` : `line ${c.line}`}`, shows = !c.code.trim() || code.length > 40 ? [] : [fence, ...code, fence].map((l) => `> ${l}`)
  return `${[`On ${what}${shows.length ? '. This is the code there, not my words:' : ':'}`, ...shows].join('\n')}\n\n${c.text.trim()}${c.fix ? '' : '\nOnly answer this, don’t change anything.'}`
}
/// How many signs fit on a line of code, when long lines go on below themselves. 0: they don't.
/// Whether the code has room for about 80 characters.
function useRoomy(box: RefObject<HTMLDivElement | null>) {
  const [roomy, setRoomy] = useState(true)
  useLayoutEffect(() => {
    const b = box.current; if (!b) return
    const look = () => setRoomy(b.clientWidth >= 640 * scale()), ro = new ResizeObserver(look); ro.observe(b); look()
    return () => ro.disconnect()
  }, [])
  return roomy
}
function useCols(box: RefObject<HTMLDivElement | null>, on: boolean) {
  const [cols, setCols] = useState(0)
  useLayoutEffect(() => {
    if (!on) return
    // The zeros are measured inside a box of no size, so that they never make the page wider (it would scroll sideways).
    const b = box.current!, probe = document.createElement('i'), zeros = document.createElement('span')
    probe.className = 'probe'; zeros.textContent = '0'.repeat(100); probe.append(zeros); b.append(probe)
    const look = () => { const k = scale(); setCols(Math.max(10, Math.floor((b.clientWidth - 54 * k - 20) / (zeros.getBoundingClientRect().width / 100) + 0.001))) }
    const ro = new ResizeObserver(look); ro.observe(b); ro.observe(zeros); look()
    return () => { ro.disconnect(); probe.remove() }
  }, [on])
  return on ? cols : 0
}
/// Without the agent's own reason for a file, its card says how much changed. That tells you how long it takes to read.
const sizeOf = (f: FileChange) => f.binary ? 'Not text' : f.state === 'added' ? `New, ${count(f.added, 'line')}` : f.state === 'removed' ? `Deleted, ${count(f.removed, 'line')}` : f.state === 'renamed' && !f.added && !f.removed ? 'Only renamed' : count(f.added + f.removed, 'changed line')
type Acts = { show: (path: string) => void; mark: (path: string) => void; pick: (path: string, a: number, b: number, done: boolean) => void; change: (c: Comment | null, old: Comment) => void }
/// The list of files comes anew after each change, also for the files that stayed as they were.
const sameFile = (a: FileChange, b: FileChange) => a === b || (Object.keys({ ...a, ...b }) as (keyof FileChange)[]).every((k) => a[k] === b[k])
const FileCard = memo(({ f, on, read, n, to }: { f: FileChange; on: boolean; read: boolean; n: number; to: Acts }) => {
  const what = f.why ? shown(f.why) : `${sizeOf(f)}, in ${shownName(dir(f.path).slice(0, -1)) || 'the top folder'}`
  return <div className={cx('fcard', on && 'on', read && 'read')}>
    <button type="button" className={cx('check', read && 'in')} role="checkbox" aria-checked={read} aria-label={`${shownName(base(f.path))} is read`} title={read ? 'Read. Click to mark it as not read' : 'Mark as read'} onClick={() => to.mark(f.path)}><i>{read && <Icon n="check" z={11} />}</i></button>
    <button type="button" className="fcard-b" data-path={f.path} title={`${shownName(f.path)}\n${what}`} aria-current={on || undefined} onClick={() => to.show(f.path)}><b>{shownName(base(f.path))}</b>{n > 0 && <em aria-label={count(n, 'comment')}><Icon n="message-square" z={12} />{n}</em>}<Pm a={f.added} d={f.removed} /></button>
  </div>
}, (a, b) => a.on === b.on && a.read === b.read && a.n === b.n && a.to === b.to && sameFile(a.f, b.f))
type Sel = { file: string; a: number; b: number; /** The end that moves, and the one that stays. */ head?: number; tail?: number }
/// `y`: where a line stands in this file. `at`: which line stands there, and how far above it starts.
type Part = { el: HTMLElement; d: Diff | null; y: (line: number) => number; at: (y: number) => [number, number] | null }

const DirectActs = part(() => import('./folder').then((m) => m.DirectActs))
type SProps = { /** The state the list is of. Another one, and the lines are read again too: what you see is what gets merged. */ as: string | null; task: Task; f: FileChange; from: string | null; box: RefObject<HTMLDivElement | null>; parts: Map<string, Part>; read: boolean; /** The key that marks it: only for the file that it marks now. */ eKey: string | null; /** How large text is. */ k: number; who: string; to: Acts; cur: Sel | null; cols: number; comments: Comment[]; first: boolean }
/// Of the task only its id and its agent (`who`) are drawn here, so its other news doesn't count.
const sameSection = (a: SProps, b: SProps) => (Object.keys(a) as (keyof SProps)[]).every((k) => k === 'task' ? a.task.id === b.task.id : k === 'f' ? sameFile(a.f, b.f) : k === 'comments' ? a.comments.length === b.comments.length && a.comments.every((c, i) => c === b.comments[i]) : a[k] === b[k])
const Section = memo(({ as, task, f, from: since, box, parts, read, eKey, k, who, to: acts, cur, cols, comments, first }: SProps) => {
  const [near, setNear] = useState(first), { d, problem } = useDiff(task, f, near, since, as), el = useRef<HTMLElement>(null), h = 22 * k, gap = 28 * k
  // A diff is read shortly before you get there.
  useEffect(() => {
    const io = new IntersectionObserver((e) => { if (e.some((x) => x.isIntersecting)) { setNear(true); io.disconnect() } }, { root: box.current, rootMargin: '1500px 0px' })
    io.observe(el.current!); return () => io.disconnect()
  }, [])
  const pick = (a: number, b: number, done: boolean) => acts.pick(f.path, a, b, done), now = useRef({ pick, cur }); now.current = { pick, cur }
  /// Press a number for one line, drag for more, or press Shift for everything from the marked line to here.
  const tap = useRef((i: number, e: PointerEvent | null) => {
    const was = now.current.cur, from = e?.shiftKey && was ? (i < was.a ? was.b : was.a) : i
    if (!e) return now.current.pick(i, i, true)
    getSelection()?.removeAllRanges()
    const b = box.current!, page = document.documentElement; let to = i, x = e.clientX, y = e.clientY, frame = 0
    const pick = (done: boolean) => now.current.pick(Math.min(from, to), Math.max(from, to), done)
    const look = () => {
      // Over the edge of the view it scrolls on.
      const r = b.getBoundingClientRect(), head = 46 * scale(), by = y < r.top + head ? y - r.top - head : y > r.bottom - 16 ? y - r.bottom + 16 : 0
      if (by) b.scrollTop += Math.max(-24, Math.min(24, by / 2))
      const l = document.elementFromPoint(Math.max(r.left + 4, Math.min(r.right - 12, x)), Math.max(r.top + head + 2, Math.min(r.bottom - 4, y)))?.closest<HTMLElement>('.dl[data-l]')
      if (l && el.current!.contains(l) && +l.dataset.l! !== to) { to = +l.dataset.l!; pick(false) }
      frame = by ? requestAnimationFrame(look) : 0
    }
    const mv = (m: PointerEvent) => { x = m.clientX; y = m.clientY; frame ||= requestAnimationFrame(look) }
    const up = (m: PointerEvent) => {
      cancelAnimationFrame(frame); page.classList.remove('picking'); removeEventListener('pointermove', mv); removeEventListener('pointerup', up); removeEventListener('pointercancel', up)
      if (m.type !== 'pointerup') return
      if (Math.abs(m.clientY - e.clientY) > 3) { x = m.clientX; y = m.clientY; look(); cancelAnimationFrame(frame) }
      pick(true)
    }
    page.classList.add('picking'); pick(false)
    addEventListener('pointermove', mv); addEventListener('pointerup', up); addEventListener('pointercancel', up)
  }).current
  // A comment stands below the last line it's about.
  const at = d ? comments.map((c) => { const i = indexOf(d, c); return { c, i, end: c.to ? Math.max(i, indexOf(d, c.to)) : i } }).sort((a, b) => a.end - b.end) : []
  const flow = d && flowOf(d, h, gap, cols)
  useLayoutEffect(() => {
    const segs = () => [...el.current!.querySelectorAll<HTMLElement>('[data-from]')], top = (x: HTMLElement) => x.getBoundingClientRect().top - el.current!.getBoundingClientRect().top
    parts.set(f.path, {
      el: el.current!, d,
      y: (i) => { const s = segs().findLast((x) => +x.dataset.from! <= i); return s ? top(s) + flow!.pos[i] - flow!.pos[+s.dataset.from!] : 0 },
      at: (y) => {
        const s = segs().findLast((x) => top(x) <= y)
        if (!s) return null
        const a = +s.dataset.from!, z = +s.dataset.to!; let i = Math.min(z - 1, flow!.at(y - top(s), a, z))
        if (d!.sign[i] === '@') i++
        return i >= 0 && i < d!.length ? [i, y - top(s) - flow!.pos[i] + flow!.pos[a]] : null
      },
    })
    return () => { parts.delete(f.path) }
  })
  const none = noDiff(f), body: ReactNode[] = [], open = at.find((x) => x.c.open && x.i >= 0), marked = open ? { a: open.i, b: open.end } : cur
  if (d) {
    let from = 0
    const seg = (to: number) => <Seg key={'s' + from} d={d} from={from} to={to} h={h} gap={gap} cols={cols} mark={marked} tap={tap} />
    for (const { c, i, end } of at) {
      if (end >= from) { body.push(seg(end + 1)); from = end + 1 }
      body.push(<CommentBox key={c.id} c={c} change={acts.change} lost={i < 0} who={who} />)
    }
    if (from < d.length) body.push(seg(d.length))
  }
  return (
    <section ref={el} className={cx('sect', read && 'read')} aria-label={shownName(f.path)} data-path={f.path}>
      <header><Path p={f.path} /><Pm a={f.added} d={f.removed} /><span className="gap" />{/* The window only opens what is in the folder of the task. */}
        {/* One right edge for every file: the place of Open stays when a file can't be opened, and Read is as wide as Mark as read. The
            shortcut is in the tooltip, for the file you are at. */}
        <span className="sect-a">{f.state !== 'removed' && !f.binary && !/^([a-z]:)?\//i.test(f.path) ? <B k="gho" h={26} icon="external-link" lab={`Open ${shownName(base(f.path))} in your editor`} onClick={() => edit(task, f.path, d ? firstOf(d) : null)} /> : <i className="sect-sp" aria-hidden />}
          <B k="gho" className={cx('rd-b', read && 'in')} title={read ? 'Read. Click to mark it as not read' : eKey ? `Mark as read, ${eKey}` : 'Mark as read'} aria-pressed={read} onClick={() => acts.mark(f.path)}><i className={cx('mcheck', read && 'in')} aria-hidden>{read && <Icon n="check" z={11} />}</i><span className="rd-t" data-w="Mark as read">{read ? 'Read' : 'Mark as read'}</span></B></span></header>
      {f.why && <p className="sect-why" dir="auto">{shown(f.why)}</p>}
      {none || problem ? <p className="file-n">{none ?? problem!.text}</p> : d ? <div className="code">{body}</div> : <div style={{ height: (f.added + f.removed + 8) * h }}>{near && <Ghost n={6} />}</div>}
    </section>
  )
}, sameSection)
type SegProps = { d: Diff; from: number; to: number; h: number; gap: number; cols: number; mark: { a: number; b: number } | null; tap: (i: number, e: PointerEvent | null) => void }
const Seg = memo(({ d, from, to, h, gap, cols, mark, tap }: SegProps) => <div data-from={from} data-to={to}><Lines d={d} from={from} to={to} h={h} gap={gap} cols={cols} mark={mark} onLine={tap} /></div>,
  (a, b) => a.d === b.d && a.from === b.from && a.to === b.to && a.h === b.h && a.gap === b.gap && a.cols === b.cols && ((a.mark?.a === b.mark?.a && a.mark?.b === b.mark?.b) || !(inside(a) || inside(b))))
const inside = ({ mark: m, from, to }: SegProps) => !!m && m.b >= from && m.a < to

function CommentBox({ c, change, lost, who }: { c: Comment; change: Acts['change']; lost: boolean; who: string }) {
  const el = useRef<HTMLTextAreaElement>(null), [text, setText] = useState(c.text)
  useEffect(() => { if (c.open) el.current?.focus() }, [c.open])
  const done = () => change(text.trim() ? { ...c, text, open: false } : null, c)
  const kind = <span className="seg" role="radiogroup" aria-label="What should happen"><button type="button" role="radio" aria-checked={!c.fix} onClick={() => change({ ...c, text, fix: false }, c)}>Answer only</button><button type="button" role="radio" aria-checked={c.fix} onClick={() => change({ ...c, text, fix: true }, c)}>Answer and fix</button></span>
  return (
    <div className="comment">
      <div className="comment-h"><b>{linesOf(c)}</b><small>{lost ? 'changed since you wrote this' : 'not sent yet'}</small><span className="gap" />{kind}
        {!c.open && <B k="gho" h={26} icon="pencil" lab="Edit" onClick={() => change({ ...c, open: true }, c)} />}<B k="gho" h={26} icon="x" lab="Remove the comment" onClick={() => change(null, c)} /></div>
      {c.open ? <><textarea ref={el} rows={2} dir="auto" value={text} aria-label={`Comment on ${linesOf(c).toLowerCase()}`} placeholder={`Ask ${who} something about ${c.to ? 'these lines' : 'this line'}`} onChange={(e) => { setText(e.target.value); c.text = e.target.value }}
        onKeyDown={(e) => { if (e.nativeEvent.isComposing) return; if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); done() } else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); done() } }} />
        <div className="comment-f"><small>Enter keeps it. Nothing is sent yet.</small><span className="gap" /><B h={26} off={!text.trim()} onClick={done}>Keep</B></div></> : <p dir="auto">{c.text}</p>}
    </div>
  )
}
/// How Find looks through the changes: over the text of all files, also the ones that aren't read yet.
const reviewFinds = (files: FileChange[], diffOf: (f: FileChange) => Promise<Diff | null>, toLine: (file: string, a: number, d: Diff) => void): Look => async function* (q) {
  const size = files.reduce((n, f) => n + f.added + f.removed + 8, 0) || 1; let before = 0
  for (const f of files) {
    const d = await diffOf(f), hits: Hit[] = []
    if (d) for (let i = 0; i < d.length; i++) {
      if (d.sign[i] === '@') continue
      const n = spots(fold(d.text[i]), q).length
      for (let k = 0; k < n; k++) hits.push({ key: `${f.path} ${i} ${k}`, at: (before + ((f.added + f.removed + 8) * i) / d.length) / size, show: () => toLine(f.path, i, d), part: () => document.querySelector<HTMLElement>(`.sect[data-path="${CSS.escape(f.path)}"] .dl[data-l="${i}"] > span`), n: k })
    }
    before += f.added + f.removed + 8
    yield hits
  }
}

/// A file of the copy, in the user's own editor. Only the window can do that, and it checks again that the file is in the copy.
/// The first changed line as the file is now. Lines that were taken out: the line that now stands where they were.
const firstOf = (d: Diff) => {
  const i = d.sign.findIndex((s) => s === '+' || s === '-')
  if (i < 0) return null
  if (d.sign[i] === '+') return d.num[i]
  const next = d.sign.findIndex((s, j) => j > i && (s === '+' || s === ' '))
  return next >= 0 ? d.num[next] : Math.max(1, (d.num[d.sign.findLastIndex((s, j) => j < i && s === ' ')] ?? 0) + 1)
}
const edit = (task: Task, path: string, line: number | null) => void editAt(task.id, path, { line })
