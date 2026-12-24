import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { accountOf, asAccount } from './accounts'
import { tell, unanswered } from './ask'
import { giveBack, isReady, looking } from './composer'
import { Chips } from './files'
import { AgentsAtStart, Removed } from './firstrun'
import { ToastSlot } from './frame'
import { helperModels } from './helper-model'
import { AgentLogo, B } from './kit/kit'
import { Starting } from './start'
import { agentName, agentPrefs, ask, chatOf, early, hears, isEarly, keep, modelOf, sAny, seen, Signal, startEffort, sTask, sWorld, useSignal, world } from './store'
import type { AgentKind, BranchRef, Call, Effort, Id, Problem, Reply, Setting, Task, WorksIn } from './types'
import { act, became, go, openTask, reopen, say, screens, view } from './ui'

/// A first message that was sent before its agent was ready. It's a chat at once: it has its row and its title, you can leave it and come
/// back, and it goes by itself when the agent is ready. The engine only gets it then. Until that moment this file keeps it, on this
/// computer, and answers for it. Only read when there is one.

type Wait = {
  /// `~` and a number of its own, so that nothing takes it for a task of the engine. `send`: how the engine knows this message, so that it never starts twice.
  id: Id; send: string; at: string; text: string; files: string[]
  agent: AgentKind; account: string; model: string | null; effort: Effort | null; setting: Setting; after: Setting; helper?: string
  project: Id; works: WorksIn; /** The branch its own copy begins at, when you picked one. */ from?: BranchRef
  /// The name you gave it. Otherwise it's named after its first line, as the engine does.
  name?: string; pinned?: boolean; deleted?: string | null
  /// Being edited: what stands there now. It doesn't go meanwhile. Its text is kept like any other draft, so its row says so.
  edit?: string[] | null
  /// It was given to the engine, and no answer came yet. `began`: since when. `follow`: what you typed meanwhile, for the box of the real chat.
  tried?: boolean; began?: string; follow?: string
  /// The words as the engine got them with this number. Its task has those, whatever you made of them here since then.
  gave?: { text: string; files: string[] }
  problem?: string
}
const key = 'early', draftKey = (w: Wait) => 'draft:' + w.id, s = new Signal()
// What was deleted can come back until the window closes.
let list = keep.get<Wait[]>(key, []).filter((w) => w && isEarly(w.id ?? '') && typeof w.text === 'string' && !w.deleted)
const of = (id: Id | undefined) => list.find((w) => w.id === id)
const save = () => keep.set(key, list.length ? list : null)
/// The ones that start now. `writing`: an input method still makes a word in the box. `lists`: how many full lists had come from the
/// engine by then. `lost`: it restarted before it answered. `answer`: it did, whatever it said.
const going = new Map<Id, { lists: number; lost?: boolean; writing?: Promise<void>; end?: () => void; answer?: Promise<void> }>()
let lists = 0
/// The tasks they became, with the task of the engine while its chat is being read.
const now = new Map<Id, Id>(), coming = new Map<Id, Task>()

/// The first line, cut as the engine cuts it, so that the title stays the same when the task is there.
export function titleOf(text: string, files: string[]) {
  const line = text.split('\n').map((l) => l.trim()).find(Boolean) ?? files[0]?.split(/[\\/]/).at(-1) ?? 'New task', all = [...line]
  if (all.length <= 60) return line
  const cut = all.slice(0, 60).join(''), at = cut.lastIndexOf(' ')
  return cut.slice(0, at < 0 ? undefined : at).trimEnd() + '…'
}
const taskOf = (w: Wait): Task => ({
  id: w.id, chat: w.id, project: w.project, title: w.name ?? titleOf(w.text, w.files), agent: w.agent, account: w.account, model: w.model, effort: w.effort, setting: w.setting,
  state: w.tried ? 'starting' : w.problem ? 'failed' : 'stopped', since: (w.tried && w.began) || w.at, created: w.at, problem: w.problem ? { kind: 'other', text: w.problem, detail: null } : null,
  lines: { files: 0, added: 0, removed: 0 }, question: null, queue: [], context: null, merge: null, seq: 0, now: null, deleted: w.deleted ?? null, checks: [], works: w.works, also: [], no_undo: [], subagents: 0, put: { pinned: !!w.pinned },
})
/// Draws it again, everywhere.
function show(w: Wait) { world.tasks.set(w.id, taskOf(w)); s.fire(); sTask(w.id).fire(); sWorld.fire(); sAny.fire() }
const change = (w: Wait, c: Partial<Wait>) => { Object.assign(w, c); const ok = save(); show(w); return ok }

type New = Pick<Wait, 'text' | 'files' | 'send' | 'project' | 'works' | 'after' | 'agent' | 'account' | 'model' | 'effort' | 'setting' | 'helper' | 'from'>
/// Makes a chat of a message whose agent isn't ready, and opens it. False: it can't be kept, so it stays in the box.
export async function wait(n: New) {
  const w: Wait = { ...n, id: '~' + n.send, at: new Date().toISOString() }, from = view()
  list.push(w)
  if (!save()) { list = list.filter((x) => x !== w); say('Couldn’t keep this message. Copy it before closing'); return false }
  keep.set('project', w.project); seen.set(w.id, 0); show(w)
  await screens.wait?.({ at: 'chat', task: w.id })?.catch(() => {})
  if (view() === from) go({ at: 'chat', task: w.id })
  check()
  return true
}

/// Sends what can go now. After every change of the agents or the tasks.
function check() {
  if (!world.ready) return
  for (const w of [...list]) {
    // It may have kept the task just before it restarted. Only its next full list tells, and until then sending again could make a second one.
    const g = going.get(w.id)
    if (coming.has(w.id) || (g && !(g.lost && lists > g.lists)) || w.deleted || w.edit || w.problem) continue
    // The window closed while it started, and the engine has no such task.
    if (w.tried) { failed(w, `Savrion ${g ? 'restarted' : 'closed'} before it could start.`); continue }
    const a = world.agents.find((x) => x.kind === w.agent), has = a && (!w.account || a.accounts?.some((x) => x.id === w.account))
    if (has && isReady(asAccount(a, w.account))) void start(w)
  }
}
/// What you typed meanwhile goes with it, so that nothing is lost. `never`: the engine said itself that it started nothing with this number.
function failed(w: Wait, problem: string, never = false) {
  const more = w.follow?.trim(); going.delete(w.id)
  change(w, { tried: false, follow: undefined, ...(more && { text: `${w.text}\n${more}` }), ...(never && { gave: undefined }), problem })
}
async function start(w: Wait) {
  const a = asAccount(world.agents.find((x) => x.kind === w.agent)!, w.account)
  // Before the agent was there its models weren't known, so the usual one counts now.
  const m = modelOf(w.agent, w.model ?? agentPrefs.model[w.agent] ?? null, a.models) ?? (w.model ? undefined : modelOf(w.agent, null, a.models))
  if (w.model && !m) return void change(w, { problem: 'Its model isn’t available any more. Send it again to use the usual one.', model: null, effort: null })
  const first = !w.gave, given = { text: w.text, files: w.files }, began = new Date().toISOString()
  let answered = () => {}
  going.set(w.id, { lists, answer: new Promise((yes) => { answered = yes }) })
  change(w, { tried: true, began, gave: w.gave ?? given, model: m?.id ?? null, effort: w.effort && m?.efforts.includes(w.effort) ? w.effort : startEffort(w.agent, m) })
  let why: Problem | undefined
  const helper = w.helper && helperModels(w.agent, w.account).some((x) => x.id === w.helper) ? w.helper : null
  const r = await tell({ cmd: 'task.start', args: { ...(helper && { subagent_model: helper }), send: w.send, project: w.project, text: w.text, files: w.files, agent: w.agent, account: w.account, model: w.model, effort: w.effort, setting: w.setting, after_plan: w.after, works: w.works, ...(w.from && { from: w.from }) } }, undefined, (p) => { why = p })
  // An older task is of an earlier try, so that one has the earlier words.
  if (r?.is === 'task' && r.task.created >= began) w.gave = given
  answered()
  if (r?.is === 'task') return become(w, r.task)
  if (!list.includes(w) || coming.has(w.id)) return
  const g = going.get(w.id)
  if (g && why && unanswered(why)) { g.lost = true; return check() }
  failed(w, why?.text ?? 'It couldn’t start.', first)
}
/// What the engine doesn't have: what you added or changed after it got the message, and what you typed since.
function rest(w: Wait) {
  const g = w.gave, text = w.edit ? keep.get(draftKey(w), w.text) : w.text, files = w.edit ?? w.files
  const more = !g || text === g.text ? '' : text.startsWith(g.text + '\n') ? text.slice(g.text.length + 1) : text
  return { more, text: [more, w.follow ?? ''].filter((x) => x.trim()).join('\n'), files: g ? files.filter((f) => !g.files.includes(f)) : [] }
}
/// The engine has it: its task takes the place of the waiting one in the list and on the screen, in one go.
async function become(w: Wait, t: Task) {
  // Not next to each other in the list, not even for a moment.
  world.tasks.delete(t.id)
  const other = coming.get(w.id), first = !other
  // An older engine made two: one of each try.
  if (other && other.id !== t.id) world.tasks.set(other.id, other)
  coming.set(w.id, t)
  if (!first) return
  const v = view(), c = chatOf(t)
  if ('task' in v && v.task === w.id) {
    // Its chat is read first, so that your message stays where it is.
    const read = async () => { await Promise.all([c.load(), screens.wait?.({ at: 'chat', task: t.id })]); if (!c.events.length) await new Promise<void>((yes) => { const un = c.signal.sub(() => { un(); yes() }) }) }
    await Promise.race([read().catch(() => {}), new Promise((yes) => setTimeout(yes, 700))])
    await going.get(w.id)?.writing
  }
  // Sent again with other words: only the answer tells which ones the task has.
  if (rest(w).more || rest(w).files.length) await going.get(w.id)?.answer
  const real = coming.get(w.id)!, left = rest(w)
  coming.delete(w.id); going.delete(w.id); now.set(w.id, real.id); early.was.add(w.id).add(real.id)
  list = list.filter((x) => x !== w); save(); keep.set(draftKey(w), null)
  world.tasks.delete(w.id); world.tasks.set(real.id, w.name ? { ...real, title: w.name } : real)
  // A deleted task has no screen, so there its words would be out of sight.
  if (left.text || left.files.length) giveBack(real.deleted && !w.deleted ? 'new' : real.id, left.text, left.files)
  if ((left.more || left.files.length) && !real.deleted) say('Your message had started already. What you changed is in the box')
  if (real.deleted && !w.deleted) say('You deleted the task of this message, so it isn’t started again')
  became(w.id, real.id); s.fire(); sWorld.fire(); sAny.fire(); sTask(real.id).fire()
  if (w.name) void tell({ cmd: 'task.set', args: { task: real.id, title: w.name, setting: null, model: null, effort: null } })
  if (w.pinned) void tell({ cmd: 'task.pin', args: { task: real.id, pinned: true } })
  // Deleted at the very last moment.
  if (w.deleted) void tell({ cmd: 'task.delete', args: { task: real.id } })
}

// What the rest of the window asks about it. The engine doesn't know it.
early.f = (c: Call): Promise<Reply> | undefined => {
  const a = c.args as { task?: Id; chat?: Id } | undefined, id = a?.task ?? a?.chat
  if (!id || !isEarly(id)) return
  if (now.has(id) && a?.task) return ask({ ...c, args: { ...c.args, task: now.get(id)! } } as Call)
  const w = of(id), done: Reply = { is: 'done' }
  if (!w) return Promise.reject({ kind: 'other', text: 'This chat is gone', detail: null } satisfies Problem)
  const put = (x: Partial<Wait>): Promise<Reply> => { change(w, x); check(); return Promise.resolve({ is: 'task', task: taskOf(w) }) }
  switch (c.cmd) {
    case 'task.set': return put({ ...(c.args.title && { name: c.args.title }) })
    case 'task.pin': return put({ pinned: c.args.pinned })
    case 'task.delete': return put({ deleted: new Date().toISOString() })
    case 'task.bring_back': return put({ deleted: null })
    case 'task.place': return put({ project: c.args.project, works: c.args.works })
    case 'task.continue': openTask(taskOf(w)); return Promise.resolve(done)
    case 'chat.read': return Promise.resolve({ is: 'events', events: [], more: false })
    case 'git.look': return Promise.resolve(done)
    case 'task.files': return Promise.resolve({ is: 'files', files: [] } as unknown as Reply)
    default: return Promise.reject({ kind: 'other', text: `This chat starts when ${agentName(w.agent)} is ready`, detail: null } satisfies Problem)
  }
}
/// The engine gave everything anew: these stay in the list.
const back = () => {
  if (world.ready) for (const t of [...world.tasks.values()]) early.takes!(t)
  for (const w of list) world.tasks.set(w.id, taskOf(w))
}
/// The engine has a task of one that waits. At once, before anything draws the list: the change can come well before the answer.
early.takes = (t) => { const w = !isEarly(t.id) && t.send ? list.find((x) => x.send === t.send) : undefined; if (w) void become(w, t); return !!w }
hears.add((c) => { if (!c) { lists++; back() } })
sWorld.sub(check)
back()
// Savrion starts again: you are back in the chat you left.
if (list.length && view().at === 'new') reopen()
check()

// ---------- the chat

export function Early({ id }: { id: Id }) {
  useSignal(s); useSignal(sWorld)
  const w = of(id)
  // Only to where you type. A button would take the Enter that ended a rename, and begin the sign-in.
  useLayoutEffect(() => { act.focus = () => document.querySelector<HTMLElement>('.fr-w textarea')?.focus(); return () => { act.focus = undefined } }, [])
  if (!w) return <div className="chat"><div className="chat-mid loading" /></div>
  const g = going.get(id)
  // Kept at every key, like any other draft: also when you look elsewhere, and when the window closes.
  if (w.tried) return <Starting key={id} text={w.text} files={w.files} at={w.began ?? w.at} kind={w.agent} value={w} project={w.project} kept={w.follow} follow={{
    write: (t) => { w.follow = t; save() }, begin: () => { if (g) g.writing ??= new Promise((yes) => { g.end = yes }) }, end: () => { g?.end?.(); if (g) g.writing = g.end = undefined },
  }} />
  // Only once the engine has looked: right after it starts its list is empty.
  const a = world.all.find((x) => x.kind === w.agent), noAccount = !!a && !!w.account && !a.accounts?.some((x) => x.id === w.account), gone = world.ready && !!world.all.length && !looking(w.agent, world.all) && (!a || noAccount)
  const use = (agent: AgentKind, account = accountOf(agent, w.project)) => { change(w, { agent, account, model: null, effort: null, helper: undefined, problem: undefined }); check() }
  return <div className="chat" data-part="chat">
    <div className="chat-mid loading"><div className="scroll fr-w">{w.edit ? <Edit key={id} w={w} files={w.edit} /> : <>
      <div className="row r-me"><div className="me"><div className="bubble" dir="auto"><Chips files={w.files} />{w.text}</div></div></div>
      <div className="row fr-e"><B k="gho" h={26} icon="pencil" onClick={() => { keep.set(draftKey(w), w.text); change(w, { edit: [...w.files] }) }}>Edit message</B></div></>}</div></div>
    <div className="dock"><ToastSlot />{w.problem ? <div className="fr"><div className="fr-a" role="status">
      <span className="fr-l"><AgentLogo a={w.agent} z={20} /></span><span className="fr-t"><b>Your message didn’t go</b><small>{w.problem}</small></span>
      <span className="fr-x"><B k="pri" h={30} onClick={() => { change(w, { problem: undefined }); check() }}>Send again</B></span></div></div>
      : gone ? <Removed agent={w.agent} account={noAccount} use={use} /> : <AgentsAtStart key={w.agent} chosen={w.agent} account={w.account} waiting use={use} />}</div>
  </div>
}
/// Your message in its own place, to change it. It goes when you're done, never halfway.
function Edit({ w, files }: { w: Wait; files: string[] }) {
  const [text, setText] = useState(() => keep.get(draftKey(w), w.text)), el = useRef<HTMLTextAreaElement>(null), some = !!text.trim() || files.length > 0
  useEffect(() => { const e = el.current!; e.focus(); e.setSelectionRange(e.value.length, e.value.length) }, [])
  const end = (c: Partial<Wait>) => { keep.set(draftKey(w), null); change(w, { ...c, edit: null }); check() }
  const done = () => { if (some) end({ text: text.trim(), files }) }
  return <div className="row r-me"><div className="me"><div className="bubble fr-ed">
    <Chips files={files} remove={(f) => { change(w, { edit: files.filter((x) => x !== f) }); el.current?.focus() }} />
    <textarea ref={el} dir="auto" aria-label="Edit your message" value={text} onChange={(e) => { setText(e.target.value); keep.set(draftKey(w), e.target.value) }} onKeyDown={(e) => {
      if (e.nativeEvent.isComposing) return
      if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); done() } else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); end({}) }
    }} />
    <div className="fr-eb"><B k="gho" h={28} onClick={() => end({})}>Cancel</B><B k="pri" h={28} off={!some} onClick={done}>Save</B></div>
  </div></div></div>
}
