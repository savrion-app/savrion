import { type Filled, filling, roughly } from './fill'
import { askLook, canAsk } from './ai-review'
import { nameOf as fileName } from './chips'
import './prompt.css'
import { type ReactNode, type RefObject, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { Choice } from './composer'
import { Pic, type Picture } from './colour'
import type { IconName } from './kit/icons'
import { B, clock, count, cx, Dialog, Icon, Menu, type MenuItem, usePop } from './kit/kit'
import { base, dir, fileIcon } from './kit/more'
import { TimeInput } from './timeinput'
import { endOf, inside, mention, plain, type Typed } from './mention'
import { Numbers } from './numbers'
import { shownName } from './shown'
import { tell } from './ask'
import { openFeedback, repo } from './feedback-open'
import { aside, branch, canAside } from './goopen'
import { copy } from './md'
import { openSearch } from './nav'
import { allPinned, archive, pin } from './putaway'
import { agentName, ask, chatOf, keep, modelLabel, modelOf, pushed, settingName, skills, stoppable, world } from './store'
import { showSubs } from './subagents-open'
import { remove, rename, short } from './tasks'
import { deleteWord } from './tasks-more'
import { keyOf } from './theme'
import type { Context, Hit, Id, Problem, Task } from './types'
import { fullest, limitWord } from './usage'
import { usePassed } from './schedule-time'
import { holdLabel, localTime, nextLocal } from './schedule'
import { go, say, type SetPage, speak, useLayer, useUi } from './ui'
import { giveAny } from './works'

/// What opens from the message box: files and folders behind `@`, everything else behind `/` and the plus, and what those lead
/// to. All of it is in a file of its own, read after the first screen. The cursor stays in the box the whole time.

export type Hold = { until: string | null; limit: string | null; /** In words. */ t: string }
export type Sheet = 'hold' | 'memory' | 'saved'
/// Gives true when the key was for the open list.
export type Keys = RefObject<((e: React.KeyboardEvent) => boolean) | null>
/// What the box lets its menus do.
export type Host = {
  project: Id | null; task: Id | null; value: Choice; run: boolean; context?: Context | null; down?: boolean; /** The large box. */ big: boolean
  el: RefObject<HTMLTextAreaElement | null>; text: string; /** What goes along with this message. */ files: string[]; add: (files: string[]) => void
  /// Puts this in the place of that part of the message, as if you typed it, so Ctrl Z takes it back.
  swap: (a: number, b: number, text: string) => void
  set: (c: Partial<Choice>) => void; open: (what: 'mode' | 'model' | Sheet) => void; pick: () => void
  newTask?: boolean; hold: Hold | null; setHold: (h: Hold | null) => void
  /// Goes along as a file as soon as it's there.
  later: (f: Promise<string | null>) => void
  /// Sends something else than what is in the box.
  tell: (text: string) => void
}

// ---------- the list itself

export type Line = { key: string; icon?: IconName; /** Instead of `icon`. */ lead?: ReactNode; tint?: string; body: ReactNode; r?: ReactNode; title?: string; /** Said when the list opens. The row itself is named by what it shows, also when the window is narrow (a11y.mjs). */ says: string; take: () => void; tab?: () => void }

/// `up`: this list came out of another one, and its first line and Esc go back there.
export function List({ lines, label, keys, shut, host, children, waits, up }: { lines: Line[]; label: string; keys: Keys; shut: () => void; host: Host; children?: ReactNode; /** Enter comes as soon as the answer is there. */ waits?: boolean; up?: () => void }) {
  const box = useRef<HTMLDivElement>(null), list = useRef<HTMLDivElement>(null), [at, setAt] = useState(0), taking = useRef(false), [side, setSide] = useState({ below: !!host.down, max: 440, more: false })
  const first = lines[0]?.key, now = Math.min(at, Math.max(0, lines.length - 1)), id = `pmt-${lines[now]?.key ?? ''}`
  useLayer(up ?? shut, true, true); useUi()
  // Another answer begins at its best line again.
  const was = useRef(first); if (was.current !== first) { was.current = first; const start = up && lines.length > 1 ? 1 : 0; if (at !== start) setAt(start) }
  // On the side with room, and never over the edge of the window.
  useLayoutEffect(() => {
    const el = box.current!, l = list.current!, r = (el.offsetParent ?? el).getBoundingClientRect(), e = host.el.current!, up = r.top - Math.max(0, el.closest('.start-in')?.getBoundingClientRect().top ?? 0) - 16, down = innerHeight - r.bottom - 16
    // In the large box it lies over your text, on the side where you aren't writing.
    const low = e.value.slice(0, e.selectionStart).split('\n').length * parseFloat(getComputedStyle(e).lineHeight) - e.scrollTop > e.clientHeight / 2
    const below = host.big ? low : host.down ? down > 200 || down > up : up < 160 && down > up
    const max = Math.round(Math.max(84, Math.min(440, host.big ? e.clientHeight / 2 : below ? down : up))), more = l.scrollHeight - l.scrollTop - l.clientHeight > 4
    if (below !== side.below || max !== side.max || more !== side.more) setSide({ below, max, more })
  })
  useLayoutEffect(() => { list.current!.querySelector('.on')?.scrollIntoView({ block: 'nearest' }) }, [now, first])
  // The cursor is in the box, so the box says which line is chosen.
  useLayoutEffect(() => {
    const e = host.el.current!
    for (const [k, v] of [['aria-controls', 'pmt'], ['aria-autocomplete', 'list'], ['aria-haspopup', 'listbox'], ['aria-activedescendant', lines.length ? id : '']]) if (v) e.setAttribute(k, v); else e.removeAttribute(k)
    return () => { for (const k of ['aria-controls', 'aria-autocomplete', 'aria-haspopup', 'aria-activedescendant']) e.removeAttribute(k) }
  }, [id, lines.length])
  useEffect(() => { if (waits) return; const t = setTimeout(() => speak(lines.length ? `${count(lines.length, 'result')}. ${lines[0].says}` : 'Nothing found'), 500); return () => clearTimeout(t) }, [first, lines.length, waits])
  useLayoutEffect(() => { if (taking.current && !waits) { taking.current = false; lines[0]?.take() } })
  useLayoutEffect(() => {
    keys.current = (e) => {
      if (e.ctrlKey || e.altKey || e.shiftKey) return false
      const n = lines.length, by = ({ ArrowUp: -1, ArrowDown: 1, PageUp: -8, PageDown: 8 } as Record<string, number>)[e.key]
      if (by) {
        if (!n) return false
        e.preventDefault(); setAt(Math.abs(by) > 1 ? Math.min(n - 1, Math.max(0, now + by)) : (now + by + n) % n); return true
      }
      if (e.key !== 'Enter' && e.key !== 'Tab') return false
      if (waits) { e.preventDefault(); taking.current = true; return true }
      const l = lines[now]; if (!l) return false
      // Enter that is still down since it opened this list chooses nothing in it.
      if (up && e.repeat) { e.preventDefault(); return true }
      e.preventDefault(); if (e.key === 'Tab' && l.tab) l.tab(); else l.take()
      return true
    }
    return () => { keys.current = null }
  })
  useEffect(() => {
    const out = (e: PointerEvent) => { const t = e.target as Element; if (!box.current!.contains(t) && t !== host.el.current && !t.closest?.('[data-plus]')) shut() }
    document.addEventListener('pointerdown', out, true); return () => document.removeEventListener('pointerdown', out, true)
  })
  return (
    <div ref={box} className={cx('pmt', side.below && 'below', host.big && 'in')} style={{ maxHeight: side.max }} onPointerDown={(e) => e.stopPropagation()} onMouseDown={(e) => e.preventDefault()}>
      <div ref={list} id="pmt" role="listbox" aria-label={label} className={cx('pmt-l', side.more && 'pmt-more')} onScroll={(e) => { const l = e.currentTarget, more = l.scrollHeight - l.scrollTop - l.clientHeight > 4; if (more !== side.more) setSide({ ...side, more }) }}>
        {lines.map((l, i) => <button key={l.key} id={`pmt-${l.key}`} type="button" role="option" aria-selected={i === now} tabIndex={-1} title={l.title} className={cx('pmt-i', i === now && 'on')} onPointerMove={() => { if (i !== now) setAt(i) }} onClick={l.take}>
          {l.lead ?? <Icon n={l.icon!} z={16} className={l.tint} />}{l.body}{l.r && <>{' '}<span className="pmt-r">{l.r}</span></>}</button>)}
        {children}
      </div>
    </div>
  )
}
/// The letters you typed stand out. `at` are places in the whole text, `from` is where this part begins in it.
function marked(text: string, at: Set<number>, from = 0): ReactNode[] {
  const out: ReactNode[] = []
  for (let i = 0; i < text.length;) {
    const on = at.has(from + i); let j = i + 1
    // Half a sign is never cut off.
    while (j < text.length && (at.has(from + j) === on || /[\uDC00-\uDFFF]/.test(text[j]))) j++
    const t = shownName(text.slice(i, j)); out.push(on ? <mark key={i}>{t}</mark> : t); i = j
  }
  return out
}
/// A name for the page itself, without signs that mean something there.
const keyed = (s: string) => s.replace(/[^\w-]/g, (c) => `.${c.charCodeAt(0).toString(36)}`)

// ---------- @

/// What you pointed at before in this project, the last first.
const recent = (project: Id | null) => keep.get<string[]>('named:' + project, [])
const note = (project: Id | null, path: string) => keep.set('named:' + project, [path, ...recent(project).filter((p) => p !== path)].slice(0, 30))
const asked = new Map<Id, string[]>()
/// The window hears what changes while it's open. What a task changed before that, it has to ask once.
const changes = async (task: Id | null) => {
  if (!task || pushed.has(task) || asked.has(task)) return
  await ask({ cmd: 'task.files', args: { task, from: null } }).then((a) => { if (a.is === 'files') asked.set(task, a.files.map((f) => f.path)) }, () => {})
}
/// What comes first: what changed in this task, what you pointed at last, and what the agent had open. The engine adds what was
/// written last in the folder, also what isn't committed yet.
function near(host: Host): { first: string[]; changed: Set<string> } {
  const t = host.task ? world.tasks.get(host.task) : undefined, changed = (t && (pushed.get(t.id)?.files.map((f) => f.path) ?? asked.get(t.id))) ?? [], read: string[] = [], was = recent(host.project)
  if (t) for (const e of chatOf(t).events.slice(-400).reverse()) if (e.type === 'step.started' && e.data.step.file) read.push(e.data.step.file.replace(/\\/g, '/').replace(/^\.\//, ''))
  return { first: [...new Set([...changed.slice(0, 12), ...was, ...read, ...changed])].slice(0, 50), changed: new Set(changed) }
}
const find = (project: Id, task: Id | null, text: string, first: string[], limit: number) => ask({ cmd: 'files.find', args: { project, task, text, first, limit } })
/// Reads the names before you need them, as soon as you begin to write.
export const warm = (project: Id, task: Id | null) => { void find(project, task, '', [], 0).catch(() => {}); void changes(task) }

export type Part = { at: Typed; host: Host; keys: Keys; shut: () => void }
function Files({ at, host, keys, shut }: Part) {
  const [got, setGot] = useState<{ q: string; hits: Hit[]; changed: Set<string> } | null>(null), [bad, setBad] = useState<string | null>(null), [slow, setSlow] = useState(false), n = useRef(0)
  // A slow answer about the changes never holds up the list: the next letter has them.
  const ready = useRef<Promise<unknown> | null>(null)
  useEffect(() => {
    const mine = ++n.current, late = setTimeout(() => setSlow(true), 300); let again = 0
    const look = (tries: number) => void (ready.current ??= Promise.race([changes(host.task), new Promise((r) => setTimeout(r, 250))])).then(() => { const known = near(host); return find(host.project ?? '', host.task, at.q, known.first, 60).then((r) => ({ r, known })) }).then(({ r, known }) => {
      if (mine !== n.current || r.is !== 'found') return
      clearTimeout(late); setSlow(false); setBad(null); setGot({ q: at.q, hits: r.hits, changed: known.changed })
      // The names were a moment old. What is new is there in a moment.
      if (!r.fresh && tries) again = window.setTimeout(() => look(tries - 1), 250)
    }, (p: Problem) => { if (mine === n.current) { clearTimeout(late); setSlow(false); setBad(p.text) } })
    look(3)
    return () => { n.current++; clearTimeout(late); clearTimeout(again) }
  }, [at.q])
  const end = host.el.current?.selectionStart ?? 0, rest = host.text.slice(end), close = at.quoted && rest[0] === '"' ? 1 : 0
  const lines = (got?.hits ?? []).map((h): Line => {
    const folder = h.files !== null, whole = folder ? h.path.slice(0, -1) : h.path, d = dir(whole), name = base(whole) + (folder ? '/' : ''), marks = new Set(h.at)
    const why = folder ? '' : got!.changed.has(h.path) ? 'Changed in this task' : ''
    return {
      key: keyed(h.path), icon: fileIcon(h.path), lead: folder ? <Pic n="folder" z={18} /> : undefined, tint: /test|spec/.test(h.path) ? 'grn' : undefined, title: shownName(h.path), r: folder ? count(h.files!, 'file') : undefined,
      says: `${shownName(h.path)}${folder ? `, folder, ${count(h.files!, 'file')}` : why && `, ${why}`}`,
      body: <><span className="pmt-p">{d && <span>{marked(d, marks)}</span>}<bdi>{marked(name, marks, d.length)}</bdi></span>{why && <>{' '}<small title={why}>{why}</small></>}</>,
      take: () => { note(host.project, h.path); host.swap(at.from, end + close, mention(h.path) + (/^\s/.test(rest.slice(close)) ? '' : ' ')) },
      // A folder opens, and the list goes on in it.
      tab: folder ? () => host.swap(at.from, end, plain(h.path) ? '@' + h.path : `@"${inside(h.path)}`) : undefined,
    }
  })
  const waits = got?.q !== at.q && !bad
  // Without a folder: what this chat made, what you gave it before, and the ways to give it more.
  if (!host.project) {
    if (waits && !slow) return <Quiet keys={keys} shut={shut} />
    const all = [...lines, ...given(at, host, end + close)]
    return all.length ? <List lines={all} label="Files of this chat" keys={keys} shut={shut} host={host} waits={waits} /> : null
  }
  if (!got && !bad && !slow) return <Quiet keys={keys} shut={shut} />
  return <List lines={bad ? [] : lines} label="Files and folders" keys={keys} shut={shut} host={host} waits={waits}>
    {bad ? <p className="pmt-n" role="alert">{bad}</p> : !got ? <p className="pmt-n">Reading the names of the files…</p> : !lines.length && !waits && <p className="pmt-n">{at.q.trim() ? `No file or folder with “${shownName(at.q)}”` : 'There are no files in this project yet'}</p>}
  </List>
}
/// Files that went along before go along once more. They are outside the folder, so a name alone isn't enough.
function given(at: Typed, host: Host, end: number): Line[] {
  const t = host.task ? world.tasks.get(host.task) : undefined, q = fold(at.q.trim()), was = new Set<string>()
  if (t) for (const e of chatOf(t).events) if (e.type === 'message.user') for (const f of e.data.files) was.add(f)
  const then = (f: () => void) => () => { host.swap(at.from, end, ''); f() }
  const one = (key: string, icon: IconName, t: string, s: string, take: () => void): Line => ({ key, icon, says: `${t}, ${s}`, body: <><b title={t}>{t}</b>{' '}<small title={s}>{s}</small></>, take })
  const line = (c: { t: string; also: string }) => !q || `${c.t} ${c.also}`.toLowerCase().split(' ').some((w) => w.startsWith(q))
  return [
    ...[...was].reverse().filter((f) => !host.files.includes(f)).map((f) => ({ f, n: fileName(f) })).filter((x) => !q || fold(x.n).includes(q)).slice(0, 30).map((x) => one('gave.' + keyed(x.f), fileIcon(x.f), x.n, 'You added this before', then(() => host.add([x.f])))),
    ...(line({ t: 'photos', also: 'files' }) ? [{ ...one('pick', 'paperclip', 'Photos and files', 'From this computer', then(host.pick)), lead: <Pic n="photo" z={18} /> }] : []),
    ...(line({ t: 'choose', also: 'folder' }) ? [{ ...one('folder', 'folder', 'Choose a folder', 'To work on files you have', then(() => chooseFolder(t))), lead: <Pic n="folder" z={18} /> }] : []),
  ]
}
/// The menu that is there for it, with the folders you used before. In a narrow window it isn't, and then Windows asks.
function chooseFolder(t?: Task) { const b = [...document.querySelectorAll<HTMLElement>('[data-folder]')].find((b) => b.offsetParent); if (b) setTimeout(() => b.click()); else if (t && !t.spot) giveAny(t) }
/// Nothing to see in the first moment. A quick Enter then never sends half a name.
export function Quiet({ keys, shut }: Pick<Part, 'keys' | 'shut'>) {
  useLayer(shut, true, true)
  useLayoutEffect(() => { keys.current = (e) => { if ((e.key !== 'Enter' && e.key !== 'Tab') || e.shiftKey || e.ctrlKey || e.altKey) return false; e.preventDefault(); return true }; return () => { keys.current = null } })
  return null
}

// ---------- prompts of your own

type Saved = { id: string; name: string; text: string }
const prompts = () => keep.get<Saved[]>('prompts', [])
const putPrompts = (l: Saved[]) => { if (!keep.set('prompts', l.length ? l : null)) say('There is no room left to keep this', { bad: true }) }
const nameOf = (text: string) => { const l = text.trim().split('\n')[0].trim(); return l.length > 48 ? l.slice(0, 47).trimEnd() + '…' : l }
const fresh = (text = ''): Saved => ({ id: crypto.randomUUID(), name: nameOf(text), text: text.trim() })

/// Every prompt you keep, to change or throw away. What you type is kept at once.
export function SavedPrompts({ close }: { close: () => void }) {
  const [list, setList] = useState(prompts), end = useRef<HTMLDivElement>(null), open = useRef(true)
  useEffect(() => { open.current = true; return () => { open.current = false } }, [])
  const put = (l: Saved[]) => { if (open.current) setList(l); putPrompts(l) }
  const shut = () => { putPrompts(prompts().filter((x) => x.name.trim() || x.text.trim()).map((x) => ({ ...x, name: x.name.trim() || nameOf(x.text) }))); close() }
  return <Dialog close={shut} label="Your prompts" className="saved">
    <h2>Your prompts</h2><p>Type / and the name to put one in your message. They stay on this computer.</p>
    <div className="saved-l" ref={end}>
      {list.map((s, i) => <div key={s.id}><header><input value={s.name} aria-label="Name" placeholder="Name" maxLength={80} onChange={(e) => put(list.map((x) => (x === s ? { ...x, name: e.target.value } : x)))} />
        <B k="gho" h={26} icon="trash" lab={`Delete ${s.name || 'this prompt'}`} onClick={() => { put(list.filter((x) => x !== s)); say('Prompt deleted', { undo: () => { const l = [...prompts()]; l.splice(i, 0, s); put(l) } }) }} /></header>
        <textarea value={s.text} aria-label={`Text of ${s.name || 'this prompt'}`} placeholder="What it should say" rows={1} dir="auto" onChange={(e) => put(list.map((x) => (x === s ? { ...x, text: e.target.value } : x)))} /></div>)}
      {!list.length && <p className="none">You have none yet. Write a message you use often, then choose “Keep this as a prompt”. Or make one here.</p>}
    </div>
    <div className="acts"><B icon="plus" onClick={() => { put([...list, fresh()]); setTimeout(() => { const all = end.current?.querySelectorAll('input'); all?.[all.length - 1]?.focus() }) }}>New prompt</B><B k="pri" onClick={shut}>Done</B></div>
  </Dialog>
}

// ---------- / and the plus

type Cmd = { id: string; t: string; s: string; icon: Picture; /** Other words people type for it. */ also?: string; r?: ReactNode; /** It can't work here: it only says why. */ no?: boolean; do: () => void }
const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()
/// How well it fits what was typed, and which letters of the name that is. Null: not at all.
function fits(c: Cmd, q: string): { score: number; at: number[] } | null {
  if (!q) return { score: 0, at: [] }
  // When taking away accents changed the length, the places would be wrong, so then nothing is marked.
  // The slash of an agent's command isn't typed again behind the `/`.
  const lead = c.t.startsWith('/') ? 1 : 0, t = fold(c.t.slice(lead)), i = t.indexOf(q), w = t.split(/[^\p{L}\p{N}]+/u), starts = i === 0 || (i > 0 && !/[\p{L}\p{N}]/u.test(t[i - 1])), at = t.length === c.t.length - lead && i >= 0 ? [...q].map((_, n) => lead + i + n) : []
  if (i === 0) return { score: 100, at }
  if (starts) return { score: 80, at }
  if (q.length > 1 && w.length > 1 && w.map((x) => x[0]).join('').startsWith(q)) return { score: 70, at: [] }
  if (c.also?.split(' ').some((x) => x.startsWith(q))) return { score: 60, at: [] }
  if (i > 0 && q.length > 1) return { score: 40, at }
  return q.length > 2 && !q.includes(' ') && fold(c.s).split(/[^\p{L}\p{N}]+/u).some((x) => x.startsWith(q)) ? { score: 10, at: [] } : null
}

function commands(at: Typed, host: Host): Cmd[] {
  const { value: v } = host, end = endOf(at), t = host.task ? world.tasks.get(host.task) : undefined
  const before = host.text.slice(0, at.from), rest = (before + host.text.slice(end)).trim(), own = prompts()
  /// In the place of what you typed, with room around it.
  const put = (s: string) => host.swap(at.from, end, (before && !/\s$/.test(before) ? ' ' : '') + s)
  const then = (f: () => void) => () => { host.swap(at.from, end, ''); f() }
  const c = host.context, full = c ? Math.min(100, Math.round((c.used / Math.max(1, c.max)) * 100)) : 0, m = modelOf(v.agent, v.model)
  const planned = v.setting === 'plan_first', back = keep.get('before-plan', 'ask_me') as Choice['setting']
  const some = (on: unknown, x: () => Cmd) => (on ? [x()] : [])
  return [
    { id: 'files', t: 'Photos and files', s: 'From this computer', icon: 'photo', also: 'attach upload image picture add', r: keyOf('attach'), do: then(host.pick) },
    ...some(host.project, () => ({ id: 'project', t: 'Project files', s: 'Point at a file or a folder', icon: 'folder', also: 'at mention code add-dir', r: '@', do: () => put('@') })),
    ...some(!host.project, () => ({ id: 'chat-files', t: t ? 'Files of this chat' : 'Choose a folder', s: t ? 'What it made and what you added' : 'To work on files you have', icon: 'folder', also: 'project code at folder', r: t ? '@' : undefined, do: t ? () => put('@') : then(() => chooseFolder()) })),
    { id: 'plan', t: 'Plan first', s: planned ? `It’s on. Press to go back to ${settingName[back]}` : 'See the plan before anything changes', icon: 'plan', also: 'think before', r: planned ? <Icon n="check" z={15} label="On" /> : undefined, do: then(() => { if (!planned) keep.set('before-plan', v.setting); host.set({ setting: planned ? back : 'plan_first' }) }) },
    { id: 'model', t: m && m.efforts.length > 1 ? 'Model and effort' : 'Model', s: modelLabel(v.agent, v.model, v.effort) || 'Which one does the work', icon: 'memory', also: 'effort fast reasoning thinking switch', do: then(() => host.open('model')) },
    { id: 'mode', t: 'What it may do', s: settingName[v.setting], icon: 'shield', also: 'permissions approvals setting always allow full access mode auto', r: keyOf('mode'), do: then(() => host.open('mode')) },
    ...some(t || host.newTask, () => ({ id: 'hold', t: 'Send later', s: host.hold ? holdLabel(host.hold) : host.newTask ? 'Choose a time to review this task' : 'At a time, or when your limit starts again', icon: 'clock', also: 'hold until wait schedule time limit', do: then(() => host.open('hold')) })),
    // Codex has no way to ask for this. It does it by itself when its memory is full.
    ...some(t && c && (v.agent === 'claude' || v.agent === 'codex'), () => ({ id: 'compact', t: 'Compact', s: 'Sum up older messages, to make room', icon: 'fold', also: 'summarize shrink memory room', r: `${full}% full`, do: then(() => host.tell('/compact')) })),
    ...some(t && c, () => ({ id: 'memory', t: 'Memory of this chat', s: `${full}% used`, icon: 'db', also: 'context tokens status', do: then(() => host.open('memory')) })),
    ...some(t && t.lines.files > 0, () => ({ id: 'review', t: 'Read the changes', s: count(t!.lines.files, 'changed file'), icon: 'eye', also: 'diff review', do: then(() => go({ at: 'review', task: t!.id })) })),
    ...some(t, () => ({ id: 'new', t: 'New task', s: 'With an empty chat', icon: 'plus', also: 'clear new reset chat', r: keyOf('new'), do: then(() => go({ at: 'new', project: t!.project })) })),
    ...own.filter((s) => s.text.trim()).map((s): Cmd => ({ id: 'own ' + s.id, t: s.name.trim() || nameOf(s.text), s: shownName(s.text.replace(/\s+/g, ' ').trim().slice(0, 160)), icon: 'chat', do: () => put(s.text) })),
    ...some(rest && !own.some((s) => s.text.trim() === rest), () => ({ id: 'save', t: 'Keep this as a prompt', s: 'To use it again with /', icon: 'note', also: 'save', do: then(() => { const s = fresh(rest); putPrompts([...prompts(), s]); say(`Kept as “${s.name}”`, { undo: () => putPrompts(prompts().filter((x) => x.id !== s.id)) }) }) })),
    { id: 'prompts', t: 'Your prompts', s: own.length ? 'Change or add one' : 'Text you use often, behind a name', icon: 'edit', also: 'saved custom templates snippets', do: then(() => host.open('saved')) },
    // A skill goes along with your message, in words. So the agent opens it the normal way, and asks what it would ask.
    ...known(host).filter((s) => !s.name.startsWith('/')).map((s): Cmd => ({ id: 'skill ' + s.name, t: shownName(s.name), s: about(s.about) || `A skill of ${agentName(v.agent)}`, icon: 'bolt', also: 'skill', do: () => put(`Use the skill “${inside(s.name)}”. `) })),
    // A command of the agent itself stands at the start of the message, where the agent looks for it.
    ...agentCommands(host).map((s): Cmd => {
      const note = noteOf(v.agent, s.name.slice(1))
      return { id: 'cmd ' + s.name, t: shownName(s.name), s: note ?? (about(s.about) || `A command of ${agentName(v.agent)}`), icon: 'terminal', no: !!note, do: note ? then(() => say(note)) : () => { if (before.trim()) { host.swap(at.from, end, ''); host.swap(0, 0, s.name + ' ') } else put(s.name + ' ') } }
    }),
  ]
}

const about = (s: string) => shownName(s.replace(/\s+/g, ' ').trim().slice(0, 200))
/// What the agent said it knows in this project: skills by name, its own commands as `/name`. Where it never ran yet, what it
/// knows in every other project. With only one of those nobody can tell which skills are that project's own, so only commands.
const known = (host: Host) => {
  const l = skills.filter((x) => x.agent === host.value.agent), here = l.find((x) => x.project === host.project)
  return here ? here.skills : (l[0]?.skills ?? []).filter((s) => (l[1] ? l.every((x) => x.skills.some((y) => y.name === s.name)) : s.name.startsWith('/')))
}
/// The agent's commands that Savrion does itself are left out: its own item does the same, and stands where you know it.
const OWN = new Set(['compact', 'model', 'effort', 'fast', 'clear', 'new', 'reset', 'context', 'permissions', 'approvals', 'plan', 'diff', 'mention', 'status',
  // What `does` has. Not `schedule`: Claude's own starts work in the cloud, which an automation doesn't.
  'rename', 'fork', 'branch', 'btw', 'side', 'copy', 'agents', 'tasks', 'resume', 'continue', 'mcp', 'plugins', 'plugin', 'skills', 'usage', 'cost', 'stats', 'config', 'settings', 'theme', 'keybindings', 'import', 'login', 'logout', 'feedback', 'bug'])
const agentCommands = (host: Host) => known(host).filter((s) => s.name.startsWith('/') && !OWN.has(s.name.slice(1).toLowerCase()))
const PROGRAMS = 'A program that goes on after the answer is above the message box, with Stop', BEGUN = 'This works in a chat that has an answer'
/// What Savrion does itself, by the names that Claude Code and Codex have for it. Only there once you type such a name at the
/// start of the message, so the list stays short. With words behind it, only a new name for the chat is taken: with any other
/// words it is a message, and "/delete the old files" must never delete the chat.
type Does = Cmd & { names: string[] }
/// These change the chat itself. A command of your own with the same name goes before them.
const YOURS = new Set(['archive', 'delete', 'pin'])
function does(t: Task | undefined, words: string): Does[] {
  const page = (names: string, page: SetPage, t: string, s: string, icon: Picture): Does => ({ id: 'does ' + page, names: names.split(' '), t, s, icon, do: () => go({ at: 'settings', page }) })
  const answer = t && lastAnswer(t), stops = t && stoppable(t)
  const all: Does[] = [
    ...(t && !t.deleted ? [
      { id: 'does rename', names: ['rename'], t: 'Rename', s: words ? `To “${short(shownName(words))}”` : 'Give this chat another name', icon: 'edit' as const, do: () => { if (words) void tell({ cmd: 'task.set', args: { task: t.id, title: words, setting: null, model: null, effort: null } }); else rename(t) } },
      ...(t.put.archived ? [] : [{ id: 'does archive', names: ['archive'], t: stops ? 'Stop and archive' : 'Archive', s: 'Its chat and code stay', icon: 'folder' as const, do: () => void archive([t]) }]),
      { id: 'does delete', names: ['delete'], t: deleteWord([t]), s: 'Delete this chat', icon: 'note' as const, do: () => remove([t]) },
      ...(t.seq > 0 && t.state !== 'merging' ? [{ id: 'does fork', names: ['fork', 'branch'], t: 'Continue in a new chat', s: 'This one stays as it is', icon: 'chat' as const, do: () => void branch(t, null) }] : []),
      ...(canAside(t) && t.state !== 'merging' ? [{ id: 'does aside', names: ['btw', 'side'], t: 'Ask on the side', s: words ? `“${short(words)}”` : 'The chat goes on and doesn’t hear of it', icon: 'chat' as const, do: () => aside(t, words) }] : []),
      ...(answer ? [{ id: 'does copy', names: ['copy'], t: 'Copy the last answer', s: 'To paste it somewhere else', icon: 'note' as const, do: () => copy(answer) }] : []),
      ...(t.seq > 0 ? [{ id: 'does export', names: ['export'], t: 'Save the chat as a file', s: 'To read or share it anywhere', icon: 'note' as const, do: () => void import('./savechat').then((m) => m.saveChat(t)) }] : []),
      { id: 'does pin', names: ['pin'], t: allPinned([t]) ? 'Unpin' : 'Pin', s: allPinned([t]) ? 'Not on top anymore' : 'Keep this chat on top', icon: 'plus' as const, do: () => void pin([t]) },
      ...(canAsk(t) ? [{ id: 'does look', names: ['review', 'opinion'], t: 'Get a second opinion', s: 'An agent looks for mistakes in the changes', icon: 'memory' as const, do: () => askLook(t) }] : []),
      { id: 'does subs', names: ['agents', 'subagents', 'tasks'], t: 'Subagents', s: 'What works along in this chat', icon: 'memory' as const, do: () => { go({ at: 'chat', task: t.id }); showSubs(t.id) } },
    ] : []),
    { id: 'does find', names: ['resume', 'continue'], t: 'Find another chat', s: 'Search in all your chats', icon: 'eye', do: openSearch },
    { id: 'does autos', names: ['schedule', 'routines'], t: 'Automations', s: 'Tasks that start by themselves', icon: 'clock', do: () => go({ at: 'autos' }) },
    { id: 'does plugins', names: ['mcp', 'plugins', 'plugin', 'skills', 'apps'], t: 'Plugins', s: 'Skills and tools for your agents', icon: 'bolt', do: () => go({ at: 'plugins' }) },
    page('usage cost stats', 'usage', 'Usage', 'What is left of your limits', 'db'),
    page('config settings', 'general', 'Settings', 'How Savrion works', 'memory'),
    page('theme', 'look', 'Appearance', 'Colours and text size', 'photo'),
    page('keymap keybindings', 'keys', 'Shortcuts', 'See and change them', 'edit'),
    page('import', 'old', 'Bring chats over', 'From Claude Code and Codex', 'folder'),
    page('login logout', 'agents', 'Agents and models', 'Sign in or out', 'shield'),
    ...(repo ? [{ id: 'does feedback', names: ['feedback', 'bug'], t: 'Send feedback', s: 'About Savrion', icon: 'chat' as const, do: openFeedback }] : []),
  ]
  return words ? all.filter((d) => d.names[0] === 'rename' || d.names[0] === 'btw') : all
}
/// The same text as Copy under the last answer.
function lastAnswer(t: Task) {
  const l = chatOf(t).rows.list, i = l.findLastIndex((x) => x.k === 'foot'), from = l.findLastIndex((x, n) => n < i && (x.k === 'me' || x.k === 'foot'))
  return l.slice(from + 1, Math.max(0, i)).flatMap((x) => (x.k === 'say' ? [x.text] : [])).join('\n\n')
}
/// Codex's commands that only its own apps have. Through the app-server they would reach the model as plain words.
const CODEX_ONLY = new Set('presets daybreak ide vim setup-default-sandbox experimental memories hooks app voice persistent dot export raw tui daemon rc remote warnings debug-config title statusline pets quit exit personality'.split(' '))
/// Codex's commands whose work goes another way in Savrion: where to find it.
const CODEX_ELSE: Record<string, string> = {
  approve: 'Codex asks you in the chat, with Allow and Decline', init: 'Ask for it in your own words, such as: write an AGENTS.md for this project', recap: 'Ask for it in your own words, such as: sum up what we did',
  worktree: 'Choose “In its own copy” when you start a new task', cd: 'Choose the folder when you start a new task', pwd: 'The folder is next to the title of the chat', cwd: 'The folder is next to the title of the chat',
  ps: PROGRAMS, stop: PROGRAMS, clean: PROGRAMS, undo: 'Point at your message in the chat and choose “Go back to this message”',
  rename: BEGUN, archive: BEGUN, delete: BEGUN, fork: BEGUN, copy: BEGUN, agents: BEGUN, subagents: BEGUN,
}
/// One short line for a command that can't work here, instead of sending it and nothing happening.
export function noteOf(agent: string, name: string): string | null {
  const n = name.toLowerCase()
  if (n === 'goal') return agent === 'claude' ? 'Goals need Claude Code’s hooks, which Savrion turns off so that it asks you before each step' : agent === 'codex' ? 'Codex goals are off in Savrion. Say in your message when the work is done' : null
  return agent !== 'codex' ? null : Object.hasOwn(CODEX_ELSE, n) ? CODEX_ELSE[n] : CODEX_ONLY.has(n) ? `/${n} works only in Codex’s own apps` : null
}
/// The plus opens with only what you add to a message: the rest has a place of its own on the screen. A letter searches all of it, and
/// `/` opens the whole list.
const ADDS = new Set(['files', 'project', 'chat-files', 'plan', 'hold']), SAYS = /^(own |skill |cmd |save$|prompts$)/
/// What you use most moves up a little, so the list stays the one you know.
const uses = () => keep.get<Record<string, number>>('menu-uses', {})

function Commands({ at, host, keys, shut }: Part) {
  const [inside, setInside] = useState(false)
  const used = useMemo(uses, []), q = fold(at.q.trim()), [word, ...more] = q.split(/\s+/), first = at.from === 0 && !at.bare, words = more.length ? at.q.trim().replace(/^\S+\s+/, '') : ''
  // With words behind the cursor it is a message too: whoever mends a word in "/delete the old files" doesn't delete the chat.
  const last = !host.text.slice(endOf(at)).trim(), yours = new Set(agentCommands(host).map((s) => fold(s.name.slice(1))).filter((n) => YOURS.has(n)))
  const own = first && last && word.length > 1 ? does(host.task ? world.tasks.get(host.task) : undefined, words).filter((d) => d.names.some((n) => !yours.has(n) && (words ? n === word : n.startsWith(word)))) : []
  const exact = own.some((d) => d.names.includes(word)), says = first && !exact && !yours.has(word) ? noteOf(host.value.agent, word) : null, note = says === BEGUN && (words || !last) ? null : says
  // Behind the name of an agent's command come its words, and Enter sends them.
  if (!note && !exact && /\s/.test(at.q.trimStart()) && agentCommands(host).some((s) => fold(s.name.slice(1)) === word)) return null
  const all: Cmd[] = note ? [{ id: 'note', t: `/${word}`, s: note, icon: 'terminal', do: () => { host.swap(0, endOf(at), ''); say(note) } }] : commands(at, host)
  // The whole name of something, as you know it from the agent, goes before what only looks like it.
  const fit = (c: Cmd) => (note ? fits(c, word) : c.t.startsWith('/') && fold(c.t.slice(1)) === q ? { score: 110, at: fits(c, q)?.at ?? [] } : fits(c, q))
  const found = [
    ...own.map((d, i) => ({ c: { ...d, do: () => { host.swap(0, endOf(at), ''); d.do() } }, f: { score: d.names.includes(word) ? 120 : 90, at: [] as number[] }, i })),
    ...all.map((c, i) => ({ c, f: fit(c), i: i - Math.min(6, Math.log2(1 + (used[c.id] ?? 0)) * 1.5) })),
  ].filter((x) => x.f).sort((a, b) => b.f!.score - a.f!.score || a.i - b.i)
  // Nothing fits, so it isn't a command: Enter sends it like any other message.
  if (!found.length) return null
  const line = (c: Cmd, marks: number[] = []): Line => ({
    key: keyed(c.id), lead: <Pic n={c.icon} z={18} />, title: c.s.length > 60 ? c.s : undefined, says: `${c.t}, ${c.s}`, r: c.r,
    body: <><b title={c.t}>{marked(c.t, new Set(marks))}</b>{' '}<small title={c.s} className={/^(does |note$)/.test(c.id) ? 'why' : undefined}>{c.s}</small></>,
    take: () => { keep.set('menu-uses', { ...uses(), [c.id]: (uses()[c.id] ?? 0) + 1 }); c.do() },
  })
  if (at.bare && !q) {
    const says = all.filter((c) => SAYS.test(c.id) && !c.no), knows = says.some((c) => /^(skill|cmd) /.test(c.id)), name = knows ? 'Prompts and skills' : 'Your prompts', many = knows || says.some((c) => c.id.startsWith('own '))
    if (inside && many) return <List label={name} keys={keys} shut={shut} host={host} up={() => setInside(false)} lines={[
      { key: 'back', icon: 'arrow-left', says: `Back from ${name}`, body: <b>{name}</b>, take: () => setInside(false) },
      ...says.map((c) => line(c.id === 'prompts' ? { ...c, t: prompts().length ? 'Change your prompts' : 'Make a prompt', s: 'Text you use often, behind a name' } : c)),
    ]} />
    const adds = all.filter((c) => ADDS.has(c.id)).map((c) => line(c))
    return <List label="What you can add" keys={keys} shut={shut} host={host} lines={[...adds, ...(many ? [{
      ...line({ id: 'says', t: name, s: knows ? `Yours, and what ${agentName(host.value.agent)} knows here` : 'Text you use often, behind a name', icon: 'edit', r: <Icon n="chevron-right" z={14} />, do: () => {} }), take: () => setInside(true) }] : says.map((c) => line(c)))]} />
  }
  return <List label="What you can do" keys={keys} shut={shut} host={host} lines={found.map(({ c, f }) => line(c, f!.at))} />
}

export const PromptMenu = (p: Part) => (p.at.kind === '/' ? <Commands {...p} /> : p.at.kind === '#' ? <Numbers {...p} /> : <Files {...p} />)

// ---------- when it goes, and how full the memory is

export function HoldMenu({ host, close }: { host: Host; close: () => void }) {
  const [own, setOwn] = useState(''), morning = nextLocal('09:00'), hour = new Date(Date.now() + 3.6e6)
  const task = host.task ? world.tasks.get(host.task) : undefined, agent = task && world.agents.find((a) => a.kind === task.agent)
  const account = task?.account ? agent?.accounts?.find((x) => x.id === task.account) : agent
  const l = account && fullest(account)
  const put = (d: Date | null) => {
    if (!d) { say('The clock skips that time. Choose another time.', { bad: true }); return }
    host.setHold({ until: d.toISOString(), limit: null, t: `${host.newTask && host.value.agent !== 'fake' ? 'Review' : 'Goes'} at ${localTime(d)}` })
    close()
  }
  const items: MenuItem[] = [
    ...(l?.resets ? [{ t: `When the ${limitWord(l.name)} starts again`, r: clock(l.resets), icon: 'refresh-cw' as const, do: () => host.setHold({ until: null, limit: l.name, t: `Goes at ${clock(l.resets!)}, when the ${limitWord(l.name)} starts again` }) }] : []),
    { t: 'In an hour', r: localTime(hour), icon: 'clock', do: () => put(new Date(Date.now() + 3.6e6)) },
    ...(morning ? [{ t: morning.getDate() === new Date().getDate() ? 'This morning' : 'Tomorrow morning', r: localTime(morning), icon: 'sun' as const, do: () => put(morning) }] : []),
    ...(host.hold ? [null, { t: 'Don’t wait', icon: 'x' as const, do: () => host.setHold(null) }] : []),
  ]
  return <Menu className="pmt-hold" label="Send later" close={close} items={items} foot={<form className="pmt-at" onSubmit={(e) => { e.preventDefault(); if (own) put(nextLocal(own)) }}><label>At<TimeInput value={own} set={setOwn} /></label><B k="gho" h={26} off={!own} onClick={() => put(nextLocal(own))}>Wait</B></form>} />
}
/// Above your message: it doesn't go now.
export function Waits({ hold, clear }: { hold: Hold; clear: () => void }) {
  const passed = usePassed(hold.until == null ? undefined : Date.parse(hold.until))
  return <div className="pmt-wait" role="status"><Icon n="clock" z={14} /><span>{passed ? 'That time has passed. Choose a new time or select Don’t wait.' : holdLabel(hold)}</span><B k="gho" h={26} icon="x" lab="Don’t wait" onClick={clear} /></div>
}

const tokens = (n: number) => (n < 1000 ? `${n}` : n < 999_500 ? `${Math.round(n / 1000)}K` : `${+(n / 1e6).toFixed(1)}M`)
const parts: Record<Filled, string> = { start: 'Rules and tools', msg: 'Messages and thinking', read: 'Files it read', edit: 'Changes it made', run: 'Commands and tools' }
export function MemoryCard({ host, close }: { host: Host; close: () => void }) {
  const box = usePop(close), c = host.context!, max = Math.max(1, c.max), n = Math.min(100, Math.round((c.used / max) * 100)), who = agentName(host.value.agent), t = host.task ? world.tasks.get(host.task) : undefined
  const [at, setAt] = useState<Filled | null>(null), full = n >= 85
  // Only when the whole chat is here, or everything since it was summed up.
  const chat = t && chatOf(t), whole = chat && chat.state === 'ready' && (!chat.more || chat.events.some((e) => e.type === 'context.compacted'))
  const f = whole ? filling(chat.events, c.used) : null, more = f?.perTurn ? roughly(Math.max(0, max - c.used) / f.perTurn) : null
  const list = f && f.parts.length > 1 ? f.parts : []
  return <div ref={box} className={cx('menu end pmt-mem', full && 'full')} role="dialog" aria-label="Memory of this chat" tabIndex={-1}>
    <header><b>{100 - n}%</b><span>free</span><small>{tokens(c.used)} of {tokens(c.max)} tokens</small></header>
    <div className="pmt-bar" aria-hidden onMouseLeave={() => setAt(null)}>
      {(list.length ? list : [['msg', c.used] as [Filled, number]]).map(([k, v], i) => <i key={k} data-n={i} className={cx(at && at !== k && 'dim')} style={{ '--p': (v / max) * 100 } as React.CSSProperties} onMouseEnter={() => list.length && setAt(k)} />)}
    </div>
    {list.length > 0 && <ul>{list.map(([k, v], i) => <li key={k} className={cx(at && at !== k && 'dim')} onMouseEnter={() => setAt(k)} onMouseLeave={() => setAt(null)}><i data-n={i} /><span>{k === 'start' && f!.summed ? 'Rules, tools and summary' : parts[k]}</span><span>about {tokens(v)}</span></li>)}</ul>}
    <p>{!more || full ? null : <b>Room for about {more.toLocaleString('en')} more {more === 1 ? 'message' : 'messages'} like yours. </b>}When it’s full, {who} sums up the oldest part and goes on. Your chat and files stay as they are.</p>
    <div className="acts">{host.value.agent !== 'fake' && <B k={full ? 'pri' : undefined} icon="fold-vertical" onClick={() => { close(); host.tell('/compact') }}>{host.run ? 'Compact when it’s done' : 'Compact now'}</B>}{t && <B k="gho" onClick={() => { close(); go({ at: 'new', project: t.project }) }}>New task</B>}</div>
  </div>
}
