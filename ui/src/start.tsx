import { lazy, Suspense, useEffect, useLayoutEffect, useState } from 'react'
import { tell } from './ask'
import { type Choice, Composer, draftDestination } from './composer'
import { Chips } from './files'
import { afterPlan, choseMode, FirstMode, lastChoice, ModeLine } from './first'
import { Mark } from './kit/kit'
import { Planet } from './kit/planet'
import { piece } from './part'
import { agentTells } from './paysay'
import { own as starts } from './starts'
import { agentName, agentPrefs, drop, keep, modelOf, shell, Signal, useSignal, useWorld, world } from './store'
import { Timer } from './rowview'
import { act, go, isLight, useUi, useView, view } from './ui'
import { accountOf, asAccount, type PickAccount } from './accounts'
import type { AgentInfo, AgentKind, Id, Project, WorksIn } from './types'
import { FirstWays, FolderPick, WorksPick } from './where'
import { setUsual, usually } from './works'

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
const AddDialog = lazy(() => import('./addproject'))
export function AddProject({ done }: { done: (p: Project) => void }) {
  useSignal(adding2.s)
  if (!adding2.on) return null
  const close = () => { adding2.on = false; adding2.s.fire(); setTimeout(() => act.focus?.()) }
  const took = (p: Project) => { close(); done(p) }
  return <Suspense fallback={null}><AddDialog took={took} close={close} /></Suspense>
}

/// What Claude Code and Codex have on this computer, asked once: at the very first start.
const Welcome = piece(() => import('./set-old').then((m) => m.Welcome))

const NotReady = lazy(() => import('./notready').then((m) => ({ default: m.NotReady })))

const Brings = piece(() => import('./brought').then((m) => m.BroughtLine))
const PayLine = piece(() => import('./pays').then((m) => m.PayLine))

const NoGit = lazy(() => import('./computer').then((m) => ({ default: m.NoGit })))

const hello = () => { const h = new Date().getHours(); return h < 5 ? 'Still up?' : h < 12 ? 'Good morning' : h < 18 ? 'Good afternoon' : 'Good evening' }

export function NewTask() {
  const w = useWorld(), v = useView()
  useUi()
  // A draft keeps its folder, including an explicit No folder. The last project is only a suggestion for an empty box.
  const saved = draftDestination()
  const [pid, selectFolder] = useState(() => saved?.project ?? (v.at === 'new' && v.project !== undefined ? v.project : keep.get('project', ''))), [works, setWorks] = useState<Record<string, WorksIn>>({})
  useEffect(() => { if (v.at === 'new' && v.project !== undefined && !draftDestination()) setPid(v.project) }, [v])
  useLayoutEffect(() => { drop.folder = (folder) => { void tell({ cmd: 'project.add', args: { folder } }).then((r) => { if (r?.is === 'project') setPid(r.project.id) }); return true }; return () => { drop.folder = undefined } }, [pid])
  // The very first time: no folder and no chat yet.
  const p = w.projects.get(pid), first = w.ready && !w.projects.size && ![...w.tasks.values()].some((t) => !t.deleted)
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
  const choice: Choice = picked ? chosen : { ...chosen, ...(preset?.agent && { agent: preset.agent, model: preset.model ?? null, effort: preset.effort ?? null }), ...(mine.setting && { setting: mine.setting }) }
  // A refresh may change the suggestion, but a draft for a chosen agent stays with that agent.
  const kept = (choice.agent === 'fake') === fake && w.agents.some((a) => a.kind === choice.agent && a.version !== null && on(a))
  const kind = picked === 'agent' || preset || kept || !agent ? choice.agent : agent.kind
  // Your message shows at once, while the engine starts the agent. If that fails, it's back in the box.
  const [sent, setSent] = useState<{ text: string; files: string[]; at: string } | null>(null), found = w.agents.find((a) => a.kind === kind)
  // Which account, when an agent has more than one. A choice here is for this task: the project has its own.
  const [acc, setAcc] = useState<Partial<Record<AgentKind, Id>>>({})
  function setPid(id: Id) {
    if (id === pid) return
    // The box saves on layout, so change the account and project in the same render.
    selectFolder(id)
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
  const m = selected ?? pick(agentPrefs.model[kind] ?? null) ?? pick(null)
  const now: Choice = missingModel ? choice : { agent: kind, model: m?.id ?? null, effort: choice.effort && m?.efforts.includes(choice.effort) ? choice.effort : m ? (m.efforts.includes('high') ? 'high' : m.efforts[0] ?? null) : null, setting: choice.setting }
  // Send without being signed in: the card above the box says it, not a message that lies over the choice below.
  const [pressed, setPressed] = useState(0)
  const missingAccount = !!account && !info?.account
  const bad = info && (info.version === null || info.signed_in === false) ? info : undefined
  const unavailable = w.ready && pid && !p ? 'This project is unavailable. Choose a folder or No folder.'
    : !w.agents.length ? pressed ? 'No agents are ready yet. Your message stays here.' : null
    : !info || !on(info) ? `${agentName(kind)} is unavailable. Choose another agent in the model menu.`
    : missingAccount ? 'This account is unavailable. Choose again in the model menu.'
    : missingModel && !bad ? 'This model is unavailable. Choose another model.' : null
  const change = (c: Partial<Choice>) => { const n = { ...now, ...c }; setPicked(c.setting ? picked ?? 'mode' : 'agent'); setChoice(n); keep.set('choice', n); if (c.setting) choseMode(c.setting) }
  const choose = (c: Partial<Choice>) => {
    // When the last extra account disappears, picking a model explicitly chooses the usual account.
    if (missingAccount && c.agent === kind) setAcc({ ...acc, [kind]: '' })
    change(c)
  }
  const mode = first && <FirstMode value={now.setting} set={(setting) => change({ setting })} />
  if (hi) return <Welcome mode={mode} setting={now.setting} done={(id) => { keep.set('greeted', true); setGreet(false); if (id) setPid(id); setTimeout(() => act.focus?.()) }} />
  if (sent) return <div key="sent" className="chat" data-part="chat">
    <div className="chat-mid loading"><div className="row r-me"><div className="me"><div className="bubble" dir="auto"><Chips files={sent.files} />{sent.text}</div></div></div></div>
    <div className="dock"><div className="busy"><Mark s="work" /><span>Starting {agentName(kind)}</span><small><Timer from={sent.at} /></small></div><div className="box waits" aria-hidden><p>Message {agentName(kind)}</p></div></div>
  </div>
  return (
    <div className="start" data-part="chat">
      <div className="sky low" aria-hidden><div><Planet id="st" w={3600} h={420} top={300} R={1500} k={2} light={isLight()} /></div></div>
      <div className="start-in">
        <h1>{first ? 'What do you want to work on?' : hello()}</h1>
        {mode}
        {unavailable ? <div className="first-r warn" role="status"><span><b>{unavailable}</b></span></div> : bad && <Suspense fallback={null}><NotReady a={bad} pressed={pressed} /></Suspense>}
        {w.git && <Suspense fallback={null}><NoGit /></Suspense>}
        {/* The box is in the same place in the window as in a chat, and as wide, so nothing jumps when the chat opens. */}
        <Composer key="new" id="new" project={p?.id} draftProject={pid} label={p ? `New task in ${p.name}` : 'New chat'} hint={p ? `What should change in ${p.name}?` : 'Ask anything, or say what to make'} run={false} value={now} fixed={false} set={choose} accounts={accounts} down above={<>{p && <Brings project={p.id} />}{info && agentTells(info) ? <PayLine a={info} /> : first || mine.setting ? undefined : <ModeLine setting={now.setting} />}</>}
          lead={<FolderPick p={p} set={setPid} />}
          send={async (text, files) => {
            // Nothing is sent that surely fails. It stays in the box until you're signed in.
            if (!info || unavailable || bad) { setPressed((n) => n + 1); return false }
            setSent({ text, files, at: new Date().toISOString() })
            const r = await tell({ cmd: 'task.start', args: { project: p?.id ?? '', text, files, ...now, account, after_plan: afterPlan(mine.setting), works: p ? works[p.id] ?? usually(p.id) ?? null : 'alone' } })
            if (r?.is !== 'task') { setSent(null); return false }
            if (p) setUsual(p.id, once === p.id ? 'folder' : null)
            keep.set('project', p?.id ?? ''); world.tasks.has(r.task.id) || world.tasks.set(r.task.id, r.task)
            // Starting can take a moment. If you opened something else in the meantime, you stay there.
            if (view().at === 'new') go({ at: 'chat', task: r.task.id })
            return true
          }} />
        {p && <WorksPick works={how} set={(x) => { setWorks({ ...works, [p.id]: x }); setOnce('') }} project={p.id} once={() => { setWorks({ ...works, [p.id]: 'copy' }); setOnce(p.id) }} />}
        {first && <FirstWays set={setPid} />}
      </div>
      <AddProject done={(x) => setPid(x.id)} />
    </div>
  )
}
