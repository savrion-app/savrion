import { Suspense, useEffect, useLayoutEffect, useState } from 'react'
import { scheduledVersion, useSchedule } from './schedule-loader'
import { readNewAgain, RecoveredStarts } from './start-recovery'
import type { Hold } from './prompt'
import type { Call, Problem } from './types'
import { tell, unanswered } from './ask'
import { type Also, type Choice, Composer, attachmentDestination, draftDestination, followStart, isReady, looking } from './composer'
import { Chips } from './files'
import { afterPlan, choseMode, lastChoice } from './first'
import { AgentLogo, B, Icon, Mark, Pick } from './kit/kit'
import { Planet, SendButton } from './kit/planet'
import { mic } from './mic'
import { icons as modeIcons } from './mode'
import { shownName } from './shown'
import { later, piece } from './part'
import { agentTells } from './paysay'
import { own as starts } from './starts'
import { agentName, agentPrefs, drop, elsewhere, isEarly, keep, modelOf, modelShort, shell, Signal, startEffort, useSignal, useWorld, world } from './store'
import { Timer } from './row-tools'
import { act, another, go, isLight, navigationRequest, say, screens, useUi, useView, view } from './ui'
import { accountOf, asAccount, type PickAccount } from './accounts'
import type { AgentInfo, AgentKind, Id, Project, Setting, WorksIn } from './types'
import { FolderPick, WorksPick } from './where'
import { atBranch, beginsAt, setBegins, setUsual, usually } from './works'
import { spotCall, spots } from './spots'

/// The start screen and Overview share the same draft, including its time. Undefined: no answer came, because Savrion
/// restarted. The task may have started all the same, so the message is kept aside as after a crash.
export async function startMessage(said: Extract<Call, { cmd: 'task.start' }>['args'], hold?: Hold | null) {
  let lost = false
  const args = atBranch(said)
  const own = (p: Problem) => { if (unanswered(p)) lost = true; else say(p.text, { bad: true }) }
  const r = await (async () => {
    if (spots.to && (hold || scheduledVersion() !== null)) { say('A message for later can only start on this computer. Choose this computer under the box, or send it now', { bad: true }); return null }
    if (!hold && scheduledVersion() === null) return tell(spotCall(args) ?? { cmd: 'task.start', args }, undefined, own)
    try {
      const call = await (await import('./schedule-review')).review(args, hold ?? null)
      if (call) return tell(call, undefined, own)
    } catch { say('Couldn’t open the review. Your message is still here', { bad: true }) }
    return null
  })()
  if (lost) say('Savrion restarted while it started this. Your message is kept under New task, so it isn’t sent twice')
  if (r?.is === 'task') setBegins(args.project, null)
  return lost ? undefined : r
}

/// One at a time: a second press while the folder window is open, or while the engine reads the folder, waits for the first.
let adding: Promise<Project | null> | null = null
export function addProject(): Promise<Project | null> {
  return (adding ??= (async () => {
    const folder = await shell()?.pickFolder()
    const r = folder ? await tell({ cmd: 'project.add', args: { folder } }) : null
    return r?.is === 'project' ? r.project : null
  })().finally(() => { adding = null }))
}


/// Once there is a project, the same three ways stay here: from the project menu of a new task.
const adding2 = { on: false, s: new Signal() }
export const openAdd = () => { adding2.on = true; adding2.s.fire() }
const AddDialog = later(() => import('./addproject'))
export function AddProject({ done }: { done: (p: Project) => void }) {
  useSignal(adding2.s)
  if (!adding2.on) return null
  const close = () => { adding2.on = false; adding2.s.fire(); setTimeout(() => act.focus?.()) }
  const took = (p: Project) => { close(); done(p) }
  return <Suspense fallback={null}><AddDialog took={took} close={close} /></Suspense>
}

/// What Claude Code and Codex have on this computer, asked once: at the very first start.
const Welcome = piece(() => import('./set-old').then((m) => m.Welcome))
/// The choice of how much agents may decide: only at the very first start, so it loads then. Its place is kept.
const FirstMode = piece<{ value?: Setting; set?: (s: Setting) => void }>(() => import('./firstmode').then((m) => m.FirstMode), () => <div className="first-m" aria-hidden style={{ minHeight: '30rem' }} />)

const NotReady = later(() => import('./notready').then((m) => ({ default: m.NotReady })))

/// Asking two agents at once: the line above the box, and the start of both.
const TwoLine = piece(() => import('./two').then((m) => m.TwoLine))
const Brings = piece(() => import('./brought').then((m) => m.BroughtLine))
const PayLine = piece(() => import('./pays').then((m) => m.PayLine))

const NoGit = later(() => import('./computer').then((m) => ({ default: m.NoGit })))

/// While Savrion is new to you: one line above the box when its agent needs you, and examples under the box.
type AgentsProps = { chosen: AgentKind; account: string }
const AgentsAtStart = piece<AgentsProps>(() => import('./firstrun').then((m) => m.AgentsAtStart))
// Its place is kept while its file is read, so the screen doesn't move when it comes.
const Examples = piece<{ project: string | null }>(() => import('./firstrun').then((m) => m.Examples), () => <div className="fr-ex" aria-hidden><i /><i /><i /></div>)

const hello = () => { const h = new Date().getHours(); return h < 5 ? 'Still up?' : h < 12 ? 'Good morning' : h < 18 ? 'Good afternoon' : 'Good evening' }

export function NewTask() {
  const [version, reset] = useState(0)
  useLayoutEffect(() => { const f = () => reset(n => n + 1); readNewAgain.f = f; return () => { if (readNewAgain.f === f) readNewAgain.f = undefined } }, [])
  // Only the box that asks for it: one that came after it keeps your words and your place in them.
  return <StartForm key={version} reset={() => reset(n => n === version ? n + 1 : n)} />
}
// A folder switch or reload is not a request for more access.
// Empty boxes still use the project's defaults. A deliberate mode pick wins.
function draftMode(prior: Setting | undefined, next: Setting): Setting {
  if (prior === 'plan_first' || next === 'plan_first') return 'plan_first'
  if (prior === 'ask_me' || next === 'ask_me') return 'ask_me'
  if (prior === 'automatic' || next === 'automatic') return 'automatic'
  return next
}
/// You go on typing after what stood there.
const atEnd = (e: HTMLTextAreaElement | null) => e?.setSelectionRange(e.value.length, e.value.length)
/// Already the chat it becomes: your message, the working line and a box to say more in.
/// `kept`: what you typed there before you looked elsewhere.
/// `value`, `project`: the choices it goes with. The buttons of the box stay where they were meanwhile, and work again in the chat.
export const Starting = ({ text, files, at, kind, kept, follow, value, project }: { value: Choice; project: Id; text: string; files: string[]; at: string; kind: AgentKind; kept?: string; follow: { write: (t: string) => void; begin: () => void; end: () => void } }) => <div className="chat" data-part="chat">
  <div className="chat-mid loading"><div className="row r-me"><div className="me"><div className="bubble" dir="auto"><Chips files={files} />{text}</div></div></div></div>
  <div className="dock"><div className="busy"><Mark s="work" /><span>Starting {agentName(kind)}</span><small><Timer from={at} /></small></div>
    <div className="box waits"><textarea ref={atEnd} autoFocus dir="auto" defaultValue={kept} aria-label="Follow-up draft" placeholder={`Say more while ${agentName(kind)} works`}
      onChange={e => follow.write(e.currentTarget.value)}
      onCompositionStart={() => follow.begin()}
      onCompositionEnd={e => { follow.write(e.currentTarget.value); follow.end() }}
      onBlur={() => follow.end()}
      onKeyDown={e => {
        if (e.key !== 'Enter' || e.nativeEvent.isComposing) return
        e.stopPropagation()
        if (!e.shiftKey) e.preventDefault()
      }} />
      <div className="box-r" inert>
        <span className="drop"><B k="gho" icon="plus" lab="Files, commands and more" data-plus /></span><span className="gap" />
        <span className="drop pk"><Pick className={value.setting === 'on_its_own' ? 'full' : undefined} lead={<AgentLogo a={value.agent} />}>{modelShort(value.agent, value.model, value.effort)}<i className="perm" aria-hidden><Icon n={modeIcons[value.setting]} z={14} /></i></Pick></span>
        {mic.can && <span className="drop mic"><B k="gho" icon="mic" lab="Speak your message" /></span>}
        <SendButton run={false} full={false} onClick={() => {}} /></div></div>
    <div className="box-u" inert>{world.projects.get(project) && <span title={world.projects.get(project)!.folder}><Icon n="folder" z={14} /><i>{shownName(world.projects.get(project)!.name)}</i></span>}</div>
  </div>
</div>
function StartForm({ reset }: { reset: () => void }) {
  useSchedule()
  const w = useWorld(), v = useView()
  useUi()
  // A draft keeps its folder, including an explicit No folder. The last project is only a suggestion for an empty box.
  const saved = draftDestination()
  const [pid, selectFolder] = useState(() => saved?.project ?? (v.at === 'new' && v.project !== undefined ? v.project : keep.get('project', ''))), [works, setWorks] = useState<Record<string, WorksIn>>(() => saved?.project && (saved.works === 'copy' || saved.works === 'folder') ? { [saved.project]: saved.works } : {})
  useEffect(() => { if (v.at === 'new' && v.project !== undefined && !draftDestination()) setPid(v.project) }, [v])
  useLayoutEffect(() => { drop.folder = (folder) => { void tell({ cmd: 'project.add', args: { folder } }).then((r) => { if (r?.is === 'project') setPid(r.project.id) }); return true }; return () => { drop.folder = undefined } }, [pid])
  // The very first time: no folder and no chat yet.
  // A message that waits for its agent isn't one yet.
  const p = w.projects.get(pid), made = [...w.tasks.values()].filter((t) => !t.deleted && !isEarly(t.id)), first = w.ready && !w.projects.size && !made.length
  // No task made here yet: chats brought over from Claude Code or Codex don't count.
  const intro = w.ready && made.every((t) => t.put?.from)
  const [greet, setGreet] = useState(() => !keep.get('greeted', false)), hi = first && greet
  const [once, setOnce] = useState(''), how = p ? works[p.id] ?? usually(p.id) ?? p.works ?? 'folder' : 'alone'
  useSignal(agentPrefs.s)
  const on = (a: AgentInfo) => !agentPrefs.off.includes(a.kind), agent = w.agents.find((a) => on(a) && a.version !== null && a.signed_in !== false) ?? w.agents.find((a) => on(a) && a.version !== null) ?? w.agents.find(on)
  const [chosen, setChoice] = useState<Choice>(() => lastChoice(agent?.kind ?? 'claude'))
  // The agents can come a moment after the window.
  // With the fake agent there (savrion --fake) the engine's first agent counts, and a choice from a normal start doesn't, nor the other way round.
  // A pick made here counts, also with the test agent there.
  const [picked, setPicked] = useState<'mode' | 'agent' | null>(null)
  // What you chose in the settings of this project counts until you pick something else here.
  useSignal(starts.s); const mine = p ? starts.of(p.id) : {}, fake = w.agents.some((a) => a.kind === 'fake'), fits = mine.agent && (mine.agent === 'fake') === fake
  const restored = saved?.project === pid && saved.fake === fake ? saved : null
  const preset = restored ?? (fits ? mine : null)
  const choice: Choice = picked ? chosen : { ...chosen, ...(preset?.agent && { agent: preset.agent, model: preset.model ?? null, effort: preset.effort ?? null }), setting: draftMode(saved?.setting, mine.setting ?? chosen.setting) }
  // A refresh may change the suggestion, but a draft for a chosen agent stays with that agent.
  const kept = (choice.agent === 'fake') === fake && w.agents.some((a) => a.kind === choice.agent && a.version !== null && on(a))
  // The engine still looks for the one you chose last, so another one doesn't take its place meanwhile. Nobody chose: one that is there does.
  const held = looking(choice.agent, w.all) && !agentPrefs.off.includes(choice.agent) && (!agent || agent.version === null || !!keep.get<Choice | null>('choice', null))
  const kind = picked === 'agent' || preset || kept || held || !agent ? choice.agent : agent.kind
  // Your message shows at once, while the engine starts the agent. If that fails, it's back in the box.
  const [sent, setSent] = useState<{ text: string; files: string[]; at: string; follow: ReturnType<typeof followStart> } | null>(null), found = w.agents.find((a) => a.kind === kind)
  // Which account, when an agent has more than one. A choice here is for this task: the project has its own.
  const [acc, setAcc] = useState<Partial<Record<AgentKind, Id>>>({})
  useLayoutEffect(() => { if (!sent) return; another.f = reset; return () => { if (another.f === reset) another.f = undefined; sent.follow.end() } }, [sent])
  function setPid(id: Id) {
    if (id === pid) return
    // The box saves on layout, so change the account and project in the same render.
    selectFolder(id)
    // A folder's defaults must not send an attached file to a different account.
    const owner = attachmentDestination()
    if (owner) {
      setAcc({ [owner.agent]: owner.account })
      setChoice({ agent: owner.agent, model: owner.model, effort: owner.effort, setting: draftMode(owner.setting, starts.of(id).setting ?? now.setting) })
      setPicked('agent')
      return
    }
    setAcc({})
    if (Object.keys(starts.of(id)).length) setPicked(null)
  }
  const accounts: PickAccount = {
    of: (k) => acc[k] ?? (restored?.agent === k ? restored.account : accountOf(k, p?.id)),
    set: (k, id) => {
      setAcc({ ...acc, [k]: id })
      const keepModel = k === kind && found && asAccount(found, id).models.some((m) => m.id === now.model)
      change({ agent: k, model: keepModel ? now.model : null })
    },
  }
  const account = accounts.of(kind), info = found && asAccount(found, account)
  const pick = (id: string | null) => modelOf(kind, id, info?.models)
  const wanted = choice.agent === kind ? choice.model : null, selected = pick(wanted)
  const missingModel = wanted && !selected && (picked === 'agent' || preset)
  // Without a pick of its own, the model chosen in Settings for this agent, before the agent's default.
  const m = (wanted ? selected : undefined) ?? pick(agentPrefs.model[kind] ?? null) ?? pick(null)
  const missingAccount = !!account && !info?.account
  const bad = info && (info.version === null || info.signed_in === false) ? info : undefined
  // An account can temporarily show the usual account’s models. Don't save those over a draft.
  const restoring = restored?.agent === kind && restored.account === account && restored.model === wanted
  const missingEffort = restoring && selected && choice.effort && !selected.efforts.includes(choice.effort)
  const waiting = restoring && (!info || missingAccount || bad)
  const now: Choice = missingModel || missingEffort || waiting ? choice : { agent: kind, model: m?.id ?? null, effort: choice.effort && m?.efforts.includes(choice.effort) ? choice.effort : startEffort(kind, m), setting: choice.setting }
  // Send without being signed in: the card above the box says it, not a message that lies over the choice below.
  const [pressed, setPressed] = useState(0)
  const finding = !!w.all.length && looking(kind, w.all), looks = `Savrion still looks for ${agentName(kind)}. Your message stays here.`
  const unavailable = w.ready && pid && !p ? 'This project is unavailable. Choose a folder or No folder.'
    : finding ? pressed ? looks : null
    : !w.agents.length ? pressed ? 'No agents are ready yet. Your message stays here.' : null
    : !info || !on(info) ? `${agentName(kind)} is unavailable. Choose another agent in the model menu.`
    : missingAccount ? 'This account is unavailable. Choose again in the model menu.'
    : missingModel && !bad ? 'This model is unavailable. Choose another model.'
    : missingEffort && !bad ? 'This effort is unavailable. Choose a model or effort again.' : null
  const change = (c: Partial<Choice>) => { const n = { ...now, ...c }; setPicked(c.setting ? picked ?? 'mode' : 'agent'); setChoice(n); keep.set('choice', n); if (c.setting) choseMode(c.setting) }
  // A second agent for the same message. Only while it can work, and isn't the first one again.
  const [second, setSecond] = useState<Also | null>(null), sa = second && w.agents.find((a) => a.kind === second.agent)
  const also = sa && isReady(asAccount(sa, accounts.of(sa.kind))) && (second.agent !== now.agent || second.model !== now.model) ? second : null
  const choose = (c: Partial<Choice>) => {
    // When the last extra account disappears, picking a model explicitly chooses the usual account.
    if (missingAccount && c.agent === kind) setAcc({ ...acc, [kind]: '' })
    // The effort goes for both, where the second has it.
    if (c.effort && !c.agent && c.model === undefined && also && sa && modelOf(also.agent, also.model, sa.models)?.efforts.includes(c.effort)) setSecond({ ...also, effort: c.effort })
    change(c)
  }
  // Only before bringing chats over. At the first start itself the box has the one control, and a line under it says what it means.
  const mode = first && <FirstMode value={now.setting} set={(setting) => change({ setting })} />
  if (hi) return <Welcome mode={mode} setting={now.setting} done={(id) => { keep.set('greeted', true); setGreet(false); if (id) setPid(id); setTimeout(() => act.focus?.()) }} />
  // Already the chat it becomes: your message where it stays, at the top, and the box and its working line where they will be.
  // So nothing moves when the task is there and the real chat takes over.
  if (sent) return <Starting key="sent" {...sent} kind={kind} value={now} project={p?.id ?? ''} />
  return (<>
    <div className="start" data-part="chat">
      <div className="sky low" aria-hidden><div><Planet id="st" w={3600} h={420} top={300} R={1500} k={2} light={isLight()} /></div></div>
      <div className={intro ? 'start-in fr-in' : 'start-in'}>
        {/* The box stands in the same place from the first frame. What comes above it, also later, grows upwards from it. */}
        <div className="start-top">
          <h1>{first ? 'What do you want to work on?' : hello()}</h1>
          {unavailable ? <div className="first-r warn" role="status"><span><b>{unavailable}</b></span></div> : bad && !(intro && w.all.some((a) => a.kind === bad.kind)) && <Suspense fallback={null}><NotReady a={bad} pressed={pressed} /></Suspense>}
          {/* Git is for projects: at the first start without a folder it waits until you choose one, so one thing asks at a time. */}
          {w.git && !(intro && !p) && <Suspense fallback={null}><NoGit /></Suspense>}
          {also && <TwoLine first={now} also={also} project={p} works={how} drop={() => setSecond(null)} />}{p && <Brings project={p.id} />}{info && agentTells(info) && <PayLine a={info} />}
          {/* Last, right on the box: the one line for the agent of the box, while it needs you. */}
          {intro && <AgentsAtStart chosen={kind} account={account} />}
        </div>
        {/* The box is in the same place in the window as in a chat, and as wide, so nothing jumps when the chat opens. */}
        <Composer key="new" id="new" unavailable={finding && intro ? !!unavailable && unavailable !== looks : !info || !!unavailable || (!!bad && !intro)} unready={!!bad || finding} project={p?.id} draftProject={pid} draftWorks={how} label={p ? `New task in ${p.name}` : 'New chat'} hint={also ? 'Message both' : p ? `What should change in ${p.name}?` : 'Ask anything, or say what to make'} run={false} value={now} fixed={false} set={choose} accounts={accounts} also={[also, setSecond]} down
          lead={<FolderPick p={p} set={setPid} />} under={<WorksPick agent={kind} p={p} works={how} set={(x) => { if (p) setWorks({ ...works, [p.id]: x }); setOnce('') }} once={() => { if (p) { setWorks({ ...works, [p.id]: 'copy' }); setOnce(p.id) } }} />}
          send={async (text, files, _when, _late, hold, helper, send) => {
            // Nothing is sent that surely fails. It stays in the box until you're signed in.
            // At the first start it becomes a chat at once, which goes by itself when its agent is ready (early.tsx).
            if (intro && (bad || finding) && (!unavailable || unavailable === looks) && !hold && !also && !spots.to) {
              const { wait } = await import('./early')
              return wait({ text, files, helper, send: send!, project: p?.id ?? '', works: how, from: beginsAt(p?.id, how), after: afterPlan(mine.setting), ...now, account })
            }
            if (!info || unavailable || bad) { setPressed((n) => n + 1); return false }
            if (also) {
              const args = { ...(helper && { subagent_model: helper }), ...(send && { send }), project: p?.id ?? '', text, files, ...now, account, after_plan: afterPlan(mine.setting), works: hold || scheduledVersion() !== null ? how : p ? works[p.id] ?? usually(p.id) ?? null : 'alone' }, request = navigationRequest()
              const ok = await (await import('./two')).startTwo(args, { ...also, account: accounts.of(also.agent) ?? null }, hold, () => view() === v && v.at === 'new' && request === navigationRequest())
              if (ok === true) { if (p) setUsual(p.id, once === p.id ? 'folder' : null); setSecond(null) }
              return ok
            }
            const follow = !hold && scheduledVersion() === null ? followStart() : null
            if (follow) setSent({ text, files, at: new Date().toISOString(), follow })
            const request = navigationRequest()
            const r = await startMessage({ ...(helper && { subagent_model: helper }), ...(send && { send }), project: p?.id ?? '', text, files, ...now, account, after_plan: afterPlan(mine.setting), works: hold || scheduledVersion() !== null ? how : p ? works[p.id] ?? usually(p.id) ?? null : 'alone' }, hold)
            const current = () => view() === v && v.at === 'new' && request === navigationRequest()
            if (r?.is !== 'task' && follow?.composing) await follow.composing
            const replaced = follow?.finish(r?.is === 'task' ? r.task.id : undefined)
            if (r?.is !== 'task') {
              // Read a different draft and its own destination only after the old send settles.
              if (replaced) setTimeout(reset)
              else setSent(null)
              return r === undefined ? 'unsure' : false
            }
            if (p) setUsual(p.id, once === p.id ? 'folder' : null)
            keep.set('project', p?.id ?? ''); world.tasks.has(r.task.id) || world.tasks.set(r.task.id, r.task)
            // Starting can take a moment. If you opened something else in the meantime, you stay there.
            // Retire the sent prompt now. Keep the follow-up editor bound to the
            // acknowledged task while its controls and any input method finish.
            const open = async () => {
              const next = { at: 'chat' as const, task: r.task.id }
              if (follow && current() && !elsewhere(next.task)) await screens.wait?.(next)?.catch(() => undefined)
              if (follow?.composing) await follow.composing
              if (current() && !elsewhere(next.task)) go(next)
              else setSent(s => s?.follow === follow ? null : s)
            }
            void open()
            return true
          }} />
        <Examples project={p ? p.name : null} />
        {/* Last, so that nothing above it moves when it comes. */}
        <RecoveredStarts />
      </div>
      <AddProject done={(x) => setPid(x.id)} />
    </div>
  </>)
}
