import { useEffect, useRef, useState } from 'react'
import { tell } from './ask'
import { howToSetUp, isReady, notThere } from './composer'
import { AgentLogo, B, Icon, Mark, Menu } from './kit/kit'
import { copy } from './md'
import { SignHow } from './signs'
import { Block, Switch } from './setkit'
import { agentName, agentPrefs, ask, keep, modelOf, useSignal, useWorld } from './store'
import type { AgentInfo, Problem } from './types'
import { say } from './ui'
import './set-agents.css'

/// Settings, Agents: OpenCode, and any other agent that speaks the Agent Client Protocol. Only you can add one.

const GET = 'npm i -g opencode-ai@latest'
const presets = [
  ['Copilot CLI', 'copilot --acp --stdio'],
  ['Antigravity', 'agy acp'],
  ['Kiro CLI', 'kiro-cli acp'],
  ['Grok Build', 'grok agent stdio'],
  ['Gemini CLI', 'gemini --acp'],
] as const
const says = (a: AgentInfo) => (a.acp!.asks_first ? 'Its models and keys stay in OpenCode' : 'It can do a step without asking first')

function One({ a, check }: { a: AgentInfo; check: () => void }) {
  useSignal(agentPrefs.s)
  const [menu, setMenu] = useState<'model' | 'more' | null>(null), [wait, setWait] = useState(false), name = agentName(a.kind), { on, command, trouble } = a.acp!, own = command !== null
  const ok = on && !trouble && isReady(a), cur = ok ? modelOf(a.kind, agentPrefs.model[a.kind] ?? null) ?? modelOf(a.kind, null) : undefined
  const turn = async (to: boolean) => { setWait(true); await tell({ cmd: 'agent.switch', args: { agent: a.kind, on: to } }); setWait(false) }
  const pick = (id: string) => {
    agentPrefs.set({ model: { ...agentPrefs.model, [a.kind]: id } })
    const c = keep.get<{ agent: string } | null>('choice', null); if (c?.agent === a.kind) keep.set('choice', { ...c, model: null, effort: null })
  }
  const remove = async () => { if (await tell({ cmd: 'agent.remove', args: { agent: a.kind } })) say(`${name} is off the list`, { undo: () => void tell({ cmd: 'agent.add', args: { name, command: command! } }) }) }
  const state = wait ? <span role="status">One moment</span> : !a.found && !own ? <span>Not installed</span> : !on ? <span>{own ? 'Off' : 'Found on this computer'}</span> : ok ? <span>{says(a)}</span> : <span className="not"><Mark s="warn" />{notThere(a)}</span>
  return <>
    <div className={`agent ag${on ? '' : ' off'}`}><AgentLogo a={a.kind} z={20} /><span><b>{name}</b>{a.version && <i>{a.version}</i>}</span>
      {state}
      {cur ? <span className="drop down"><B k="gho" aria-label={`Model for new tasks, ${cur.name}`} aria-haspopup="menu" aria-expanded={menu === 'model'} data-opens={menu === 'model' ? 'on' : undefined} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setMenu(menu === 'model' ? null : 'model')}>{cur.name}</B>
        {menu === 'model' && <Menu className="end" label="Model for new tasks" head={<div className="menu-h">For new tasks</div>} close={() => setMenu(null)} items={a.models.map((m) => ({ t: m.name, radio: true, on: m.id === cur.id, do: () => pick(m.id) }))} />}</span> : <span />}
      <span className="drop down"><B k="gho" icon="ellipsis" lab={`More for ${name}`} aria-haspopup="menu" aria-expanded={menu === 'more'} onClick={() => setMenu(menu === 'more' ? null : 'more')} />
        {menu === 'more' && <Menu className="end" label={`More for ${name}`} close={() => setMenu(null)} items={[{ t: 'Check again', icon: 'refresh-cw', do: check }, ...(own ? [{ t: 'Copy its command', icon: 'copy' as const, do: () => copy(command) }, { t: 'Take it off the list', icon: 'trash' as const, do: () => void remove() }] : [])]} />}</span>
      {a.found || own ? <Switch label={`Use ${name}`} on={on} set={(to) => void turn(to)} /> : <span />}</div>
    {!a.found && !own ? <div className="agent-more"><span>Get it with <code>{GET}</code> in a terminal, then check again.</span><B h={28} icon="copy" onClick={() => copy(GET)}>Copy</B></div>
      : on && a.signed_in === false ? <div className="agent-more"><span><SignHow a={a} /></span></div>
      : on && !ok && !wait ? <div className="agent-more"><span>{trouble ?? howToSetUp(a)}</span></div>
      : a.old && <div className="agent-more"><span>{name} {a.version} is older than what Savrion was tried with. Type <code>{a.old}</code> in a terminal to update it.</span><B h={28} icon="copy" onClick={() => copy(a.old!)}>Copy</B></div>}
  </>
}

function Add({ close }: { close: () => void }) {
  const [name, setName] = useState(''), [command, setCommand] = useState(''), [bad, setBad] = useState(''), [wait, setWait] = useState(false), first = useRef<HTMLInputElement>(null), can = !!name.trim() && !!command.trim() && !wait
  useEffect(() => first.current?.focus(), [])
  const send = async () => {
    if (!can) return
    setWait(true); setBad('')
    try {
      const r = await ask({ cmd: 'agent.add', args: { name: name.trim(), command: command.trim() } }), a = r.is === 'agents' ? r.agents.find((x) => x.acp?.name.toLowerCase() === name.trim().replace(/\s+/g, ' ').toLowerCase()) : undefined
      if (!a) say(`Savrion couldn’t confirm that ${name.trim()} was added. Check the list.`)
      else if (!a.acp?.on || a.acp.trouble || !isReady(a)) say(`${name.trim()} is in the list, but it doesn’t work yet`)
      else say(`Added ${name.trim()}`)
      close()
    } catch (p) { setBad((p as Problem).text); setWait(false) }
  }
  return <form className="agent-add" aria-label="Add an agent" onSubmit={(e) => e.preventDefault()} onKeyDown={(e) => { if (e.key === 'Escape' && !wait) { e.stopPropagation(); close() } }}>
    <p>Experimental presets fill in the fields below. Install the agent and sign in separately first.</p>
    <div role="group" aria-label="Experimental presets" style={{ minWidth: 0 }}>{presets.map(([title, line]) =>
      <B key={title} off={wait} style={{ maxWidth: '100%', whiteSpace: 'normal', overflowWrap: 'anywhere' }} aria-pressed={name === title && command === line} onClick={() => { setName(title); setCommand(line); setBad('') }}>{title}{title === 'Gemini CLI' && ' (legacy)'}</B>)}</div>
    <label><span>Name</span><input ref={first} type="text" value={name} maxLength={60} autoComplete="off" spellCheck={false} placeholder="Gemini" onChange={(e) => setName(e.target.value)} /></label>
    <label><span>Command</span><input type="text" className="mono" value={command} autoComplete="off" spellCheck={false} aria-invalid={!!bad} placeholder="gemini --acp" onChange={(e) => { setCommand(e.target.value); setBad('') }} /></label>
    <p>You can also enter another agent’s ACP command. For Goose CLI, put the full path to its program in double quotes followed by <code> acp</code>. The desktop app has the same file name.</p>
    <p><b>Add it</b> saves the command and starts the program as you. It can use your files without asking. Only add agents you trust. Keep keys out of the command.</p>
    {bad && <p role="alert" className="bad"><Mark s="warn" />{bad}</p>}
    <div><B k="pri" off={!can} onClick={() => void send()}>{wait ? 'Trying it' : 'Add it'}</B><B k="gho" off={wait} onClick={close}>Cancel</B>{wait && <small role="status">The first start can take a minute</small>}</div>
  </form>
}

export function More({ check }: { check: () => void }) {
  const all = useWorld().all.filter((a) => a.acp), [add, setAdd] = useState(false)
  return <Block t="More agents" note="Agents keep their own sign-ins and keys. When enabled, their commands can run during startup checks.">
    {all.map((a) => <One key={a.kind} a={a} check={check} />)}
    <div className="agent-choice"><Icon n="layers" z={16} /><span><b>Local models</b> Start Ollama or LM Studio, choose a model in OpenCode, then turn on OpenCode here.</span></div>
    <div className="agent-choice"><Icon n="bot" z={16} /><span><b>Another agent</b> Use an experimental preset or your own ACP command.</span>
      {!add && <B h={28} onClick={() => setAdd(true)}>Add an agent</B>}</div>
    {add && <Add close={() => setAdd(false)} />}
    <p className="agent-note">Turning an agent off blocks new messages. Use Stop to end work in progress.</p>
  </Block>
}
