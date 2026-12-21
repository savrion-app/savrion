import { askedFor, called } from './plain'
import type { LeftAlone, CheckKind, Event, Question, SetupEnd, SetupWhat, Step, TodoItem } from './protocol'
import type { Mine } from './store'

/// Pictures from an agent or a tool, as whole paths among Savrion's own files. `why`: that some aren't shown.
export type Pics = { files: string[]; why: string | null }
/// What an agent did between two texts, shown as one line each inside the folded work.
export type Item =
  | { k: 'step'; id: string; step: Step; state: 'run' | 'ok' | 'fail' | 'cut' | /** It never began: you said no, or the agent gave it up. */ 'not'; from: string; ms: number; output: string; full: string | null; pics?: Pics; /** It went without a question, because you allowed this before: for this task, or for the project. */ free?: 'task' | 'project'; /** An answer taken back put this file back. */ back?: boolean
      /** One of the user's own checks: which kind, and the engine's words when it didn't end by itself. */ check?: { kind: CheckKind; ended: string | null } }
  | { k: 'note'; id: string; text: string }
  | { k: 'think'; id: string; text: string; ms: number; live: boolean }
  /** A subagent. What it does now comes from subagents.ts. */
  | { k: 'helper'; id: string; title: string; state: 'run' | 'ok' | 'fail' | 'cut' }
/// Three or more files read one after the other are one line until you open it. Gives where that run starts, or -1.
/// Every step keeps its own place among the children, so Find and the right click still know which is which.
export function readRun(list: Item[], i: number): number {
  const read = (x?: Item) => x?.k === 'step' && x.step.kind === 'read' && x.state === 'ok' && !x.output && !x.pics
  if (!read(list[i])) return -1
  let a = i, b = i
  while (read(list[a - 1])) a--
  while (read(list[b + 1])) b++
  return b - a >= 2 ? a : -1
}
/// The newest note of the agent on what it found and does next. Claude 5 sends these as thinking, right before a step, and
/// Claude Code mixes them with its real thinking. So it is the last thinking before a step, and only when it is short: a note
/// has a sentence or two. Null when the agent isn't in the middle of its work.
const NOTE = 300
export function noteOf(list: Row[]): string | null {
  const l = list.at(-1)
  if (l?.k !== 'work' || !l.run || l.own) return null
  for (let i = l.items.length - 2; i >= 0; i--) {
    const it = l.items[i], next = l.items[i + 1]
    if (it.k !== 'think' || (next.k !== 'step' && next.k !== 'helper')) continue
    const t = it.text.replace(/\*\*/g, '').replace(/\s+/g, ' ').trim()
    if (t && t.length <= NOTE) return t
  }
  return null
}
export type Work = { k: 'work'; key: string; items: Item[]; run: boolean; from: string; ms: number; end: 'done' | 'stopped' | 'failed'; /** The user's own checks, run outside a turn. */ own?: boolean }
/// What gets the copy of a task ready, step by step. `code` is the copy itself.
export type ReadyItem = { id: string; what: SetupWhat; title: string; state: 'run' | SetupEnd; from: string; ms: number; note: string | null; output: string; full: string | null }
export type Ready = { k: 'ready'; key: string; items: ReadyItem[]; at: string }
export type Row =
  | Ready
  | { k: 'me'; key: string; id: string; text: string; files: string[]; at: string; commit: string | null; /** It couldn't be sent: it stands here until it is. */ unsent?: Mine }
  | Work
  | { k: 'say'; key: string; text: string; live: boolean }
  | { k: 'line'; key: string; /** A part that can come back: the id in `task.kept`. */ kept?: string; /** The chat that this one came from. */ from?: string; icon: 'place' | 'commit' | 'yes' | 'no' | 'fold' | 'set' | 'merge' | 'undo' | 'fail' | 'what' | 'note'; soft: string; text: string; at: string; raw?: string; /** What an Undo left or a move didn't bring, opened under the line. */ left?: LeftAlone[]; /** An Undo of files, which can be taken back, and the moment of the Undo before it. */ undone?: boolean; after?: string; /** What was moved away before a command deleted it. */ away?: string[]; /** The question it answers, and what you chose. */ q?: string; chose?: string; /** The agent decided it, because you weren’t there. */ alone?: boolean; /** Words about a plan: `code` in them is shown as code. */ code?: boolean }
  | { k: 'plan'; key: string; title: string; text: string }
  /** In an answer. */ | { k: 'pics'; key: string } & Pics
  | { k: 'foot'; key: string; at: string; ms: number; commit: string | null; files: number }

const since = (a: string, b: string) => Math.max(0, Date.parse(b) - Date.parse(a))
const LIVE_OUTPUT = 12_000

/// Savrion itself asked if it may get the copy ready.
const askedReady = (q?: Question) => !!q && !q.parts[0]?.free && q.parts[0].answers.some((a) => a.id === 'skip') && q.parts[0].answers.some((a) => a.id === 'once')

/// Turns saved events and text that is still being written into the rows of a chat.
/// A row that changes becomes a new object, so only that row is drawn again.
export class Rows {
  list: Row[] = []
  /// The agent's own list of what it does, and that it can't reach its company right now.
  todo: TodoItem[] = []
  /// Why the last turn stopped, in the engine's words. Null when you pressed Stop.
  stopped: string | null = null
  wait: { attempt: number; next: string | null } | null = null
  /// It sums up the older messages now, which can take minutes.
  sums = false
  private turnFrom = ''
  private segFrom = ''
  private segAt = 0 // rows from here on belong to the piece of work that is busy now
  private commit: string | null = null
  private turnCommit: string | null = null
  private asked = new Map<string, Question>()
  /// Steps that went without a question, because of something you allowed before.
  private free = new Map<string, 'task' | 'project'>()
  private names: (setting: string, model: string | null, effort: string | null) => string

  /// `self`: the subagent whose own chat this is.
  private undid?: string
  /// Where the merge that waits goes. Its Undo comes before it began, so the line says so.
  private mergeTo = ''
  constructor(names: Rows['names'] = (s) => s, private self: string | null = null, private project: (id: string) => string | undefined = () => undefined) { this.names = names }
  asks(question: string) { return this.asked.has(question) }

  /// The work row of this piece, made when the first step arrives. Text before a step turns out to be a remark, not the answer.
  private work(at: string, key: string): number {
    let w = -1
    const notes: Item[] = []
    for (let i = this.segAt; i < this.list.length; i++) {
      const r = this.list[i]
      if (r.k === 'work') w = i
      else if (r.k === 'say') notes.push({ k: 'note', id: r.key, text: r.text })
    }
    if (w < 0) {
      this.list = this.list.filter((r, i) => i < this.segAt || r.k !== 'say')
      this.list.push({ k: 'work', key: 'w' + key, items: notes, run: true, from: this.segFrom || at, ms: 0, end: 'done' })
      return this.list.length - 1
    }
    if (notes.length) {
      const r = this.list[w] as Work
      this.list = this.list.filter((r, i) => i < this.segAt || r.k !== 'say')
      w = this.list.indexOf(r)
      this.list[w] = { ...r, items: [...r.items, ...notes] }
    }
    return w
  }
  private put(w: number, item: Item) {
    const r = this.list[w] as Work, i = r.items.findLastIndex((x) => x.id === item.id && x.k === item.k)
    this.list[w] = { ...r, run: true, items: i < 0 ? [...r.items, item] : r.items.with(i, item) }
  }
  private find<K extends Item['k']>(k: K, id: string): [number, Extract<Item, { k: K }>] | null {
    for (let w = this.list.length - 1; w >= this.segAt; w--) {
      const r = this.list[w]
      if (r.k !== 'work') continue
      const it = r.items.findLast((x) => x.k === k && x.id === id)
      if (it) return [w, it as Extract<Item, { k: K }>]
    }
    return null
  }
  /// Ends the piece of work that is busy. `ms` is only known at the end of a turn.
  private close(at: string, end: Work['end'], ms?: number) {
    for (let i = this.segAt; i < this.list.length; i++) {
      const r = this.list[i]
      if (r.k === 'say' && r.live) this.list[i] = { ...r, live: false }
      if (r.k !== 'work' || !r.run) continue
      this.list[i] = {
        ...r, run: false, end, ms: ms !== undefined && r.from === this.turnFrom ? ms : since(r.from, at),
        items: r.items.map((x) => x.k === 'step' && x.state === 'run' ? { ...x, state: 'cut' as const } : x.k === 'think' && x.live ? { ...x, live: false } : x),
      }
    }
    // A piece that ended with steps still has an answer: the last thing the agent said.
    const w = this.list.findLastIndex((r, i) => i >= this.segAt && r.k === 'work')
    if (end === 'done' && w >= 0 && !this.list.some((r, i) => i >= this.segAt && r.k === 'say')) {
      const r = this.list[w] as Work, last = r.items.findLastIndex((x) => x.k === 'note'), note = r.items[last]
      if (note?.k === 'note') { this.list[w] = { ...r, items: r.items.toSpliced(last, 1) }; this.list.splice(w + 1, 0, { k: 'say', key: note.id, text: note.text, live: false }) }
    }
    this.segAt = this.list.length
    this.segFrom = at
  }
  /// For the end of this turn.
  private behind: LeftAlone[] = []
  /// Why there was no copy, said once in a turn and not at every command.
  private unkept = ''
  private line(e: Event, icon: Extract<Row, { k: 'line' }>['icon'], soft: string, text = '', raw?: string) {
    // In the middle of work it stands under the steps, and the work stays one piece. Otherwise the first half would never fold.
    const busy = this.list.some((r, i) => i >= this.segAt && r.k === 'work' && r.run && !r.own)
    this.list.push({ k: 'line', key: 'l:' + e.seq, icon, soft, text, at: e.at, raw })
    if (!busy) this.segAt = this.list.length
  }

  add(e: Event) {
    // With a colon, so that it's never the same as the id an agent gave its answer.
    const key = ':' + e.seq
    if (e.type === 'connection.waiting') { this.wait = e.data; return }
    if (e.type === 'context.compacting') { this.sums = true; return }
    if (e.type === 'todo') { this.todo = e.data.items; return }
    if (e.type !== 'setting.changed' && e.type !== 'snapshot' && e.type !== 'chat.point') { this.wait = null; this.sums = false }
    if (this.self ? (e.type === 'helper.started' || e.type === 'helper.done') && e.data.id === this.self : false) return this.own(e)
    // What subagents do stays out of the chat. Only their questions are kept, so that your answer says what it was about.
    if (e.helper && e.helper !== this.self) { if (e.type === 'question.asked') this.asked.set(e.data.question.id, e.data.question); return }
    switch (e.type) {
      case 'snapshot': this.commit = e.data.commit; break
      case 'turn.started':
        this.todo = []; this.unkept = ''; this.turnFrom = this.segFrom = e.at; this.turnCommit = this.commit
        break
      case 'message.user': {
        this.close(e.at, 'done')
        const me: Row = { k: 'me', key: 'm' + key, id: e.data.id, text: e.data.text, files: e.data.files, at: e.at, commit: this.commit }
        // The first one is only read once the copy is ready, but that was all for this message, so it stands above it.
        const first = this.list.some((r) => r.k === 'me') ? -1 : this.list.findIndex((r) => r.k === 'ready')
        if (first < 0) this.list.push(me); else this.list.splice(first, 0, me)
        this.segAt = this.list.length; this.segFrom = e.at
        this.turnFrom ||= e.at
        break
      }
      case 'setup.started': case 'setup.done': this.ready(e); break
      // It goes back in the box, so it isn't a message anymore.
      case 'message.unsent': this.list = this.list.filter((r) => r.k !== 'me' || r.id !== e.data.id); this.segAt = Math.min(this.segAt, this.list.length); break
      case 'message.agent': {
        const i = this.list.findLastIndex((r) => r.k === 'say' && r.key === e.data.id)
        const row: Row = { k: 'say', key: e.data.id, text: e.data.text, live: false }
        if (i >= 0) this.list[i] = row
        else if (!this.find('note', e.data.id)) this.list.push(row)
        break
      }
      case 'thinking': this.put(this.work(e.at, key), { k: 'think', id: e.data.id, text: e.data.text, ms: e.data.ms, live: false }); break
      case 'step.allowed': this.free.set(e.data.step, e.data.task ? 'task' : 'project'); break
      case 'step.started':
        this.put(this.work(e.at, key), { k: 'step', id: e.data.step.id, step: e.data.step, state: 'run', from: e.at, ms: 0, output: '', full: null, free: this.free.get(e.data.step.id) })
        break
      case 'step.done': {
        const { step, ok, ms, output, full } = e.data, was = this.find('step', step.id)
        this.put(was ? was[0] : this.work(e.at, key), { k: 'step', id: step.id, step, state: ok ? 'ok' : was ? 'fail' : 'not', from: was?.[1].from ?? e.at, ms, output: output ?? '', full, free: this.free.get(step.id), pics: was?.[1].pics })
        break
      }
      // Those of a step come just before it's done.
      case 'pictures': {
        const { step, ...pics } = e.data, was = step && this.find('step', step)
        if (was) this.put(was[0], { ...was[1], pics }); else this.list.push({ k: 'pics', key: 'i' + key, ...pics })
        break
      }
      // The user's own checks: quiet steps of their own, between the turns. One run of them stays one row.
      case 'check.started': {
        let w = this.list.length - 1
        if (this.list[w]?.k !== 'work' || !(this.list[w] as Work).own || w < this.segAt) {
          this.close(e.at, 'done')
          this.list.push({ k: 'work', key: 'c' + key, items: [], run: true, from: e.at, ms: 0, end: 'done', own: true }); w = this.list.length - 1
        }
        this.put(w, { k: 'step', id: e.data.step.id, step: e.data.step, state: 'run', from: e.at, ms: 0, output: '', full: null, check: { kind: e.data.kind, ended: null } })
        break
      }
      case 'check.done': {
        const { step, ok, ms, output, full, kind, ended } = e.data, was = this.find('step', step.id)
        if (!was) break
        this.put(was[0], { k: 'step', id: step.id, step, state: ok ? 'ok' : 'fail', from: was[1].from, ms, output: output ?? '', full, check: { kind, ended } })
        const r = this.list[was[0]] as Work
        if (r.own) this.list[was[0]] = { ...r, run: false, ms: since(r.from, e.at) }
        break
      }
      case 'question.asked': {
        const q = e.data.question
        this.asked.set(q.id, q); if (askedReady(q)) break
        this.close(e.at, 'done')
        if (q.kind === 'plan') { this.list.push({ k: 'plan', key: 'p' + key, title: q.parts[0]?.title ?? 'Plan', text: q.parts[0]?.line ?? '' }); this.segAt = this.list.length }
        break
      }
      case 'question.answered': {
        const q = this.asked.get(e.data.question), { given, by } = e.data
        // What it then does stands in the chat by itself.
        if (askedReady(q) && !['skip', 'never'].includes(given[0]?.answers[0])) break
        this.close(e.at, 'done')
        if (by === 'away') {
          const what = q?.parts[0]?.title ?? '', no = given[0]?.answers[0] === 'decline', own = !given[0]?.answers.length
          this.line(e, no ? 'no' : 'set', no ? 'You were away, so this has no answer:' : own ? 'You were away, so the agent decides:' : 'You were away, so Savrion chose the safe start for this task:', what)
          if (no) this.behind.push({ path: '', why: what })
          const l = this.list.at(-1)!; if (l.k === 'line' && own) { l.q = e.data.question; l.chose = what; l.alone = true }
          break
        }
        // No to a form of a tool is no to all its parts, and one line.
        const said = (given[0]?.answers[0] === 'decline' ? given.slice(0, 1) : given).map((g, i) => g.answers.map((a) => q?.parts[i]?.answers.find((x) => x.id === a)?.label ?? a).join(', ') || g.text || '').filter(Boolean).join('. ')
        const auto = by === 'full_access' ? 'Full access' : by === 'automatic' ? 'Automatic' : by === 'rule' ? 'What you allowed before' : null, who = by === 'you' ? 'You chose' : auto ? `${auto} answered` : `${by} chose`
        this.line(e, given.some((g) => g.answers.length) ? 'yes' : 'set', given.some((g) => g.answers.length) ? who : by === 'you' ? 'You said' : `${by} said`, said + (q?.kind === 'permission' && q.step ? `: ${askedFor(q)}` : ''))
        const l = this.list.at(-1)!
        if (l.k === 'line') l.code = q?.kind === 'plan'
        if (l.k === 'line' && by === 'you') { l.q = e.data.question; if (q?.kind === 'choice') l.chose = said }
        break
      }
      // The turn goes on: the answer makes way for a line that says it was taken back.
      case 'question.reopened': {
        const at = this.list.findLastIndex((r) => r.k === 'line' && r.q === e.data.question && r.icon !== 'no'); if (at >= 0) this.list = this.list.toSpliced(at, 1)
        // The questions the Undo closed are part of it, not news of their own. Old chats have empty lists.
        const closed = new Set(e.data.closed ?? []), steps = new Set(e.data.steps ?? [])
        if (closed.size) this.list = this.list.filter((r) => !(r.k === 'line' && r.icon === 'no' && r.q && closed.has(r.q)))
        if (steps.size) this.list = this.list.map((r) => (r.k === 'work' && r.items.some((x) => x.k === 'step' && steps.has(x.id)) ? { ...r, items: r.items.map((x) => (x.k === 'step' && steps.has(x.id) ? { ...x, back: true } : x)) } : r))
        this.segAt = Math.min(this.segAt, this.list.length)
        this.line(e, 'undo', 'You took back your answer'); break
      }
      case 'question.expired': { if (askedReady(this.asked.get(e.data.question))) break; this.close(e.at, 'done'); this.line(e, 'no', 'The question closed without an answer'); const l = this.list.at(-1)!; if (l.k === 'line') l.q = e.data.question; break }
      // One that goes on later gets a line there too, and keeps its name.
      case 'helper.started': this.put(this.work(e.at, key), { k: 'helper', id: e.data.id, title: e.data.title || (this.sub(e.data.id)?.[1].title ?? ''), state: 'run' }); break
      case 'helper.info': break
      case 'helper.done': {
        // Its piece of work can be over already: some go on after the answer.
        const was = this.sub(e.data.id), r = was && (this.list[was[0]] as Work)
        if (r) this.list[was[0]] = { ...r, items: r.items.map((x) => (x === was[1] ? { ...was[1], state: e.data.ok ? 'ok' : e.data.end === 'stopped' ? 'cut' : 'fail' } : x)) }
        break
      }
      // Savrion's own words about the task, such as what its copy can't hold. Never the agent's.
      case 'note': this.line(e, 'note', '', e.data.text); break
      case 'context.compacted': this.line(e, 'fold', 'Older messages were summed up, to make room'); break
      case 'setting.changed': this.line(e, 'set', 'You switched to', this.names(e.data.setting, e.data.model, e.data.effort)); break
      // A move to another agent: a quiet line that opens to what the new agent is told, and the notes that go with it.
      case 'agent.moved': { const n = (k: string) => ({ claude: 'Claude', codex: 'Codex', opencode: 'OpenCode', fake: 'the test agent' } as Record<string, string>)[k] ?? k.replace(/^acp:/, '').replace(/-/g, ' ').replace(/^./, (x) => x.toUpperCase()); const b = e.data.account, w = (k: string, x?: { name: string }) => (x ? `${n(k)} (${x.name})` : n(k)); this.line(e, 'set', `Moved from ${w(e.data.from, b?.from)} to`, w(e.data.to, b?.to), [`What ${n(e.data.to)} is told`, e.data.handover, 'Notes', e.data.notes].filter((x) => x.trim()).join('\n\n')); break }
      // The line says what happened to the chat and to the files.
      case 'chat.back': {
        const { kept, messages: n, undo, brought, problem } = e.data, f = undo ? undo.back.length + undo.part.length : 0, files = `${f} ${f === 1 ? 'file' : 'files'}`, left = undo?.left ?? []
        this.line(e, 'undo', brought ? 'The newer part is back:' : n ? 'You went back over' : 'You went back', [n ? `${n} ${n === 1 ? 'message' : 'messages'}` : '', f ? files : ''].filter(Boolean).join(' and ') + (left.length ? `, and ${left.length} ${left.length === 1 ? 'file' : 'files'} stayed as ${left.length === 1 ? 'it is' : 'they are'}` : '') + (problem ? `. The files didn’t go along: ${problem.text}` : ''))
        const l = this.list.at(-1)!; if (l.k === 'line') { if (left.length) l.left = left; if (kept && !brought) l.kept = kept }
        this.undid = undefined; break
      }
      case 'chat.branched': { this.line(e, 'set', 'Goes on from', e.data.title); const l = this.list.at(-1)!; if (l.k === 'line') l.from = e.data.task; break }
      case 'goes.on': this.line(e, 'set', 'The limit started again, so it went on by itself'); break
      case 'task.placed': {
        const { to, project, folder, brought, stayed } = e.data, where = this.project(project ?? '') ?? folder?.split(/[\\/]/).filter(Boolean).at(-1) ?? 'a folder that isn’t here anymore', n = brought.length, files = (k: number) => `${k} ${k === 1 ? 'file' : 'files'}`
        this.line(e, 'place', to === 'alone' ? 'This chat has no folder anymore' : to === 'copy' ? 'Works in its own copy of' : 'Works in', to === 'alone' ? '' : `${where}${n ? `, and ${files(n)} came along` : ''}${stayed.length ? `. ${files(stayed.length)} stayed behind` : ''}`)
        const l = this.list.at(-1)!; if (l.k === 'line' && stayed.length) l.left = stayed
        break
      }
      case 'step.rescued': {
        const { went, left, bytes } = e.data, n = went.length; this.behind.push(...left)
        if (n) {
          this.line(e, 'undo', 'Moved to a safe place instead of deleted:', `${n === 1 ? went[0] : `${n} files and folders`}, ${bytes < 1e6 ? `${Math.max(1, Math.round(bytes / 1000))} KB` : bytes < 1e9 ? `${Math.round(bytes / 1e6)} MB` : `${(bytes / 1e9).toFixed(1)} GB`}`)
          const l = this.list.at(-1)!; if (l.k === 'line') { l.away = went; if (n > 1) l.left = went.map((path) => ({ path, why: '' })) }
        }
        break
      }
      // Said where the step is. It stands above the work that goes on, so that this stays one piece.
      case 'step.unkept': {
        const { files, count, why, ran } = e.data, one = count === 1 && files[0], said = `${count} ${why}`
        if (why && this.unkept === said) break
        this.unkept = said
        const text = why ? `${ran ? 'Savrion couldn’t keep a copy of your files, so what this command changes can’t be undone.' : 'A command didn’t run, because Savrion couldn’t keep a copy of your files first.'} ${why}`
          : `Savrion has no copy of ${one ? one.path : `${count.toLocaleString('en')} files`}, so ${ran ? `changes in ${one ? 'it' : 'them'} can’t be undone` : 'a command that could change ' + (one ? 'it' : 'them') + ' didn’t run'}`
        const left = files.length ? [...files, ...(count > files.length ? [{ path: '', why: `And ${(count - files.length).toLocaleString('en')} more` }] : [])] : undefined
        const at = this.list.findIndex((r, i) => i >= this.segAt && r.k === 'work')
        this.list.splice(at < 0 ? this.list.length : at, 0, { k: 'line', key: 'l:' + e.seq, icon: 'note', soft: '', text, at: e.at, left }); break
      }
      case 'files.undone': {
        const { back, part, left } = e.data.undo, n = back.length + part.length
        this.line(e, 'undo', 'Put back', `${n} ${n === 1 ? 'file' : 'files'}${left.length ? `, and left ${left.length}` : ''}`)
        const l = this.list.at(-1)!; if (l.k === 'line') { l.undone = true; l.after = this.undid; if (left.length) l.left = left }
        this.undid = e.data.commit
        break
      }
      case 'commit.done': { const { lines: { files: n }, branch, message } = e.data; this.line(e, 'commit', 'Committed', `${n} ${n === 1 ? 'file' : 'files'} on ${branch}`, message); break }
      // Undo only exists in the seconds before a merge begins. Said so, the line reads in time order before a later merge.
      case 'merge.waiting': this.mergeTo = e.data.into; break
      case 'merge.undone': this.line(e, 'undo', 'You took back the merge before it began.', this.mergeTo ? `Nothing went into ${this.mergeTo}` : 'Nothing was merged'); break
      case 'merge.done': this.line(e, 'merge', 'Merged into', `${e.data.into}, ${e.data.lines.files} ${e.data.lines.files === 1 ? 'file' : 'files'}`); break
      case 'turn.done':
        this.close(e.at, 'done', e.data.ms)
        // What nobody could do without you, at the end of the answer.
        if (this.behind.length) { this.line(e, 'note', 'Left for you:', this.behind.length === 1 ? this.behind[0].path || this.behind[0].why : `${this.behind.length} things`); const l = this.list.at(-1)!; if (l.k === 'line') l.left = this.behind; this.behind = [] }
        this.list.push({ k: 'foot', key: 'f' + key, at: e.at, ms: e.data.ms, commit: this.turnCommit, files: e.data.lines.files })
        this.segAt = this.list.length; this.turnFrom = ''
        break
      case 'turn.stopped': {
        const had = this.list.slice(this.segAt).some((r) => r.k === 'work')
        this.close(e.at, 'stopped', e.data.ms)
        // Only a Stop of yours is "You stopped it". When the engine stopped the turn, such as for an answer you took back or a restart, it says why.
        this.stopped = e.data.text
        if (e.data.text) this.line(e, 'no', '', e.data.text); else if (!had) this.line(e, 'no', 'You stopped it')
        this.turnFrom = ''
        break
      }
      case 'turn.failed': this.close(e.at, 'failed'); this.line(e, 'fail', '', e.data.problem.text, e.data.problem.detail ?? undefined); this.turnFrom = ''; break
      case 'unknown': this.line(e, 'what', 'Something this version of Savrion doesn’t know', '', JSON.stringify(e.data.raw, null, 2)); break
      // Numbers about use, the plan and the waiting merge are shown from the task itself.
      case 'usage': case 'plan.limit': case 'context.size': case 'chat.point': break
    }
  }
  /// Steps that follow each other are one row.
  private ready(e: Extract<Event, { type: 'setup.started' | 'setup.done' }>) {
    const d = e.data, from = e.type === 'setup.started' ? e.at : ''
    let i = this.list.findLastIndex((r) => r.k === 'ready' && r.items.some((x) => x.id === d.step.id))
    if (i < 0 && this.list.at(-1)?.k === 'ready') i = this.list.length - 1
    if (i < 0) { this.close(e.at, 'done'); i = this.list.push({ k: 'ready', key: 'r:' + e.seq, items: [], at: e.at }) - 1; this.segAt = this.list.length }
    const r = this.list[i] as Ready, n = r.items.findIndex((x) => x.id === d.step.id), was = r.items[n]
    const it: ReadyItem = e.type === 'setup.done' ? { id: d.step.id, what: d.what, title: d.step.title, state: e.data.end, from: was?.from ?? e.at, ms: e.data.ms, note: e.data.note, output: e.data.output ?? '', full: e.data.full }
      : { id: d.step.id, what: d.what, title: d.step.title, state: 'run', from, ms: 0, note: null, output: '', full: null }
    this.list[i] = { ...r, items: n < 0 ? [...r.items, it] : r.items.with(n, it) }
  }
  private sub(id: string): [number, Extract<Item, { k: 'helper' }>] | null {
    for (let w = this.list.length - 1; w >= 0; w--) { const r = this.list[w], it = r.k === 'work' && r.items.findLast((x) => x.k === 'helper' && x.id === id); if (it && it.k === 'helper') return [w, it] }
    return null
  }
  /// In the chat of a subagent: what it was asked stands there as a message, and its end closes the work.
  private own(e: Event) {
    if (e.type === 'helper.started') {
      this.close(e.at, 'done'); this.turnFrom = e.at
      if (e.data.asked) { this.list.push({ k: 'me', key: 'm:' + e.seq, id: e.data.id, text: e.data.asked, files: [], at: e.at, commit: null }); this.segAt = this.list.length }
    } else if (e.type === 'helper.done') {
      const end = e.data.end ?? (e.data.ok ? 'done' : 'stopped')
      this.close(e.at, end)
      if (end !== 'done') this.line(e, end === 'failed' ? 'fail' : 'no', '', e.data.why ?? (end === 'failed' ? 'It couldn’t go on' : 'It was stopped'))
    }
  }

  delta(id: string, kind: 'text' | 'thinking' | 'output', add: string) {
    this.wait = null
    if (kind === 'text') {
      const i = this.list.findLastIndex((r) => r.k === 'say' && r.key === id)
      const r = this.list[i]
      if (r?.k === 'say') { if (r.live) this.list[i] = { ...r, text: r.text + add } }
      else this.list.push({ k: 'say', key: id, text: add, live: true })
    } else if (kind === 'thinking') {
      const was = this.find('think', id), now = new Date().toISOString()
      if (was) this.put(was[0], { ...was[1], text: was[1].text + add })
      else this.put(this.work(now, id), { k: 'think', id, text: add, ms: 0, live: true })
    } else {
      const was = this.find('step', id)
      if (was && was[1].state === 'run') this.put(was[0], { ...was[1], output: (was[1].output + add).slice(-LIVE_OUTPUT) })
      const i = was ? -1 : this.list.findLastIndex((r) => r.k === 'ready'), r = this.list[i]
      if (r?.k === 'ready') this.list[i] = { ...r, items: r.items.map((x) => (x.id === id && x.state === 'run' ? { ...x, output: (x.output + add).slice(-LIVE_OUTPUT) } : x)) }
    }
  }
}

/// The whole chat as text, for copying.
export const asText = (list: Row[], agent: string) => list.map((r) => {
  switch (r.k) {
    case 'me': return `You:\n${[r.text, ...r.files].filter(Boolean).join('\n')}`
    case 'say': return `${agent}:\n${r.text}`
    case 'plan': return `${agent}:\n${r.title}\n\n${r.text}`
    case 'line': return `${r.soft} ${r.text}`.trim()
    case 'work': return r.items.flatMap((x) => (x.k === 'note' ? [x.text] : x.k === 'step' ? [`- ${x.step.why ? `${x.step.why}: ` : ''}${called(x.step)}${x.state === 'fail' ? ' (failed)' : x.state === 'not' ? ' (not done)' : ''}`] : x.k === 'helper' ? [`- Subagent: ${x.title}`] : [])).join('\n')
    case 'foot': return ''
    case 'ready': return r.items.map((x) => `- ${x.title}${x.state === 'done' ? '' : ` (${x.state})`}`).join('\n')
  }
}).filter(Boolean).join('\n\n')
/// Where the lines about a stop begin, at the end of a stopped chat ("The question closed without an answer", "You stopped it").
/// The card under the chat says them, once.
export function stopLines(l: Row[]) { let i = l.length; while (i > 0) { const r = l[i - 1]; if (r.k !== 'line' || r.icon !== 'no') break; i-- } return i }
