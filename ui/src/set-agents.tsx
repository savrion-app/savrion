import { behind, others, UpdateIt } from './agent-update'
import { useEffect, useRef, useState } from 'react'
import { tell } from './ask'
import { howToSetUp, isReady, notThere } from './composer'
import { AgentLogo, B, BrandLogo, Icon, Mark, Menu } from './kit/kit'
import { copy } from './md'
import { SignHow } from './signs'
import { Block, Switch } from './setkit'
import { curatedIds, shownAgents } from './curated'
import { agentName, agentPrefs, ask, keep, modelOf, shell, useSignal, useWorld } from './store'
import type { AgentInfo, KnownAgent, Problem } from './types'
import { say } from './ui'
import './set-agents.css'

/// Settings, Agents: OpenCode, and any other agent that speaks the Agent Client Protocol. Only you can add one.

const OPENCODE = { id: 'opencode', name: 'OpenCode', get: 'npm i -g opencode-ai@latest', link: 'https://opencode.ai/docs' }
/// Starting one can take up to 2 minutes, because it may have to get or unpack something first. So the words move on, and the
/// engine always ends it with a result: on, or why it doesn't work.
function Trying() {
  const [n, setN] = useState(0)
  useEffect(() => { const a = setTimeout(() => setN(1), 4000), b = setTimeout(() => setN(2), 30_000); return () => { clearTimeout(a); clearTimeout(b) } }, [])
  return <span role="status" className="not"><Mark s="work" />{['Trying it', 'Still starting. The first time can take a minute', 'No answer yet. Savrion stops trying by itself after a few minutes'][n]}</span>
}
/// Before Savrion said which agents it knows. The same names and commands.
const starting: KnownAgent[] = ([
  ['copilot', 'Copilot CLI', 'copilot --acp --stdio'],
  ['antigravity', 'Antigravity', 'agy acp'],
  ['kiro', 'Kiro CLI', 'kiro-cli acp'],
  ['grok', 'Grok Build', 'grok agent stdio'],
  ['gemini', 'Gemini CLI', 'gemini --acp'],
] as const).map(([id, name, command]) => ({ id, name, command, found: false, asks: 'unconfirmed', get: null, sign_in: '', link: '' }))
const legacy = new Set(['gemini', 'cursor'])
const says = (a: AgentInfo) => (a.kind === 'opencode' ? 'Its models and keys stay in OpenCode' : a.acp!.asks_first ? 'It asks before each step' : 'It can do a step without asking first')
const asksText = (k: KnownAgent) => (k.asks === 'yes' ? 'Asks before each step' : k.asks === 'no' ? 'Acts without asking' : 'It can do a step without asking first')

function One({ a, check }: { a: AgentInfo; check: () => void }) {
  useSignal(agentPrefs.s)
  const [menu, setMenu] = useState<'model' | 'more' | null>(null), [wait, setWait] = useState(false), name = agentName(a.kind), { on, command, trouble } = a.acp!, own = command !== null
  // It ran, but gave no reason that Savrion could read: often it waits for a sign-in or asks something first.
  const mute = !!a.acp?.command && /^It (started, but|stopped right after)/.test(trouble ?? '')
  const ok = on && !trouble && isReady(a), again = async () => { setWait(true); await tell({ cmd: 'agents.check', args: {} }); setWait(false) }, cur = ok ? modelOf(a.kind, agentPrefs.model[a.kind] ?? null) ?? modelOf(a.kind, null) : undefined
  const turn = async (to: boolean) => { setWait(true); await tell({ cmd: 'agent.switch', args: { agent: a.kind, on: to } }); setWait(false) }
  const pick = (id: string) => {
    agentPrefs.set({ model: { ...agentPrefs.model, [a.kind]: id } })
    const c = keep.get<{ agent: string } | null>('choice', null); if (c?.agent === a.kind) keep.set('choice', { ...c, model: null, effort: null })
  }
  const remove = async () => { if (await tell({ cmd: 'agent.remove', args: { agent: a.kind } })) say(`${name} is off the list`, { undo: () => void tell({ cmd: 'agent.add', args: { name, command: command! } }) }) }
  const state = wait ? <Trying /> : !on ? <span>{own ? 'Off' : 'Found on this computer'}</span> : ok ? <span>{says(a)}</span> : <span className="not"><Mark s="warn" />{notThere(a)}</span>
  return <>
    <div className={`agent ag one${on ? '' : ' off'}`} data-agent={a.kind}><AgentLogo a={a.kind} z={20} /><span><b>{name}</b>{a.version && <i>{a.version}</i>}</span>
      {state}
      {cur ? <span className="drop down"><B k="gho" aria-label={`Model for new tasks, ${cur.name}`} aria-haspopup="menu" aria-expanded={menu === 'model'} data-opens={menu === 'model' ? 'on' : undefined} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setMenu(menu === 'model' ? null : 'model')}>{cur.name}</B>
        {menu === 'model' && <Menu className="end" label="Model for new tasks" head={<div className="menu-h">For new tasks</div>} close={() => setMenu(null)} items={a.models.map((m) => ({ t: m.name, radio: true, on: m.id === cur.id, do: () => pick(m.id) }))} />}</span> : <span />}
      {/* Off and not added by you: nothing to do here but turn it on, like a found agent. */}
      {on || own ? <span className="drop down"><B k="gho" icon="ellipsis" lab={`More for ${name}`} aria-haspopup="menu" aria-expanded={menu === 'more'} onClick={() => setMenu(menu === 'more' ? null : 'more')} />
        {menu === 'more' && <Menu className="end" label={`More for ${name}`} close={() => setMenu(null)} items={[{ t: 'Check again', icon: 'refresh-cw', do: check }, ...(own ? [{ t: 'Copy its command', icon: 'copy' as const, do: () => copy(command) }, { t: 'Take it off the list', icon: 'trash' as const, do: () => void remove() }] : [])]} />}</span> : <span />}
      {a.found || own ? <Switch label={`Use ${name}`} on={on} set={(to) => void turn(to)} /> : <span />}</div>
    {wait ? null : on && a.signed_in === false ? <div className="agent-more"><span><SignHow a={a} /></span><B h={28} icon="refresh-cw" onClick={() => void again()}>Check again</B></div>
      : on && !ok ? <div className="agent-more way"><span>{trouble ?? howToSetUp(a)}{mute && ' Start it once in a terminal: there it says why.'}</span>{mute && <B h={28} icon="copy" title={a.acp!.command!} onClick={() => copy(a.acp!.command!)}>Copy command</B>}<B h={28} icon="refresh-cw" onClick={() => void again()}>Check again</B></div>
      : a.old && <div className="agent-more"><span>{name} {a.version} is older than what Savrion was tried with. Its own command to update is <code>{a.old}</code>.</span><UpdateIt a={a} h={28} /></div>}
    {on && ok && !a.old && behind(a) && <div className="agent-more"><span>{behind(a)} {others(a.kind)}</span><UpdateIt a={a} h={28} /></div>}
  </>
}

/// One that Savrion knows and found on this computer, and that isn't in the list yet. Turn on adds it with its own command.
function Found({ k }: { k: KnownAgent }) {
  const [wait, setWait] = useState(false), [bad, setBad] = useState('')
  const turn = async () => {
    setWait(true); setBad('')
    try {
      const r = await ask({ cmd: 'agent.add', args: { name: k.name, command: k.command } }), a = r.is === 'agents' ? r.agents.find((x) => x.acp?.preset === k.id) : undefined
      if (a && (!a.acp?.on || a.acp.trouble || !isReady(a))) say(`${k.name} doesn’t work yet. Its row says why`, { bad: true })
      else if (a) say(`${k.name} is on`)
    } catch (p) { setBad((p as Problem).text) }
    setWait(false)
  }
  return <>
    <div className="agent ag one off found" data-known={k.id}><BrandLogo id={k.id} z={20} /><span><b>{k.name}</b></span>
      {wait ? <Trying /> : <span title={`${asksText(k)}. ${k.command}`}>Found on this computer</span>}
      <span className="ag-sw" title={`Starts it as you to check it. ${k.sign_in}`}><Switch label={`Turn on ${k.name}`} on={wait} set={() => { if (!wait) void turn() }} /></span></div>
    {bad && <div className="agent-more"><span role="alert" className="not"><Mark s="warn" />{bad}</span></div>}
  </>
}

/// Looks again, and says beside it how that went: the words at the top of the page are out of sight here.
export function CheckB({ check }: { check: () => Promise<void> }) {
  const [is, setIs] = useState<'' | 'on' | 'same'>(''), here = useRef(true)
  useEffect(() => { here.current = true; return () => { here.current = false } }, [])
  return <>{is === 'same' && <small role="status">No change yet</small>}<B h={28} icon="refresh-cw" off={is === 'on'} onClick={() => { setIs('on'); void check().finally(() => { if (here.current) setIs('same') }) }}>{is === 'on' ? 'Checking' : 'Check again'}</B></>
}

/// A curated agent that isn't on this computer. The same for each: Get it opens one line under it with what to do.
function Missing({ k, check }: { k: Pick<KnownAgent, 'id' | 'name' | 'get' | 'link'>; check: () => Promise<void> }) {
  const [open, setOpen] = useState(false), page = () => shell()?.openUrl(k.link)
  return <><div className="agent ag one missing" data-known={k.id}>{k.id === 'opencode' ? <AgentLogo a="opencode" z={20} /> : <BrandLogo id={k.id} z={20} />}<span><b>{k.name}</b></span><span>Not on this computer</span>
    <B aria-expanded={open} aria-label={`Get it: ${k.name}`} onClick={() => setOpen(!open)}>Get it</B></div>
    {open && <div className="agent-more get">{k.get ? <><span>Paste <code>{k.get}</code> in a terminal, or follow <button type="button" className="a" onClick={page}>its instructions</button>.</span><B h={28} icon="copy" onClick={() => copy(k.get!)}>Copy</B></>
      : <><span>Its page says how to install it on this computer.</span><B h={28} icon="external-link" onClick={page}>Open its page</B></>}
      <CheckB check={check} /></div>}</>
}

function Add({ known, close }: { known: KnownAgent[]; close: () => void }) {
  const [name, setName] = useState(''), [command, setCommand] = useState(''), [bad, setBad] = useState(''), [wait, setWait] = useState(false), [q, setQ] = useState(''), first = useRef<HTMLInputElement>(null), can = !!name.trim() && !!command.trim() && !wait
  const f = q.trim().toLowerCase(), list = f ? known.filter((k) => k.name.toLowerCase().includes(f) || k.command.includes(f)) : known
  const picked = known.find((x) => x.name === name && x.command === command)
  useEffect(() => first.current?.focus(), [])
  const send = async () => {
    if (!can) return
    setWait(true); setBad('')
    try {
      const r = await ask({ cmd: 'agent.add', args: { name: name.trim(), command: command.trim() } }), a = r.is === 'agents' ? r.agents.find((x) => x.acp?.name.toLowerCase() === name.trim().replace(/\s+/g, ' ').toLowerCase()) : undefined
      if (!a) say(`Savrion couldn’t confirm that ${name.trim()} was added. Check the list.`, { bad: true })
      else if (!a.acp?.on || a.acp.trouble || !isReady(a)) say(`${name.trim()} is in the list, but it doesn’t work yet`)
      else say(`Added ${name.trim()}`)
      close()
    } catch (p) { setBad((p as Problem).text); setWait(false) }
  }
  // The search sits above the form, so the form's own fields stay its first ones.
  return <><div className="agent-add-h"><p>Choose one to fill in the fields below. Install it and sign in with it first. Goose, Qwen Code, Kimi Code, Mistral Vibe, Cline and Aider passed our tests on Windows and Linux. The others are experimental.</p>
      <input type="search" className="agent-q" value={q} placeholder={`Search ${known.length} agents`} aria-label="Search the presets" spellCheck={false} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape' && !wait) { e.stopPropagation(); if (q) setQ(''); else close() } }} /></div>
  <form className="agent-add" aria-label="Add an agent" onSubmit={(e) => e.preventDefault()} onKeyDown={(e) => { if (e.key === 'Escape' && !wait) { e.stopPropagation(); close() } }}>
    <div role="group" aria-label="Known agents" className="agent-presets">{!list.length && <small>None has that name. Fill in its command below.</small>}{list.map((k) =>
      <B key={k.id} off={wait} after={k.found ? <small>found</small> : undefined} aria-pressed={name === k.name && command === k.command} onClick={() => { setName(k.name); setCommand(k.command); setBad('') }}><BrandLogo id={k.id} z={14} />{k.name}{legacy.has(k.id) && ' (legacy)'}</B>)}</div>
    {picked?.link && <div className="agent-get"><span>{picked.get ? <>{picked.found ? 'It’s on this computer.' : <>Get it with <code>{picked.get}</code>.</>} </> : picked.found ? 'It’s on this computer. ' : ''}{picked.sign_in}{picked.asks === 'no' && ' It acts without asking, so Savrion can’t hold most of its edits.'}</span>
      <B h={28} k="gho" icon="external-link" onClick={() => shell()?.openUrl(picked.link)}>Its instructions</B></div>}
    <label><span>Name</span><input ref={first} type="text" value={name} maxLength={60} autoComplete="off" spellCheck={false} placeholder="Gemini" onChange={(e) => setName(e.target.value)} /></label>
    <label><span>Command</span><input type="text" className="mono" value={command} autoComplete="off" spellCheck={false} aria-invalid={!!bad} placeholder="gemini --acp" onChange={(e) => { setCommand(e.target.value); setBad('') }} /></label>
    <p><b>Add it</b> saves the command and starts the program as you. It can use your files without asking. Only add agents you trust. Keep keys out of the command.</p>
    {bad && <p role="alert" className="bad"><Mark s="warn" />{bad}</p>}
    <div><B k="pri" off={!can} onClick={() => void send()}>{wait ? 'Trying it' : 'Add it'}</B><B k="gho" off={wait} onClick={close}>Cancel</B>{wait && <small role="status">The first start can take a minute</small>}</div>
    <details className="agent-how"><summary>Local models, your own command, and what Add it does</summary>
      <p>For local models, start Ollama or LM Studio, choose a model in OpenCode, then turn on OpenCode.</p>
      <p>Any agent that speaks ACP works with its command. For Goose CLI, put the full path to its program in double quotes followed by <code> acp</code>. The desktop app has the same file name.</p>
      <p>Agents keep their own sign-ins and keys. Their commands can run during startup checks. Turning one off blocks new messages; Stop ends work in progress.</p></details>
  </form></>
}

export function More({ check }: { check: () => Promise<void> }) {
  const world = useWorld(), all = world.all.filter((a) => a.acp), [add, setAdd] = useState(false), [others, setOthers] = useState(false), [known, setKnown] = useState<KnownAgent[] | null>(null)
  // Looked for again whenever the list of agents changes, so also after Check again. It only looks on the disk.
  useEffect(() => { let live = true; ask({ cmd: 'agents.known', args: {} }).then((r) => { if (live && r.is === 'known') setKnown(r.agents) }, () => {}); return () => { live = false } }, [world.all])
  const added = new Set(all.map((a) => a.acp?.preset).filter(Boolean))
  // Up front, in a fixed order: the curated agents, whether they are added, found or not here yet, then every agent that you added.
  const isAdded = (id: string) => all.find((a) => a.acp?.preset === id || a.kind === `acp:${id}`)
  const mine = shownAgents(all, (a) => !!a.acp?.on || a.acp?.command !== null).filter((a) => !curatedIds.some((id) => isAdded(id) === a) && a.kind !== 'opencode')
  const rows = [...curatedIds.map((id) => { const a = isAdded(id), k = known?.find((x) => x.id === id); return a ? <One key={id} a={a} check={check} /> : k ? (k.found ? <Found key={id} k={k} /> : <Missing key={id} k={k} check={check} />) : null }),
    ...all.filter((a) => a.kind === 'opencode').map((a) => (a.found ? <One key={a.kind} a={a} check={check} /> : <Missing key={a.kind} k={OPENCODE} check={check} />)), ...mine.map((a) => <One key={a.kind} a={a} check={check} />)]
  const rest = (known ?? []).filter((k) => k.found && !added.has(k.id) && !(curatedIds as readonly string[]).includes(k.id))
  return <Block t="More agents">
    {rows}
    {rest.length > 0 && <button type="button" className="ln to agent-others" aria-expanded={others} onClick={() => setOthers(!others)}><span className="ln-t"><b>{others ? 'Fewer' : `${rest.length} more found on this computer`}</b></span><Icon n={others ? 'chevron-down' : 'chevron-right'} z={14} className="dim" /></button>}
    {others && rest.map((k) => <Found key={k.id} k={k} />)}
    <div className="ln agent-choice"><span className="ln-t" title={`Search ${known?.length ?? 'more'} agents, or use its own command`}><b>Another agent</b></span>
      {!add && <B icon="plus" onClick={() => setAdd(true)}>Add an agent</B>}</div>
    {add && <Add known={known ?? starting} close={() => setAdd(false)} />}
  </Block>
}
