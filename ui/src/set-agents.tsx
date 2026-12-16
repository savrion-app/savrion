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

/// Settings, Agents: OpenCode, and any other agent that speaks the Agent Client Protocol. Only you can add one.

const GET = 'npm i -g opencode-ai@latest'
const says = (a: AgentInfo) => (a.acp!.asks_first ? 'Its models and keys stay in OpenCode' : 'It can do a step without asking first')

function One({ a, check }: { a: AgentInfo; check: () => void }) {
  useSignal(agentPrefs.s)
  const [menu, setMenu] = useState<'model' | 'more' | null>(null), [wait, setWait] = useState(false), name = agentName(a.kind), { on, command, trouble } = a.acp!, own = command !== null
  const ok = on && isReady(a), cur = ok ? modelOf(a.kind, agentPrefs.model[a.kind] ?? null) ?? modelOf(a.kind, null) : undefined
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
      say(a && !isReady(a) ? `${name.trim()} is in the list, but it doesn’t work yet` : `${name.trim()} is ready for new tasks`); close()
    } catch (p) { setBad((p as Problem).text); setWait(false) }
  }
  return <form className="agent-add" aria-label="Add an agent" onSubmit={(e) => { e.preventDefault(); void send() }} onKeyDown={(e) => { if (e.key === 'Escape' && !wait) { e.stopPropagation(); close() } }}>
    <label><span>Name</span><input ref={first} type="text" value={name} maxLength={60} autoComplete="off" spellCheck={false} placeholder="Gemini" onChange={(e) => setName(e.target.value)} /></label>
    <label><span>Command</span><input type="text" className="mono" value={command} autoComplete="off" spellCheck={false} aria-invalid={!!bad} placeholder="gemini --acp" onChange={(e) => { setCommand(e.target.value); setBad('') }} /></label>
    <p>Any agent that speaks the Agent Client Protocol. Its own documentation says which command starts that. It runs as you, with your files, so only add one you trust.</p>
    {bad && <p role="alert" className="bad"><Mark s="warn" />{bad}</p>}
    <div><B k="pri" off={!can} onClick={() => void send()}>{wait ? 'Trying it' : 'Add it'}</B><B k="gho" off={wait} onClick={close}>Cancel</B>{wait && <small role="status">The first start can take a minute</small>}</div>
    <input type="submit" hidden />
  </form>
}

export function More({ check }: { check: () => void }) {
  const all = useWorld().all.filter((a) => a.acp), [add, setAdd] = useState(false)
  return <Block t="More agents" note="They keep their own models, sign-ins and keys. Nothing of one that is off is started" act={!add && <B icon="plus" onClick={() => setAdd(true)}>Add an agent</B>}>
    {all.map((a) => <One key={a.kind} a={a} check={check} />)}
    {add && <Add close={() => setAdd(false)} />}
  </Block>
}
