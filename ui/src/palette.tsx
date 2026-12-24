import './palette.css'
import { openFeedback, repo } from './feedback-open'
import { openSetup } from './setup-open'
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { tell } from './ask'
import { openChecks } from './checks-open'
import { fromSearch } from './composer'
import { keysOpen } from './frame'
import { B, clock, count, cx, Dialog, Icon, Mark, signOf } from './kit/kit'
import { change, keyOf } from './theme'
import type { IconName } from './kit/icons'
import { askLook, canAsk } from './ai-review'
import { asked, noPlan, OwnIcon, type Recent, search, sSearch, toggle, toOverview, useAnswers } from './nav'
import { fold, hold, when } from './nav-more'
import { askedFor, isTerm, stepsOf } from './plain'
import { shown, shownText } from './shown'
import { addProject } from './start'
import { goItems } from './goopen'
import { placeName } from './works'
import { allPinned, archive, comeBack, laterBox, pin } from './putaway'
import { spot } from './said'
import { bringBack, remove, rename, short } from './tasks'
import { deleteWord, goneOn } from './tasks-more'
import { showSubs } from './subagents-open'
import { agentName, ask as call, busy, keep, needsYou, sAny, shell, shelved, skills, sWorld, useSignal, useWorld, world } from './store'
import type { Id, Problem, Project, Question, SaidLine, Task } from './types'
import { act, fits, go, lastTask, nextTask, openTab, openTask, say, type SetPage, showFile, togglePanel, toggleSide, ui, view, waitingTasks, zoom } from './ui'
import { systemName } from './system-words'
import { shortcutLabel } from './command'

// ---------- finding

/// `own` and `also` are places in the list of all words, so that every word is compared only once per search.
/// Words that also find the items of goItems in goopen.tsx, by their icon.
const goWords: Record<string, string> = { 'message-square': 'side question btw ask without disturbing', bot: 'hand over move switch agent claude codex opencode', 'git-branch': 'branch fork new chat go on from here', history: 'earlier versions back', clock: 'limit go on by itself wait', check: 'limit go on by itself wait' }
type Entry<T> = { of: T; name: string; own: number[]; also: number[]; at: string; plus: number }
type Found<T> = { of: T; at: string; score: number }

export { fold }
const WORD = /\p{L}+|\p{N}+/gu
const maskOf = (w: string) => { let m = 0; for (let i = 0; i < w.length; i++) m |= 1 << (w.charCodeAt(i) % 31); return m }
const bits = (n: number) => { let c = 0; for (; n; n &= n - 1) c++; return c }

/// How many letters are wrong, missing, extra or swapped between what you typed and the start of a word. Stops above `most`.
let rows = [new Uint8Array(64), new Uint8Array(64), new Uint8Array(64)]
export function typos(a: string, b: string, most: number): number {
  const n = Math.min(b.length, a.length + most), m = a.length
  if (m > 60 || n < m - most) return most + 1
  let [two, one, now] = rows
  for (let j = 0; j <= n; j++) one[j] = j
  for (let i = 1; i <= m; i++) {
    now[0] = i; let low = i
    for (let j = 1; j <= n; j++) {
      let d = Math.min(one[j] + 1, now[j - 1] + 1, one[j - 1] + (a.charCodeAt(i - 1) === b.charCodeAt(j - 1) ? 0 : 1))
      if (i > 1 && j > 1 && a.charCodeAt(i - 1) === b.charCodeAt(j - 2) && a.charCodeAt(i - 2) === b.charCodeAt(j - 1)) d = Math.min(d, two[j - 2] + 1)
      now[j] = d; if (d < low) low = d
    }
    if (low > most) return most + 1
    const t = two; two = one; one = now; now = t
  }
  let best = most + 1
  for (let j = Math.max(0, m - most); j <= n; j++) best = Math.min(best, one[j])
  return best
}
const slips = (w: string) => (w.length < 4 ? 0 : w.length < 8 ? 1 : 2)

export class Finder<T> {
  private at = new Map<string, number>()
  private words: string[] = []
  private masks: number[] = []
  list: Entry<T>[] = []
  private read(s: string) { return (fold(s).match(WORD) ?? []).map((w) => { let i = this.at.get(w); if (i === undefined) { this.at.set(w, (i = this.words.length)); this.words.push(w); this.masks.push(maskOf(w)) } return i }) }
  /// `also` are words that find it too, but count for less. `at` decides between two that fit as well, `plus` puts some first.
  entry(of: T, name: string, also: string, at = '', plus = 0): Entry<T> { return { of, name: fold(name), own: this.read(name), also: this.read(also), at, plus } }

  /// Every word you type has to fit, in any order. Only when nothing fits, words with a typo count too, unless `strict`.
  find(text: string, most: number, loose = false, strict = false): Found<T>[] {
    const q = [...new Set(fold(text).match(WORD))]
    if (!q.length) return []
    let all = this.pass(q, false, loose)
    if (!all.length && !strict && q.some(slips)) all = this.pass(q, true, loose)
    return all.sort((a, b) => b.score - a.score || (a.at < b.at ? 1 : a.at > b.at ? -1 : 0)).slice(0, most)
  }
  private pass(q: string[], slip: boolean, loose: boolean) {
    const n = this.list.length, sum = new Float32Array(n), got = new Uint8Array(n), fits = new Uint8Array(this.words.length)
    q.forEach((w, nth) => {
      const mask = maskOf(w), k = slip ? slips(w) : 0
      for (let i = 0; i < this.words.length; i++) {
        const x = this.words[i], more = x.length - w.length, at = more < 0 ? -1 : x.indexOf(w)
        if (at >= 0) { fits[i] = !more ? 100 : !at ? 84 - Math.min(20, more) : w.length > 1 ? 44 : 0; continue }
        const d = k && more >= -k && bits(mask & ~this.masks[i]) <= k ? typos(w, x, k) : 99
        fits[i] = d > k ? 0 : 40 - d * 8 - Math.min(6, Math.abs(more))
      }
      for (let i = 0; i < n; i++) {
        if (!loose && got[i] < nth) continue
        const e = this.list[i]; let best = 0
        for (let j = 0; j < e.own.length; j++) if (fits[e.own[j]] > best) best = fits[e.own[j]]
        // Two letters in the middle of a word you don't see say nothing: “hi” isn't “archive”.
        for (let j = 0; j < e.also.length; j++) if ((w.length > 2 || this.words[e.also[j]].startsWith(w)) && fits[e.also[j]] / 2 > best) best = fits[e.also[j]] / 2
        if (best) { sum[i] += best; got[i]++ }
      }
    })
    const out: Found<T>[] = [], whole = q.join(' ')
    for (let i = 0; i < n; i++) if (got[i] === q.length || (loose && got[i])) {
      const e = this.list[i]
      out.push({ of: e.of, at: e.at, score: sum[i] + got[i] * 200 + (e.name.startsWith(whole) ? 30 : q.length > 1 && e.name.includes(whole) ? 20 : 0) + e.plus })
    }
    return out
  }
}
/// The parts of a name that fit what you typed, to make them bold.
export function marks(name: string, text: string): [number, number][] {
  const q = fold(text).match(WORD) ?? [], out: [number, number][] = []
  for (const m of fold(name).matchAll(WORD)) {
    let best: [number, number] | null = null
    for (const w of q) {
      const i = m[0].indexOf(w)
      if (i >= 0 && (w.length > 1 || i === 0)) { if (!best || w.length > best[1] - best[0]) best = [m.index + i, m.index + i + w.length] }
      else if (!best && slips(w) && typos(w, m[0], slips(w)) <= slips(w)) best = [m.index, m.index + m[0].length]
    }
    if (best) out.push(best)
  }
  return out
}

// ---------- what can be found

const says = (t: Task) => {
  if (t.deleted) return `deleted, stays until ${goneOn(t)}`
  if (t.put?.archived) return 'in the archive'
  const q = t.question
  if (q) return q.kind === 'plan' ? noPlan(q) ? 'asks if it may start' : 'has a plan for you' : q.kind === 'choice' ? 'asks you something' : q.step?.kind === 'command' ? 'wants to run a command' : q.step?.kind === 'edit' ? stepsOf(q).length > 1 ? `wants to change ${stepsOf(q).length} files` : 'wants to change a file' : q.step?.kind === 'page' ? (isTerm(q.step) ? 'wants to read your terminal' : 'wants to use the page') : 'asks if it may go on'
  return { starting: 'is starting', working: 'is working', question: 'asks you something', stopped: 'stopped', failed: 'failed', ready: 'has changes to read', answered: 'answered', done: 'done', merging: 'is merging', merged: `merged ${clock(t.since)}` }[t.state]
}
const tasks = new Finder<Task>(), known = new WeakMap<Task, { name: string; e: Entry<Task> }>()
let fresh = false
for (const x of [sAny, sWorld]) x.sub(() => { fresh = false })
/// Only tasks that changed are read again, so opening this with thousands of them costs nothing.
export function taskFinder() {
  if (fresh) return tasks
  tasks.list = [...world.tasks.values()].map((t) => {
    const name = placeName(t), was = known.get(t)
    if (was?.name === name) return was.e
    const e = tasks.entry(t, t.title, `${name} ${agentName(t.agent)} ${says(t)}${t.state === 'ready' ? ' review' : ''}`, t.since, t.deleted ? -30 : needsYou(t) ? 12 : t.state === 'merged' ? -8 : 0); known.set(t, { name, e })
    return e
  })
  fresh = true
  return tasks
}

type Action = { t: string; icon: IconName | 'overview'; keys?: string; also?: string; do: () => void; /** Shows before you type. */ first?: boolean; /** Has its own place, so it isn't looked up by its name. */ label?: string }
function actions(): Action[] {
  const v = view(), t = 'task' in v && v.task ? world.tasks.get(v.task) : undefined, p = here(), dark = document.documentElement.dataset.theme !== 'light'
  return [
    ...(p ? [{ t: `New task in ${p.name}`, icon: 'square-pen', keys: keyOf('new'), also: 'start create chat', first: true, do: () => go({ at: 'new', project: p.id }) } as const] : []),
    // What you set once isn't in the menu of the project. It is on its page, and here by the name it had there.
    ...(p ? [
      { t: `Checks for ${p.name}`, icon: 'list-checks', also: 'tests commands before merging own', do: () => openChecks(p.id) } as const,
      { t: `Getting copies ready for ${p.name}`, icon: 'package', also: 'setup set up install copy worktree env files first', do: () => openSetup(p.id) } as const,
      { t: `Find the folder of ${p.name}`, icon: 'search', also: 'moved renamed project missing path', do: () => void import('./computer').then((m) => m.findFolder(p)) } as const,
    ] : []),
    { t: 'New chat without a folder', icon: 'message-square', keys: p ? undefined : keyOf('new'), also: 'start task ask question', first: !p, do: () => go({ at: 'new', project: '' }) },
    ...(waitingTasks().length ? [{ t: 'Next that needs you', icon: 'arrow-down', keys: keyOf('next'), also: 'question waiting answer', first: true, do: nextTask } as const] : []),
    { t: 'Overview', icon: 'overview', also: 'all tasks home list', first: (v.at as string) !== 'overview', do: toOverview },
    ...(t ? [
      ...(t.lines.files ? [{ t: 'Read the changes', icon: 'eye', also: 'review diff files merge', first: true, do: () => go({ at: 'review', task: t.id }) } as const] : []),
      ...(canAsk(t) ? [{ t: 'Get a second opinion', icon: 'bot', also: 'review another agent look check changes mistakes', do: () => askLook(t) } as const] : []),
      { t: 'Rename this task', icon: 'pencil', keys: keyOf('rename'), also: 'title name', do: () => rename(t) } as const,
      { t: allPinned([t]) ? 'Take this task off the top' : 'Pin this task', icon: 'pin', keys: keyOf('pin'), also: 'pinned star favourite favorite top', do: () => void pin([t]) } as const,
      ...(shelved(t) ? [{ t: 'Bring this task back', icon: 'undo-2', also: 'later archive unarchive put away snooze', do: () => void comeBack([t]) } as const] : []),
      ...(t.put.archived ? [] : [{ t: 'Put this task away until later', icon: 'clock', keys: keyOf('later'), also: 'snooze hide until tomorrow later', do: () => laterBox.open([t]) } as const, { t: 'Archive this task', icon: 'archive', keys: keyOf('archive'), also: 'close done hide', do: () => void archive([t]) } as const]),
      { t: `${deleteWord([t])} this task`, icon: 'trash', also: 'remove throw away trash', do: () => remove([t]) } as const,
      ...(busy(t) ? [{ t: 'Stop this task', icon: 'pause', keys: 'Esc', also: 'pause cancel halt', do: () => void tell({ cmd: 'task.stop', args: { task: t.id } }) } as const] : []),
      ...(t.state === 'stopped' || t.state === 'failed' ? [{ t: 'Continue this task', icon: 'play', also: 'resume try again go on', do: () => void tell({ cmd: 'task.continue', args: { task: t.id } }) } as const] : []),
      // Each with its own words: with one set for all, a search for one of them could pick another.
      ...goItems(t).flatMap((x) => (x && x.do ? [{ t: String(x.t), icon: x.icon!, also: goWords[x.icon as string] ?? 'go on', do: x.do } as const] : [])),
      { t: 'Go to a file', icon: 'file-code', keys: keyOf('files'), also: 'find files folder open tree of this task', first: true, do: () => openTab('files') } as const,
      { t: 'Subagents of this task', icon: 'bot', also: 'helpers agents workers background running', do: () => { go({ at: 'chat', task: t.id }); showSubs(t.id) } } as const,
      { t: 'Open the terminal', icon: 'square-terminal', keys: keyOf('term'), also: 'shell console command powershell', first: true, do: () => openTab('term') } as const,
      ...(v.at === 'chat' ? [{ t: 'Hide or show the changes', icon: 'panel-right', keys: keyOf('panel'), also: 'panel side', do: togglePanel } as const] : []),
    ] : []),
    ...(repo ? [{ t: 'Send feedback', icon: 'message-square', also: 'report a problem bug wrong idea issue suggest github help', do: openFeedback } as const] : []),
    { t: 'Later', icon: 'clock', also: 'put away archive archived snoozed hidden tasks', do: () => laterBox.open([]) },
    { t: 'Bring chats over', icon: 'history', also: 'import claude code codex old chats projects sessions history', do: () => go({ at: 'settings', page: 'old' }) },
    { t: world.projects.size ? 'Open another folder' : 'Open a folder', icon: 'folder', also: 'add project new repository', first: true, do: () => void addProject().then((x) => x && go({ at: 'new', project: x.id })) },
    { t: dark ? 'Make it light' : 'Make it dark', icon: dark ? 'sun' : 'moon', also: 'theme colour color look dark light mode white black', do: () => change({ theme: dark ? 'light' : 'dark' }) },
    { t: `Same colours as ${systemName() || 'the system'}`, icon: 'monitor', also: 'theme color look dark light system', do: () => change({ theme: 'system' }) },
    { t: 'Hide or show the sidebar', icon: 'panel-left', keys: keyOf('side'), also: 'left menu', do: toggleSide },
    { t: 'Settings', icon: 'settings', keys: keyOf('settings'), also: 'options preferences look layout', do: () => go({ at: 'settings', page: 'look' }) },
    { t: 'Last used task', icon: 'history', keys: keyOf('last'), also: 'back previous', do: lastTask },
    { t: 'Larger text', icon: 'plus', keys: keyOf('larger'), also: 'zoom in bigger size', do: () => zoom(0.1) },
    ...(ui.zoom !== 1 ? [{ t: 'Normal size', icon: 'search', keys: keyOf('size'), also: 'zoom reset text', do: () => zoom(0) } as const] : []),
    { t: 'Look for agents again', icon: 'refresh-cw', also: 'check install sign in claude codex', do: () => void tell({ cmd: 'agents.check', args: {} }, 'Looked for agents again') },
    { t: 'All shortcuts', icon: 'keyboard', keys: keyOf('keys'), also: 'keys keyboard help', first: true, do: () => keysOpen.f?.(true) },
  ]
}
/// The project you are working in: the one of the open task, or the one used last.
const here = (): Project | undefined => {
  const v = view(), t = 'task' in v && v.task ? world.tasks.get(v.task) : undefined
  return world.projects.get(t?.project ?? ('project' in v && v.project !== undefined ? v.project : keep.get('project', '')))
}
/// Puts your words in the box of a new task. Nothing starts until you send it.
function write(text: string) {
  const at = view().at === 'new'
  const result = fromSearch(text, at)
  if (result === 'busy') return 'Check your existing draft in New task first. You can copy these words here.'
  if (result === 'failed') return 'Couldn’t save this message. Copy your words or try again.'
  if (!at) go({ at: 'new', project: here()?.id ?? '' })
  setTimeout(() => { if (view().at === 'new') act.focus?.() })
}

// ---------- what a project can do, its files, and the settings

/// Commands of the project you are in: what its agent started, its checks, your own prompts and the skills its agents know.
/// An agent's own `/name` commands are only in the `/` list of the message box, which knows the agent.
/// A prompt or a skill goes into the box of a new task, and nothing starts until you send it.
type Cmd = { t: string; sub: string; icon: IconName; also: string; do?: () => void; /** Goes into a new task. */ writes?: string; skill?: boolean }
function commands(p: Project | undefined, t: Task | undefined): Cmd[] {
  const out: Cmd[] = []
  if (t) for (const g of t.programs ?? []) out.push(g.state === 'running' || g.state === 'starting'
    ? { t: `Stop ${g.name}`, sub: 'started by its agent', icon: 'stop', also: 'program server site end quit', do: () => void tell({ cmd: 'task.program.stop', args: { task: t.id, program: g.id } }) }
    : { t: `Start ${g.name}`, sub: 'started by its agent before', icon: 'play', also: 'program server site run again', do: () => void tell({ cmd: 'task.program.start', args: { task: t.id, program: g.id } }) })
  if (t && t.checks.length && !t.running_checks && !t.deleted) out.push({ t: 'Run the checks again', sub: t.checks.map((c) => c.command).slice(0, 2).join(', '), icon: 'list-checks', also: 'tests test lint build check', do: () => void tell({ cmd: 'task.checks.run', args: { task: t.id } }) })
  for (const x of keep.get<{ id: string; name: string; text: string }[]>('prompts', [])) if (x.text.trim()) out.push({ t: x.name.trim() || short(x.text.replace(/\s+/g, ' ').trim()), sub: 'your own prompt', icon: 'message-square', also: `prompt saved ${x.text.slice(0, 200)}`, writes: x.text })
  if (p) { const seen = new Set<string>(); for (const l of skills) if (l.project === p.id) for (const k of l.skills) if (!k.name.startsWith('/') && !seen.has(k.name)) { seen.add(k.name); out.push({ t: shownText(k.name), sub: `a skill of ${agentName(l.agent)}`, icon: 'zap', also: `skill ${k.about.slice(0, 200)}`, writes: `Use the skill “${k.name}”. `, skill: true }) } }
  return out
}

/// Files of the project you are in, from the copy of the open task when it's one of this project. The engine finds them.
function useFiles(q: string, project: Id | undefined, task: Id | null) {
  const key = `${project} ${task} ${q}`, [got, setGot] = useState<{ key: string; paths: string[] } | null>(null), on = !!project && q.length > 1
  useEffect(() => {
    if (!on) return
    let live = true
    const i = setTimeout(() => void call({ cmd: 'files.find', args: { project: project!, task, text: q, first: [], limit: 6 } }).then((r) => { if (live) setGot({ key, paths: r.is === 'found' ? r.hits.filter((h) => h.files === null).map((h) => h.path) : [] }) }, () => { if (live) setGot({ key, paths: [] }) }), 40)
    return () => { live = false; clearTimeout(i) }
  }, [key])
  return { paths: on && got?.key === key ? got.paths : [], waits: on && got?.key !== key }
}

/// Every setting by its name. Read once, when the window is idle after Search's file came, so that neither opening Search nor the
/// first letter waits for it.
type SetRow = { page: SetPage; t: string; where: string; words: string; plug?: string }
let index: Finder<SetRow> | null = null, reading: Promise<Finder<SetRow>> | null = null
const readIndex = () => (reading ??= import('./settings').then((m) => { const f = new Finder<SetRow>(); f.list = m.settingsIndex().map((x) => f.entry(x, x.t, `${x.where} ${x.words}`)); return (index = f) }, (e) => { reading = null; throw e }))
if (typeof requestIdleCallback === 'function') requestIdleCallback(() => void readIndex().catch(() => {}), { timeout: 5000 })
function useSettingsIndex() {
  const [list, setList] = useState(index)
  useEffect(() => { if (!list) void readIndex().then(setList, () => {}) }, [])
  return list
}

// ---------- the window


/// Belongs once in the window, next to the toasts. It listens to Ctrl K itself.
export function Search() {
  useSignal(sSearch)
  return search.open ? <Window close={() => toggle(false)} /> : null
}

/// `alt`: what Ctrl Enter does, such as opening a task beside the one that is open.
type Hit = { key: string; lead: ReactNode; name: string; /** What was said, and where. */ said?: boolean; sub?: string; end?: string; two?: string; go: string; do: () => void; alt?: { t: string; do: () => void }; ask?: { t: Task; q: Question } }
type Group = { title: string; hits: Hit[] }

/// What was said with these words in it. The engine looks, and while it still reads chats there can be more a moment later.
function useSaid(q: string) {
  const [got, setGot] = useState<{ q: string; said: SaidLine[]; fresh: boolean } | null>(null)
  useEffect(() => {
    if (q.length < 2) { setGot(null); return }
    let on = true, again = 0
    const look = () => void call({ cmd: 'said.find', args: { text: q, limit: 60 } }).then((r) => {
      if (!on || r.is !== 'said') return
      setGot({ q, said: r.said, fresh: r.fresh }); if (!r.fresh) again = window.setTimeout(look, 700)
    }, () => { if (on) setGot({ q, said: [], fresh: true }) })
    const i = setTimeout(look, 50)
    return () => { on = false; clearTimeout(i); clearTimeout(again) }
  }, [q])
  return { said: q.length < 2 ? [] : got?.said ?? [], waits: q.length > 1 && got?.q !== q, fresh: got?.fresh ?? true }
}
/// The first of the words has to be in view, so a long sentence begins a little before it.
const near = (text: string, q: string) => { const t = text.replace(/\s+/g, ' ').trim(), at = marks(t, q)[0]?.[0] ?? 0; if (at < 34) return t; const i = t.indexOf(' ', at - 24); return '…' + t.slice(i < 0 || i >= at ? at - 10 : i + 1) }

function Window({ close }: { close: () => void }) {
  useWorld(); useSignal(sAny)
  const [text, setText] = useState(() => { const t = search.text ?? ''; search.text = undefined; return t }), [at, setAt] = useState(0), input = useRef<HTMLInputElement>(null), list = useRef<HTMLDivElement>(null), alt = useRef<(() => void)[]>([])
  // Words asked for while it is open, such as by Search your chats.
  useEffect(() => sSearch.sub(() => { const t = search.text; if (t === undefined) return; search.text = undefined; setText(t); setAt(0); input.current?.focus() }), [])
  const q = text.trim(), p = here(), v = view(), open = 'task' in v && v.task ? world.tasks.get(v.task) : undefined, heard = useSaid(q), [every, setEvery] = useState('')
  // The files are those of the open task when it works in this project. Otherwise those of the project's folder.
  const mine = open && p && open.project === p.id && !open.deleted ? open : undefined, files = useFiles(q, p?.id, mine?.id ?? null), sets = useSettingsIndex()
  const [warning, warn] = useState('')
  /// Words that go into the box of a new task. Search stays open when that box has a draft of its own.
  const put = (text: string) => () => { const problem = write(text); if (problem) warn(problem); else close() }
  const beside = (t: Task) => v.at === 'chat' && open && open.id !== t.id && !t.deleted && fits() >= 2 ? { t: 'Open beside', do: () => void import('./beside').then((m) => m.place(t.id)) } : undefined
  const task = (t: Task, end?: string): Hit => t.deleted ? {
    key: t.id, lead: <span className="dim"><Icon n="trash" z={16} /></span>, name: t.title, sub: `${placeName(t)}, ${says(t)}`, end, go: 'Bring back',
    do: () => void bringBack([t]).then((ok) => { const now = world.tasks.get(t.id); if (ok && now) { say(`“${short(t.title)}” is back`); go({ at: 'chat', task: t.id }) } }),
  } : ({ key: t.id, lead: <Mark s={signOf(t.state)} />, name: t.title, sub: `${placeName(t)}, ${says(t)}`, end, go: 'Open', do: () => openTask(t), alt: beside(t), ask: t.question ? { t, q: t.question } : undefined })
  const action = (a: Action): Hit => ({ key: a.t, lead: a.icon === 'overview' ? <OwnIcon n="overview" z={16} /> : <Icon n={a.icon} z={16} />, name: a.t, end: a.keys, go: 'Do it', do: a.do })
  const command = (c: Cmd): Hit => ({ key: (c.writes ? ':put ' : 'cmd ') + c.t, lead: <Icon n={c.icon} z={16} />, name: c.t, sub: c.sub, go: c.writes ? 'Put in a new task' : 'Do it', do: c.writes ? put(c.writes) : c.do ?? (() => {}) })
  const file = (path: string): Hit => {
    const i = path.lastIndexOf('/'), name = path.slice(i + 1), sub = i > 0 ? path.slice(0, i) : p!.name, lead = <Icon n={/\.(md|txt)$/i.test(name) ? 'file-text' : 'file-code'} z={16} />
    return mine ? { key: 'file ' + path, lead, name, sub, go: 'Open', do: () => { openTab('files'); showFile(mine.id, path) }, alt: { t: 'Open in editor', do: () => void shell()?.openEditor({ task: mine.id, path }).catch((e: Problem) => say(e?.text ?? 'Couldn’t open the file', { bad: true })) } }
      : { key: ':put file ' + path, lead, name, sub, go: 'Ask about it', do: put(`@${path} `) }
  }
  const setting = (x: SetRow): Hit => ({ key: `set ${x.page} ${x.t}`, lead: <Icon n="settings" z={16} />, name: x.t, sub: x.where === 'Plugins' ? x.t === 'Plugins' ? undefined : 'Plugins' : x.where === x.t ? 'Settings' : `Settings, ${x.where}`, go: 'Open', do: () => go(x.page === 'plugins' ? { at: 'plugins', ...(x.plug && { item: x.plug }) } : { at: 'settings', page: x.page }) })
  const start: Hit = { key: ':start', lead: <Icon n="square-pen" z={16} />, name: `Start a task about ${q}`, go: 'Start a task', do: put(q) }

  const line = (s: SaidLine): Hit[] => {
    const t = world.tasks.get(s.task)
    return !t || t.deleted ? [] : [{ key: `${s.chat} ${s.seq}`, lead: <span className="dim"><Icon n="message-square" z={16} /></span>, said: true, name: near(s.text, q), sub: `${s.mine ? 'You' : agentName(t.agent)} in ${t.title}`, end: clock(s.at), go: 'Open there', do: () => { spot.go(t.id, s.seq); go({ at: 'chat', task: t.id }) }, alt: beside(t) && { t: 'Open beside', do: () => { spot.go(t.id, s.seq); beside(t)!.do() } } }]
  }
  const groups: Group[] = []
  let none = false
  if (!q) {
    const now = open?.id ?? '', past = keep.get<Recent[]>('recent', []).filter((x) => x.id !== now && world.tasks.get(x.id) && !world.tasks.get(x.id)!.deleted).slice(0, 5)
    if (past.length) groups.push({ title: 'Last opened', hits: past.map((x) => task(world.tasks.get(x.id)!, clock(x.at))) })
    else if (world.tasks.size) groups.push({ title: 'Newest', hits: [...world.tasks.values()].filter((t) => t.id !== now && !t.deleted).sort((a, b) => b.created.localeCompare(a.created)).slice(0, 5).map((t) => task(t, clock(t.created))) })
    // What this project can do comes after the usual, the first two of it: what its agent started, or your own prompts.
    groups.push({ title: 'From here', hits: [...actions().filter((a) => a.first).map(action), ...commands(p, mine).filter((c) => !c.skill).slice(0, 2).map(command)] })
  } else {
    const ps = new Finder<Project>(); ps.list = [...world.projects.values()].map((x) => ps.entry(x, x.name, x.folder, x.used))
    const as = new Finder<Action>(); as.list = actions().map((a) => as.entry(a, a.t, a.also ?? ''))
    const cs = new Finder<Cmd>(); cs.list = commands(p, mine).map((c) => cs.entry(c, c.t, `${c.sub} ${c.also}`))
    const project = (x: Project): Hit => ({ key: x.id, lead: <Icon n="folder" z={16} />, name: x.name, sub: `${count(x.tasks, 'task')}, ${x.folder}`, go: 'New task here', do: () => go({ at: 'new', project: x.id }) })
    const ts = taskFinder(), most = every === q ? 60 : 6, lines = heard.said.flatMap(line), real = heard.waits || lines.length > 0 || files.paths.length > 0
    // A file whose path has all the words comes right after the tasks. One the engine only found by a few letters here and there
    // comes after the settings, so that “theme” finds the setting Theme first.
    const words = fold(q).match(WORD) ?? [], whole = (path: string) => { const f = fold(path); return words.every((w) => f.includes(w)) }
    const paths = files.paths.slice(0, 5).sort((a, b) => +whole(b) - +whole(a)), near = paths.some(whole)
    // Words with a typo only count when nothing anywhere has the words as typed: else “Hand over” finds the setting with “and”
    // before the action Hand over, because the settings come first.
    const all = (strict: boolean): [string, Hit[]][] => [['Tasks', ts.find(q, 7, false, strict).map((f) => task(f.of))], ...(near ? [['Files', paths.map(file)] as [string, Hit[]]] : []), ['Projects', ps.find(q, 3, false, strict).map((f) => project(f.of))],
      ['Commands', cs.find(q, 4, false, strict).map((f) => command(f.of))], ['Settings', (sets?.find(q, 4, false, strict) ?? []).map((f) => setting(f.of))], ...(near ? [] : [['Files', paths.map(file)] as [string, Hit[]]]), ['Actions', as.find(q, 5, false, strict).map((f) => action(f.of))]]
    let found = all(true)
    if (!real && found.every(([, l]) => !l.length)) found = all(false)
    const empty = found.every(([, l]) => !l.length)
    none = empty && !lines.length && !heard.waits && !files.waits
    if (none) {
      const some = q.includes(' ') ? ts.find(q, 4, true).map((f) => task(f.of)) : []
      groups.push({ title: '', hits: [{ ...start, name: `Start a task with “${q}”`, two: `Puts it in a new message${p ? ` for ${p.name}` : ''}. Nothing starts until you send it.`, end: shortcutLabel('Alt 1') }] })
      if (some.length) groups.push({ title: q.split(/\s+/).length > 2 ? 'Has some of the words' : 'Has one of the words', hits: some })
    } else if (empty && !lines.length) groups.push({ title: '', hits: [start] })
    else for (const [title, l] of found) {
      // What was said comes after the tasks and files, which are short.
      if (title === 'Projects' && lines.length) groups.push({ title: 'In chats', hits: [...lines.slice(0, most), ...(lines.length > most ? [{ key: ':more', lead: <span className="dim"><Icon n="chevron-down" z={15} /></span>, name: `Show ${count(lines.length - most, 'more place')}`, go: 'Show', do: () => setEvery(q) }] : [])] })
      const hits = title === 'Actions' ? [...l, start] : l
      if (hits.length) groups.push({ title, hits })
    }
  }
  const hits = groups.flatMap((g) => g.hits.filter((h) => h)), i = Math.min(at, hits.length - 1), cur = hits[i]
  const take = (h: Hit | undefined) => { if (!h) return; if (!h.key.startsWith(':')) close(); h.do() }
  const aside = (h: Hit | undefined) => { if (!h?.alt) return take(h); close(); h.alt.do() }
  const ask = cur?.ask && q ? cur.ask : undefined
  useLayoutEffect(() => { if (none) alt.current = [() => take(hits[0])]; else if (!ask) alt.current = [] })
  useLayoutEffect(() => { list.current?.querySelector('.hit.on')?.scrollIntoView({ block: 'nearest' }); if (i === 0 && list.current) list.current.scrollTop = 0 }, [i, text])
  // Reads all names now, so that the first letter is as quick as the others.
  useEffect(() => { const i = setTimeout(taskFinder); return () => clearTimeout(i) }, [])
  // A question that comes up under your hands doesn't take an answer for a moment.
  useLayoutEffect(() => { hold() }, [ask?.q.id])

  const now = useRef({ i, n: hits.length, take: () => take(cur), aside: () => aside(cur) }); now.current = { i, n: hits.length, take: () => take(cur), aside: () => aside(cur) }
  useLayoutEffect(() => {
    const el = input.current!
    // On the box itself: the window around it uses the same keys to walk over the buttons.
    const key = (e: KeyboardEvent) => {
      const { i, n, take, aside } = now.current, k = e.key
      if (e.isComposing) return
      if (e.altKey && !e.ctrlKey && /^[1-9]$/.test(k)) { if (!e.repeat) alt.current[+k - 1]?.() }
      else if (k === 'ArrowDown' || k === 'ArrowUp') { if (n) setAt((i + (k === 'ArrowDown' ? 1 : n - 1)) % n) }
      else if (k === 'PageDown' || k === 'PageUp') setAt(k === 'PageDown' ? Math.min(n - 1, i + 8) : Math.max(0, i - 8))
      else if (k === 'Enter') { if (!e.repeat) (e.ctrlKey ? aside : take)() }
      else return
      e.preventDefault(); e.stopPropagation()
    }
    el.addEventListener('keydown', key)
    return () => el.removeEventListener('keydown', key)
  }, [])

  return (
    <Dialog label="Search" close={close} className={cx('find', q && 'typed')}>
      <div className="find-h"><Icon n="search" /><input ref={input} data-first role="combobox" aria-label="Search" aria-expanded aria-controls="find-l" aria-activedescendant={cur ? `find-${i}` : undefined} autoComplete="off" spellCheck={false} placeholder="Find a task, file, chat, command or setting" value={text} onChange={(e) => { setText(e.target.value); setAt(0); warn('') }} />
        {text && <B k="gho" h={26} icon="x" lab="Clear" onClick={() => { setText(''); setAt(0); warn(''); input.current?.focus() }} />}</div>
      <div ref={list} className="find-l" id="find-l" role="listbox" aria-label="Results" onPointerDown={(e) => { if (!(e.target as Element).closest('button')) e.preventDefault() }}>
        {none && <div className="find-n"><b>Nothing found for “{q}”</b><span>{heard.fresh ? `Looked in names${p ? `, the files of ${p.name}` : ''}, settings and chats.` : 'Some chats are still being read. They come here by themselves.'}</span></div>}
        {groups.map((g, n) => {
          const from = groups.slice(0, n).reduce((s, x) => s + x.hits.length, 0)
          return <div key={g.title} role="group" aria-label={g.title || 'Start'}>{g.title && <h3 aria-hidden>{g.title}</h3>}{g.hits.map((h, m) => {
            const on = from + m === i
            return <div key={h.key} id={`find-${from + m}`} role="option" aria-selected={on} className={cx('hit', on && 'on', h.two && 'two', h.said && 'said')} onPointerMove={() => { if (!on) setAt(from + m) }} onClick={(e) => { /* Only what can be pressed in the question answers it. */ if (!(e.target as Element).closest('button, a, input, textarea')) take(h) }}>
              {h.lead}{h.two ? <span><b>{h.name}</b><small>{h.two}</small></span> : <span className="hit-t" title={h.name}><Bold name={h.name} q={q} /></span>}
              {!h.two && (h.sub ? <small className="hit-s" title={h.sub}>{h.sub}</small> : <i />)}{h.end ? <small>{h.end}</small> : !h.two && <i />}
              {on && ask && <Asked key={ask.q.id} {...ask} alt={alt} close={close} />}
            </div>
          })}</div>
        })}
      </div>
      <div className="find-f">{warning && <small role="alert">{warning}</small>}{!q && groups[0]?.title === 'Last opened' && i === 0 && <small>Enter goes back to your last task</small>}{cur?.alt && <B k="gho" keys="Ctrl Enter" onClick={() => aside(cur)}>{cur.alt.t}</B>}<B k="pri" keys="Enter" onClick={() => take(cur)}>{cur?.go ?? 'Open'}</B></div>
    </Dialog>
  )
}
function Bold({ name, q }: { name: string; q: string }) {
  const out: ReactNode[] = []; let from = 0
  for (const [a, b] of q ? marks(name, q) : []) { out.push(name.slice(from, a), <mark key={a}>{name.slice(a, b)}</mark>); from = b }
  return <>{out}{name.slice(from)}</>
}
/// A question with two answers can be answered here. What an agent may do only when it's a command, and only while all of it is
/// in view. For a changed file, or a command that doesn't fit, there is the chat: that shows everything.
function Asked({ t, q, alt, close }: { t: Task; q: Question; alt: { current: (() => void)[] }; close: () => void }) {
  const many = stepsOf(q).length > 1, cmd = shown(many ? askedFor(q) : q.step?.title ?? ''), long = cmd.length > 160 || /\n| {20}/.test(cmd), code = useRef<HTMLElement>(null), [whole, setWhole] = useState(false)
  useLayoutEffect(() => {
    const el = code.current, list = el?.closest('.find-l')
    if (!el || !list) return
    const look = () => { const a = el.getBoundingClientRect(), b = list.getBoundingClientRect(); setWhole(el.scrollHeight <= el.clientHeight + 1 && el.scrollWidth <= el.clientWidth + 1 && a.height > 0 && a.top >= b.top - 1 && a.bottom <= Math.min(b.bottom, innerHeight) + 1) }
    const ro = new ResizeObserver(look); ro.observe(el); ro.observe(list); list.addEventListener('scroll', look, { passive: true }); look()
    return () => { ro.disconnect(); list.removeEventListener('scroll', look) }
  }, [q.id])
  const { p, sent, give } = useAnswers(t, q), seen = q.kind === 'permission' || q.step ? !many && q.step?.kind === 'command' && !long && whole : true
  const perm = q.kind === 'permission', plain = seen && q.kind !== 'plan' && !p.many && (perm || p.answers.length <= 2) && q.parts.length === 1 && (perm || !p.answers.some((a) => a.line))
  const take = p.answers.map((a) => when(() => { void give({ answers: [a.id], text: null }); close() }))
  useLayoutEffect(() => { alt.current = plain && !sent ? take : [] })
  return <div className={cx('hit-q', sent && 'sent')}><span>{q.step?.title && <code ref={code} dir="ltr">{long ? `${cmd.trimStart().split('\n')[0].slice(0, 120)} …` : cmd}</code>}{q.step ? p.line : asked(q)}</span>
    {plain ? <div>{p.answers.map((a, i) => perm && i && i < p.answers.length - 1 ? null : <B key={a.id} h={26} keys={`Alt ${perm && i ? 2 : i + 1}`} onClick={take[i]}>{a.label}</B>)}</div> : !seen && <small>Open it to see all of it and answer</small>}</div>
}
