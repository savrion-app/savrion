import { useSyncExternalStore } from 'react'
import type { Seen } from './accounts'
import type { Link } from './link'
import type { AllowRule, AgentInfo, AgentKind, Automation, Call, Cap, Change, DeltaKind, Effort, Event, FileChange, Id, Model, Problem, Project, Push, Reply, Setting, SkillList, Task, TaskClash, TermInfo, Wait, When, World } from './types'
import { Rows } from './rows'

// ---------- signals: each part of the screen listens to one, so only that part is drawn again

export class Signal {
  v = 0
  private on = new Set<() => void>()
  sub = (f: () => void) => { this.on.add(f); return () => { this.on.delete(f) } }
  get = () => this.v
  /// Whether something on the screen listens.
  get heard() { return this.on.size > 0 }
  fire() { this.v++; for (const f of [...this.on]) f() }
}
export const useSignal = (s: Signal) => useSyncExternalStore(s.sub, s.get, s.get)
/// The changed files of each task as the engine counted them last, from the start of the task.
export const pushed = new Map<string, { files: FileChange[]; state: string; n: number }>(), sFiles = new Signal()
/// How far each clone is, by the id the window gave it. Gone when the clone ends.
export const cloning = new Map<string, { phase: string; percent: number | null }>(), sCloning = new Signal()

/// The automations, without the deleted ones.
export const autos = new Map<Id, Automation>(), sAutos = new Signal()
/// Limits on use that you set.
export const caps = { list: [] as Cap[] }, sCaps = new Signal()
/// What you allowed from now on, in the order you did.
export const allowed = { list: [] as AllowRule[] }, sAllowed = new Signal()
/// How many of those count in this task. Null: none of one task, so nothing yet.
export const allowedNow = (task: Id | null) => { const t = task ? world.tasks.get(task) : null; return t ? allowed.list.filter((r) => r.project === t.project && (!r.task || r.task === t.id)).length : 0 }
/// The terminals of all tasks.
export const terms = new Map<Id, TermInfo>(), sTerms = new Signal()
/// What each agent said it knows in a project. The engine only has that of agents that ran since it started, so the last list
/// is kept here, and `/` is complete right after a start too.
export let skills: SkillList[] = []
const notOf = (l: SkillList[]) => (x: SkillList) => !l.some((y) => y.project === x.project && y.agent === x.agent)
/// What only the Files and Terminal parts understand goes to them. Null: the engine gave everything anew.
export const hears = new Set<(c: Change | null) => void>()

// ---------- the world

export const world = { /** The engine sends a message with the same number only once. */ once: false, projects: new Map<Id, Project>(), tasks: new Map<Id, Task>(), agents: [] as AgentInfo[], /** Also the ones that are switched off in Settings, which nothing else shows. */ all: [] as AgentInfo[], /** The engine still looks for some, so one that isn't in the list can be there. */ looking: false, /** Why there is no Git to work with. */ git: null as Problem | null, /** Work that Savrion waits for, and that takes long. */ waits: [] as Wait[], /** Two tasks that change the same lines. */ clashes: [] as TaskClash[], ready: false }
/// A problem with a way out, such as a folder that moved. `again` does what you wanted once more. Drawn by computer.tsx.
export const trouble = { now: null as { problem: Problem; folder: string; project?: Project; again?: () => void } | null }, sTrouble = new Signal()
/// Which projects and tasks there are, and the agents. Not what happens inside a task.
export const sWorld = new Signal()
const sTasks = new Map<Id, Signal>()
export const sTask = (id: Id) => sTasks.get(id) ?? (sTasks.set(id, new Signal()), sTasks.get(id)!)
/// Any change of any task, for counts.
export const sAny = new Signal()

export const useTask = (id: Id) => { useSignal(sTask(id)); return world.tasks.get(id) }
export const useWorld = () => { useSignal(sWorld); return world }

const names: Record<string, string> = { claude: 'Claude', codex: 'Codex', opencode: 'OpenCode', fake: 'Test agent' }
/// One that you took out again only has its id left: `my-agent`.
export const agentName = (k: AgentKind) => names[k] ?? world.all.find((a) => a.kind === k)?.acp?.name ?? k.replace(/^acp:/, '').replace(/-/g, ' ').replace(/^./, (x) => x.toUpperCase())
/// The agent that Savrion knows by name behind one that you added, for its logo.
export const presetOf = (k: AgentKind) => world.all.find((a) => a.kind === k)?.acp?.preset ?? null
/// OpenCode and what you added are only there for the rest of the window when they are on.
const agentsAre = (all: AgentInfo[]) => { world.all = all; world.agents = all.filter((a) => a.acp?.on !== false) }
export const settingName: Record<Setting, string> = { plan_first: 'Plan first', ask_me: 'Ask me', automatic: 'Automatic', on_its_own: 'Full access' }
export const effortName: Record<Effort, string> = { low: 'Low', medium: 'Medium', high: 'High', extra: 'Extra', max: 'Max' }
export const models = (k: AgentKind): Model[] => world.agents.find((a) => a.kind === k)?.models ?? []
export const modelOf = (k: AgentKind, id: string | null, list = models(k)): Model | undefined => list.find((m) => m.id === id) ?? (id ? undefined : list.find((m) => m.default))
/// Right after a restart the engine doesn't know its models yet. Then the name seen last time stands there, or nothing, never a bare id.
export const modelLabel = (k: AgentKind, id: string | null, effort: Effort | null, from?: Seen) => {
  const m = modelOf(k, id, from?.models), key = from?.account ? JSON.stringify([k, from.account, id]) : `${k} ${id ?? ''}`, known = keep.get<Record<string, string>>('model-names', {})
  if (m && known[key] !== m.name) keep.set('model-names', { ...known, [key]: m.name })
  return [m?.name ?? known[key], effort && effortName[effort].toLowerCase()].filter(Boolean).join(', ')
}

/// On a button: "Opus 5.6 · High". That it's the default is something for the menu.
export const modelShort = (k: AgentKind, id: string | null, effort: Effort | null, from?: Seen) => {
  const name = modelLabel(k, id, null, from).replace(/^Default · /, '') || agentName(k)
  return effort ? `${name} · ${effortName[effort]}` : name
}

/// A deleted task stays in the list for 30 days, so that it can come back. Until then it asks for nothing.
/// In your own folder, or without one, what is done is simply done: a dot says it's new, and nothing waits for you.
/// Put away or in the archive: it stands in Later, and asks for nothing.
export const shelved = (t: Task) => !!(t.put?.later || t.put?.archived)
export const needsYou = (t: Task) => !t.deleted && !shelved(t) && (t.state === 'question' || t.state === 'failed' || t.state === 'ready' || (t.state === 'answered' && t.works !== 'folder' && t.works !== 'alone' && !seen.has(t.id, t.seq)))
export const busy = (t: Task) => !t.deleted && (t.state === 'working' || t.state === 'starting')
/// Stop is there in every state where the agent could still do something, also while its question waits.
export const stoppable = (t: Task) => busy(t) || (!t.deleted && t.state === 'question')

// ---------- small things that stay on this computer

/// This window shows only this chat: it has one of its own. Null: the main window. All windows keep things in the same place, so what
/// belongs to one window has its chat in the name.
export const mine: Id | null = new URLSearchParams(globalThis.location?.search).get('chat')
const kept = (k: string) => (mine && (k === 'panel' || k === 'panelW') ? `${k}:${mine}` : k)
export const keep = {
  get<T>(k: string, or: T): T { try { const v = localStorage.getItem(kept(k)); return v === null ? or : (JSON.parse(v) as T) } catch { return or } },
  /// False: full or closed, so it isn't kept.
  set(k: string, v: unknown) { try { k = kept(k); if (v === null || v === '') localStorage.removeItem(k); else localStorage.setItem(k, JSON.stringify(v)); return true } catch { return false } },
}
export function draftFiles(key: string) {
  const saved = keep.get<unknown>(key + ':files', [])
  const files: string[] = [], bad: unknown[] = []
  if (Array.isArray(saved)) {
    for (const f of saved) {
      if (typeof f === 'string' && f) files.push(f)
      else bad.push(f)
    }
  } else bad.push(saved)
  return { files, damaged: bad.length ? { files, bad } : undefined }
}
/// The chats that have a window of their own, as the desktop window says it. A chat is open in one place.
export type Win = { task: Id; top: boolean; narrow: boolean }
export const wins = { all: keep.get<Win[]>('windows', []), s: new Signal() }
export const elsewhere = (id: Id) => (mine ? id !== mine : wins.all.some((w) => w.task === id))
/// Your own choices per agent, for new tasks: the ones switched off, and the model and effort each one starts with.
export const agentPrefs = {
  off: keep.get<string[]>('agents-off', []), model: keep.get<Record<string, string>>('agent-models', {}), effort: keep.get<Record<string, Effort>>('agent-efforts', {}), /** Favourite models, as `agent:model`, in the order you chose them. */ fav: keep.get<string[]>('agent-favourites', []), s: new Signal(),
  set(c: { off?: string[]; model?: Record<string, string>; effort?: Record<string, Effort>; fav?: string[] }) {
    Object.assign(this, c); keep.set('agents-off', this.off.length ? this.off : null); keep.set('agent-models', Object.keys(this.model).length ? this.model : null); keep.set('agent-efforts', Object.keys(this.effort).length ? this.effort : null); keep.set('agent-favourites', this.fav.length ? this.fav : null); this.s.fire()
  },
}
/// The effort a new task gets with this model: your own for the agent, else High, else the first it has.
export const startEffort = (k: AgentKind, m: Model | undefined): Effort | null => { const e = agentPrefs.effort[k]; return !m ? null : e && m.efforts.includes(e) ? e : m.efforts.includes('high') ? 'high' : m.efforts[0] ?? null }
/// How far you have read, per task.
export const seen = {
  all: keep.get<Record<Id, number>>('seen', {}),
  /// Nothing was kept yet: the first list the engine sends is what you already had, not something new.
  fresh: keep.get<Record<Id, number> | null>('seen', null) === null,
  has(id: Id, seq: number) { return (this.all[id] ?? -1) >= seq },
  set(id: Id, seq: number) { if (this.has(id, seq)) return; this.all[id] = seq; keep.set('seen', this.all); sTask(id).fire(); sAny.fire() },
}

// ---------- chats

/// A message of yours that the engine hasn't saved yet. It shows at once. `waits`: it goes in the queue. `failed`: it
/// couldn't be saved, why, and how often it was tried. It stays in the chat until you send it again, edit it or remove it.
/// `seq`: the last event of the chat when it was sent, and `queued` the messages that waited then, so that only a newer one
/// counts as this one. `failed.unsure`: no answer came, because Savrion restarted. It may have arrived all the same.
/// `id`: the name it got in the queue. `send`: its number (once.ts), which is also its name in the queue and in the chat.
export type Mine = { key: string; id?: string; send?: string; text: string; files: string[]; at: string; waits: boolean; when?: When; seq?: number; queued?: string[]; failed?: { why: string; tries: number; last: string; unsure?: boolean } }
export class Chat {
  id: Id
  task: Id
  events: Event[] = []
  rows: Rows
  more = false
  state: 'new' | 'loading' | 'ready' = 'new'
  problem: Problem | null = null
  signal = new Signal()
  /// What the list remembers while another chat is open.
  view: { heights: Map<string, number>; top: number | null } = { heights: new Map(), top: null }
  open = new Map<string, boolean>()
  mine: Mine[] = []
  /// What a message of yours is called in the list, by its id: from the moment you send it until long after it was read (queue.tsx).
  keys = new Map<string, string>()
  private early: Event[] = []

  /// `helper`: only what this subagent did, read-only. The chat itself leaves out what subagents did: there can be many of them.
  constructor(t: Task, readonly helper: Id | null = null) {
    this.id = t.chat; this.task = t.id; this.rows = this.blank()
    if (!helper) this.mine = keep.get<Omit<Mine, 'key' | 'waits'>[]>(this.unsentKey(), []).filter((m) => m?.failed && typeof m.text === 'string').map((m) => ({ ...m, key: 'p' + ++shownNow, waits: false, files: m.files ?? [] }))
  }
  private blank() {
    const agent = () => world.tasks.get(this.task)?.agent ?? 'claude'
    const rows = new Rows((s, m, e) => `${settingName[s as Setting] ?? s}${m ? ` with ${modelLabel(agent(), m, e as Effort | null)}` : ''}`, this.helper, (id) => world.projects.get(id)?.name)
    rows.keys = this.keys
    return rows
  }
  private rebuild() {
    this.rows = this.blank()
    for (const e of this.events) this.rows.add(e)
    // Text that is still being written isn't in the events.
    for (const [id, d] of writing.get(this.id) ?? []) this.rows.delta(id, d.kind, d.text)
  }

  /// When it was first asked for, usually at the click. What says that it is loading counts from there.
  asked = 0
  load() { this.asked ||= performance.now(); return this.state === 'new' ? this.read(300) : undefined }
  /// After the engine started again. What you see stays until the new answer is there, and so do your place and the opened steps.
  again() { if (this.state !== 'new') void this.read(Math.max(300, this.events.length)) }
  private part() { return this.helper ? { helper: this.helper } : { main: true } }
  private mineIs(e: Event) {
    const h = this.helper, d = e.data as { id?: Id; question?: unknown }
    if (!h) return !e.helper || e.type === 'question.asked'
    return e.helper === h || (e.type.startsWith('helper.') && d.id === h) || ((e.type === 'question.answered' || e.type === 'question.expired' || e.type === 'question.reopened') && this.rows.asks(e.data.question))
  }
  /// Reads the chat again now. Gives whether that worked.
  recheck() { return this.read(Math.max(300, this.events.length)) }
  private reading = false
  private async read(limit: number) {
    const first = this.state !== 'ready', began = Date.now()
    let ok = false
    this.reading = true
    if (first) this.state = 'loading'
    try {
      const r = await ask({ cmd: 'chat.read', args: { chat: this.id, before: null, limit, ...this.part() } })
      if (r.is !== 'events') return false
      const last = r.events.at(-1)?.seq ?? -1
      this.events = [...r.events, ...this.early.filter((e) => e.seq > last)]
      this.more = r.more; this.problem = null; this.state = 'ready'
      this.rebuild(); this.back(); this.settle(began); ok = true
    } catch (p) { if (first) { this.state = 'new'; this.problem = p as Problem } } finally { this.early = []; this.reading = false }
    this.signal.fire()
    return ok
  }
  /// A message that got no answer because Savrion restarted may have reached it all the same: then it stands in the chat,
  /// came back to the box, or waits in the queue, and the card goes. `read`: when a reading of the chat began. One that
  /// began after the failure comes from the engine as it is now, so what it doesn't have never arrived.
  /// With a number only that number counts, never the same words.
  private settle(read = 0) {
    if (this.helper || !this.mine.some((m) => m.failed?.unsure || m.send)) return
    const t = world.tasks.get(this.task), used = new Set<unknown>()
    let changed = false
    const next = this.mine.flatMap((m) => {
      const f = m.failed
      if (m.send && (this.has(m.send) || (f && t?.queue.some((q) => q.id === m.send)))) { changed = true; return [] }
      if (!f?.unsure) return [m]
      const same = (x: { text: string; files: string[] }) => x.text === m.text && x.files.join('\n') === m.files.join('\n')
      const newer = (e: Event) => (m.seq !== undefined ? e.seq > m.seq : Date.parse(e.at) >= Date.parse(m.at) - 5000)
      const hit = m.send && world.once ? undefined : this.events.find((e) => (e.type === 'message.user' || e.type === 'message.unsent') && !used.has(e) && newer(e) && same(e.data))
        ?? t?.queue.find((q) => !used.has(q) && !m.queued?.includes(q.id) && same(q))
      if (hit) { used.add(hit); changed = true; return [] }
      if (read <= Date.parse(f.last)) return [m]
      changed = true
      return [{ ...m, failed: { ...f, why: 'Savrion restarted before it got your message', unsure: false } }]
    })
    if (changed) { this.mine = next; this.keepUnsent(); this.signal.fire() }
  }
  /// The message with this number was read, or came back to the box.
  has(send: string) { return this.events.some((e) => (e.type === 'message.user' || e.type === 'message.unsent') && e.data.id === send) }
  /// Messages the agent never read come back in the box, once, also when that happened while this window was closed.
  private back() {
    if (this.helper) return
    for (const e of this.events) if (e.type === 'message.unsent') returned(e)
  }
  /// Shows your message before the engine has it. Gives what takes it away again.
  show(text: string, files: string[], waits: boolean, when?: When, send?: string) {
    const m: Mine = { key: 'p' + ++shownNow, ...(send && { send }), text, files, at: new Date().toISOString(), waits, when, seq: this.state === 'ready' ? this.events.at(-1)?.seq ?? -1 : undefined, queued: world.tasks.get(this.task)?.queue.map((q) => q.id) }
    this.mine = [...this.mine, m]; this.signal.fire()
    return () => { if (this.mine.includes(m)) { this.mine = this.mine.filter((x) => x !== m); this.signal.fire() } }
  }
  /// Messages that couldn't be sent, kept on this computer, so that they are still there after a restart.
  private unsentKey() { return 'notsent:' + this.id }
  /// Puts `m` in the place of `was`, or takes `was` away.
  unsent(m: Mine | null, was?: Mine) {
    const at = was ? this.mine.indexOf(was) : -1, rest = this.mine.filter((x) => x !== was)
    this.mine = !m ? rest : at >= 0 ? rest.toSpliced(at, 0, m) : [...rest, m]; this.signal.fire(); this.keepUnsent()
    // It may have come in before the failure did.
    if (m?.failed) this.settle()
  }
  private keepUnsent() { keep.set(this.unsentKey(), this.mine.filter((x) => x.failed).map(({ send, text, files, at, when, seq, queued, failed }) => ({ send, text, files, at, when, seq, queued, failed }))) }
  private older = false
  async loadOlder() {
    if (!this.more || this.older || !this.events.length) return
    this.older = true
    try {
      const r = await ask({ cmd: 'chat.read', args: { chat: this.id, before: this.events[0].seq, limit: 1000, ...this.part() } })
      if (r.is === 'events') { this.events = [...r.events, ...this.events]; this.more = r.more && r.events.length > 0; this.rebuild(); this.signal.fire() }
    } catch { this.more = false } finally { this.older = false }
  }
  add(e: Event) {
    if (!this.mineIs(e)) return
    if (this.reading) this.early.push(e)
    if (this.state !== 'ready' || e.seq <= (this.events.at(-1)?.seq ?? -1)) return
    if (e.type === 'message.user') {
      // A message that couldn't be sent stays until you send it again: the same words sent later are another message.
      const m = this.mine.find((x) => x.id === e.data.id || x.send === e.data.id) ?? this.mine.find((x) => !x.failed && !x.id && !(x.send && world.once) && x.text === e.data.text)
      // It keeps its name in the list, so the bubble you see stays the same one and nothing moves.
      if (m) { this.mine = this.mine.filter((x) => x !== m); this.keys.set(e.data.id, m.key) }
    }
    this.events.push(e); this.rows.add(e); touched.add(this.signal)
    if (e.type === 'message.user' || e.type === 'message.unsent') this.settle()
  }
}
let shownNow = 0
/// What is being written right now in every chat, also in the ones that aren't open. So a chat that you open halfway shows all of it.
const writing = new Map<Id, Map<Id, { kind: DeltaKind; text: string }>>()
function written(e: Event) {
  const w = writing.get(e.chat)
  if (!w) return
  if (e.type === 'message.agent' || e.type === 'thinking') w.delete(e.data.id)
  else if (e.type === 'step.done') w.delete(e.data.step.id)
  else if (e.type === 'turn.done' || e.type === 'turn.stopped' || e.type === 'turn.failed') writing.delete(e.chat)
}
const chats = new Map<Id, Chat>()
const KEPT = 8
export function chatOf(t: Task): Chat {
  let c = chats.get(t.chat)
  if (c) chats.delete(t.chat)
  else c = new Chat(t)
  chats.set(t.chat, c) // the newest stands last, and the oldest are let go to save memory
  if (chats.size > KEPT) chats.delete(chats.keys().next().value!)
  return c
}

/// What one subagent did, as a chat that you can only read.
const subChats = new Map<Id, Chat>()
export function subChat(t: Task, helper: Id): Chat {
  const k = `${t.chat} ${helper}`, c = subChats.get(k) ?? new Chat(t, helper)
  subChats.delete(k); subChats.set(k, c)
  if (subChats.size > KEPT) subChats.delete(subChats.keys().next().value!)
  return c
}

// ---------- talking to the engine

let link: Link | null = null
// A reply queued for the last page must not acknowledge a send on this one.
// The desktop reserves numbers from 2^50 up for its own requests.
let next = 1 + Math.floor(Math.random() * 2 ** 48)
const waiting = new Map<number, { yes: (r: Reply) => void; no: (p: Problem) => void }>()
const sooner: (() => void)[] = []
export const shell = () => link
/// Runs `f` with the window as soon as it is there: at once, or when it connects.
export const withShell = (f: (l: Link) => void) => { if (link) f(link); else sooner.push(() => f(link!)) }

/// A chat whose first message waits until its agent is ready. The engine doesn't have it yet, so early.tsx answers for it.
/// `was`: such chats and the tasks they became, for a list that shouldn't show one as new and the other as gone. `takes`: this new task is
/// one of them. Then it gets its place there, and it's never in the list beside the chat that waited.
export const isEarly = (id: Id) => id[0] === '~'
export const early: { f?: (call: Call) => Promise<Reply> | undefined; takes?: (t: Task) => boolean; was: Set<Id> } = { was: new Set() }

/// Asks the engine something. Throws a `Problem`.
export function ask(call: Call): Promise<Reply> {
  const own = early.f?.(call)
  if (own) return own
  return new Promise((yes, no) => {
    const id = next++
    waiting.set(id, { yes, no: (p) => {
      if (p.kind !== 'folder_programs' || call.cmd === 'project.trust') return no(p)
      // Keep the original caller waiting, including when a folder was dropped on a chat.
      // Creation and cloning already finished. Only adding the resulting folder needs retrying.
      void import('./folder-trust').then((m) => m.decide(p), () => { throw p }).then((folder) =>
        ask(call.cmd === 'project.new' || call.cmd === 'project.clone' ? { cmd: 'project.add', args: { folder } } : call)
      ).then(yes, no)
    } })
    const go = () => link!.send({ id, ...call })
    if (link) go(); else sooner.push(go)
  })
}

/// Told about a new step or a finished task, for the planet.
export const onMoment: { step?: () => void; ready?: () => void; unsent?: (task: Id, text: string, files: string[]) => boolean } = {}
// A later return cannot advance the saved position past an earlier failed write.
const returns = new Map<Id, Map<number, Event>>()
function returned(e: Event) {
  if (elsewhere(e.task)) return
  const k = 'unsent:' + e.task
  if (e.seq <= keep.get(k, -1)) return
  const queue = returns.get(e.task) ?? new Map<number, Event>()
  returns.set(e.task, queue); queue.set(e.seq, e)
  for (const [seq, event] of queue) {
    if (event.type !== 'message.unsent' || !onMoment.unsent?.(e.task, event.data.text, event.data.files)) return
    queue.delete(seq)
    if (!keep.set(k, seq)) return
  }
  returns.delete(e.task)
}
/// Where dropped files go: the message box that is open.
export const drop: { f?: (files: string[] | null, over: boolean) => void; /** One dropped folder, where a chat can work in it. True: it was taken. */ folder?: (path: string) => boolean; /** With chats next to each other: a file is held here, so that chat gets it. */ at?: (x: number, y: number) => void } = {}

/// What the agent thinks you say next, by task. Only what it sent itself, and gone once something else happens in the chat.
export const suggested = new Map<Id, string>()
export const notSuggested = (task: Id) => { if (suggested.delete(task)) sTask(task).fire() }
const touched = new Set<Signal>()
let planned = false
/// Drawn with the other changes of this frame.
export const soon = (s: Signal) => void touched.add(s)
/// All changes of one frame are drawn together.
function plan() {
  if (planned) return
  planned = true
  const flush = () => { if (down) { rest = flush; return } planned = false; const s = [...touched]; touched.clear(); for (const x of s) x.fire() }
  if (document.hidden) setTimeout(flush, 300); else requestAnimationFrame(flush)
}

/// Everything in memory of a chat that is gone. What you read of it and which messages came back stays written down: a project that
/// you took out and add again brings the same chats back.
function forget(t: Task) {
  chats.delete(t.chat); writing.delete(t.chat); returns.delete(t.id); suggested.delete(t.id); pushed.delete(t.id)
  for (const k of subChats.keys()) if (k.startsWith(t.chat + ' ')) subChats.delete(k)
}
function change(c: Change) {
  switch (c.is) {
    case 'project': world.projects.set(c.project.id, c.project); touched.add(sWorld); break
    case 'project_gone': world.projects.delete(c.id); touched.add(sWorld); break
    case 'task': {
      if (early.takes?.(c.task)) break
      const was = world.tasks.get(c.task.id)
      world.tasks.set(c.task.id, c.task)
      // Back in the chat: it's another one now, with numbers of its own. You did that yourself, so nothing in it is new.
      if (was && was.chat !== c.task.chat) { chats.delete(was.chat); returns.delete(c.task.id); seen.all[c.task.id] = c.task.seq; keep.set('seen', seen.all); keep.set('unsent:' + c.task.id, c.task.seq) }
      if (!was || was.project !== c.task.project || was.works !== c.task.works || (was.state === 'merged') !== (c.task.state === 'merged') || was.deleted !== c.task.deleted || shelved(was) !== shelved(c.task) || was.put?.pinned !== c.task.put?.pinned) touched.add(sWorld)
      if (was && was.state !== 'ready' && c.task.state === 'ready') onMoment.ready?.()
      // Its files are asked again when you bring it back.
      if (c.task.deleted) pushed.delete(c.task.id)
      touched.add(sTask(c.task.id)); touched.add(sAny)
      break
    }
    case 'task_gone': { const t = world.tasks.get(c.id); if (t) forget(t); world.tasks.delete(c.id); touched.add(sWorld); touched.add(sAny); touched.add(sTask(c.id)); break }
    case 'suggested': suggested.set(c.task, c.text); keep.set('suggested', true); touched.add(sTask(c.task)); break
    case 'event': if (['message.user', 'turn.started', 'chat.back'].includes(c.event.type) && suggested.delete(c.event.task)) touched.add(sTask(c.event.task))
      // What was used is no news. A question on the side adds it to a chat where nothing else changed.
      if (c.event.type === 'usage' && seen.has(c.event.task, c.event.seq - 1)) seen.set(c.event.task, c.event.seq)
      written(c.event); chats.get(c.event.chat)?.add(c.event); for (const s of subChats.values()) if (s.id === c.event.chat) s.add(c.event); if (c.event.type === 'step.done') onMoment.step?.()
      if (c.event.type === 'message.unsent') returned(c.event)
      break
    case 'delta': {
      const w = writing.get(c.chat) ?? (writing.set(c.chat, new Map()), writing.get(c.chat)!), was = w.get(c.id)
      if (was) was.text += c.add; else w.set(c.id, { kind: c.kind, text: c.add })
      const k = chats.get(c.chat); if (k?.state === 'ready') { k.rows.delta(c.id, c.kind, c.add); touched.add(k.signal) }
      if (c.kind === 'output') for (const s of subChats.values()) if (s.id === c.chat && s.state === 'ready') { s.rows.delta(c.id, c.kind, c.add); touched.add(s.signal) }
      break
    }
    case 'agents': agentsAre(c.agents); touched.add(sWorld); break
    case 'looking': world.looking = c.on; touched.add(sWorld); break
    case 'git': world.git = c.problem; touched.add(sWorld); break
    case 'waits': world.waits = c.waits; touched.add(sWorld); break
    case 'clashes': world.clashes = c.clashes; touched.add(sWorld); break
    case 'allowed': allowed.list = c.allowed; touched.add(sAllowed); break
    case 'caps': caps.list = c.caps; touched.add(sCaps); break
    case 'skills': skills = [c.list, ...skills.filter(notOf([c.list]))]; keep.set('skills', skills.slice(0, 30)); break
    case 'auto': autos.set(c.auto.id, c.auto); touched.add(sAutos); break
    case 'auto_gone': autos.delete(c.id); touched.add(sAutos); break
    case 'term': terms.set(c.term.id, c.term); touched.add(sTerms); break
    case 'term_gone': terms.delete(c.id); touched.add(sTerms); for (const f of hears) f(c); break
    case 'tree': case 'file_at': case 'search': case 'term_output': case 'github': case 'github_signin': case 'agent_signin': case 'plug_signin': case 'subagent': case 'old_left': case 'aside': case 'agents_new': for (const f of hears) f(c); break
    case 'cloning': cloning.set(c.id, { phase: c.phase, percent: c.percent }); touched.add(sCloning); break
    // Undo of an answer can put a file back without changing the lines or the state of the task.
    case 'task_files': if (world.tasks.get(c.task)?.deleted) break; pushed.set(c.task, { files: c.files, state: c.state, n: (pushed.get(c.task)?.n ?? 0) + 1 }); touched.add(sFiles); break
  }
}
function fill(w: World) {
  world.projects = new Map(w.projects.map((p) => [p.id, p])); world.tasks = new Map(w.tasks.map((t) => [t.id, t.put ? t : { ...t, put: { pinned: false } }]))
  agentsAre(w.agents); world.looking = !!w.looking; world.git = w.git ?? null; world.waits = w.waits ?? []; world.clashes = w.clashes ?? []; world.once = !!w.once
}
/// Nothing moves under a press: while a mouse button is down, what the engine says waits until the click is done, in the same order.
/// At most a second, so that selecting text or dragging doesn't hold up the news.
let down = 0, rest: (() => void) | undefined
const unheard: Push[] = [], on = globalThis.addEventListener
const up = () => { clearTimeout(down); down = 0; for (const p of unheard.splice(0)) receive(p); rest?.(); rest = undefined }
on?.('pointerdown', () => { clearTimeout(down); down = setTimeout(up, 1000) as unknown as number }, true)
// The click itself comes right after this.
for (const k of ['pointerup', 'pointercancel']) on?.(k, () => { if (down) setTimeout(up) }, true)
const hear = (p: Push) => { if (down) unheard.push(p); else receive(p) }
export function receive(p: Push) {
  if (p.t === 'reply') {
    const w = waiting.get(p.id); waiting.delete(p.id)
    if (w) 'ok' in p.result ? w.yes(p.result.ok) : w.no(p.result.err)
  } else if (p.t === 'changes') { for (const c of p.changes) change(c); plan() }
  else if (p.t === 'snapshot') {
    // Also after the engine started again. Then every chat is read again.
    fill(p.snapshot); world.ready = true; writing.clear(); suggested.clear()
    const said = p.snapshot.skills ?? []; skills = [...said, ...keep.get<SkillList[]>('skills', []).filter(notOf(said))]; if (said[0]) keep.set('skills', skills.slice(0, 30)); allowed.list = p.snapshot.allowed ?? []; touched.add(sAllowed); caps.list = p.snapshot.caps ?? []; touched.add(sCaps)
    autos.clear(); for (const a of p.snapshot.autos ?? []) autos.set(a.id, a)
    touched.add(sAutos); terms.clear(); for (const t of p.snapshot.terms ?? []) terms.set(t.id, t)
    touched.add(sTerms); for (const f of hears) f(null)
    if (seen.fresh) { seen.fresh = false; for (const t of world.tasks.values()) seen.all[t.id] = t.seq; keep.set('seen', seen.all) }
    for (const [id, c] of chats) if (world.tasks.get(c.task)?.chat === id) c.again(); else chats.delete(id)
    for (const c of subChats.values()) c.again()
    touched.add(sWorld); touched.add(sAny); for (const s of sTasks.values()) touched.add(s)
    plan(); remember()
  }
  if (p.t === 'changes') remember()
}

// The last known list shows at once at the next start, before the engine has answered.
let saving = 0
function remember() {
  if (saving || mine) return
  saving = window.setTimeout(() => {
    saving = 0
    const tasks = [...world.tasks.values()].sort((a, b) => b.since.localeCompare(a.since)).slice(0, 80).map((t) => ({ ...t, question: null, problem: null, queue: [] }))
    keep.set('world', { projects: [...world.projects.values()], tasks, agents: world.all, looking: world.looking })
  }, 2000)
}
export function recall() { const w = keep.get<World | null>('world', null); if (w) fill(w) }

export function use(l: Link) { link = l; l.attach(hear); l.onDrop((f, o, folder, at) => { if (at) drop.at?.(...at); drop.f?.(folder && drop.folder?.(folder) ? null : f, o) }); for (const f of sooner.splice(0)) f() }
