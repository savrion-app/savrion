import { type FormEvent, useEffect, useRef, useState } from 'react'
import './accounts.css'
import './spots.css'
import { B, clock, Icon, Mark, Menu } from './kit/kit'
import { copy } from './md'
import { Block } from './setkit'
import { shownName } from './shown'
import { spots } from './spots'
import { agentName, ask, useSignal } from './store'
import type { Call, Computer, Problem, SpotKind } from './types'
import { say } from './ui'
import { onWindows } from './startup-label'

/// Settings, Agents and models, Other computers: the other computers where a task can run. `ssh` does the sign-in, with your own settings of it. Savrion
/// never asks for a key or a password, and never says for you that a computer is the right one.

/// Sends it and shows the new list. Gives what went wrong, in words.
const send = (call: Call) => ask(call).then((r) => { spots.got(r); return null }, (p: Problem) => p.text)
const checking = new Set<string>()
function check(id: string) {
  if (checking.has(id)) return
  checking.add(id); spots.s.fire()
  void send({ cmd: 'computer.check', args: { id } }).then((bad) => { checking.delete(id); spots.s.fire(); if (bad) say(bad, { bad: true }) })
}

/// What to do about it, for the reasons that you can do something about. The command is for your own terminal.
function help(c: Computer) {
  const at = c.address.match(/^(.*?)(?::(\d+))?$/), target = c.address.includes('[') ? c.address : at?.[1] ?? c.address, command = `ssh ${at?.[2] && !c.address.includes('[') ? `-p ${at[2]} ` : ''}${target}`
  return c.why === 'new_key' || c.why === 'other_key' || c.why === 'wants_key' ? command : null
}

function Row({ c }: { c: Computer }) {
  const [menu, setMenu] = useState(false), [edit, setEdit] = useState(false), busy = checking.has(c.id), wsl = c.kind === 'wsl', command = !wsl && c.problem ? help(c) : null
  if (edit) return <Form kind={c.kind} was={c} close={() => setEdit(false)} />
  const remove = async () => {
    const bad = await send({ cmd: 'computer.remove', args: { id: c.id } })
    if (bad) return say(bad, { bad: true })
    say(`${c.name} is out of the list. Nothing changed on it`, { undo: () => void send({ cmd: 'computer.add', args: { kind: c.kind, name: c.name, address: c.address } }).then((b) => b && say(b, { bad: true })) })
  }
  return <div className="spot-r" data-computer={c.id}>
    <div className="ln"><Icon n={wsl ? 'square-terminal' : 'monitor'} z={16} className="dim" />
      <span className="ln-t"><b dir="auto">{c.name}</b><span>{wsl ? 'WSL on this computer' : <bdi>{shownName(c.address)}</bdi>}{c.seen && `, ${c.seen.system}`}</span></span>
      <B k="gho" h={28} off={busy} onClick={() => check(c.id)}>{busy ? 'Connecting' : c.seen || c.problem ? 'Check again' : 'Connect'}</B>
      <span className="drop down"><B k="gho" h={28} icon="ellipsis" lab={`More for ${c.name}`} aria-haspopup="menu" aria-expanded={menu} onClick={() => setMenu(!menu)} />
        {menu && <Menu className="end" label={c.name} close={() => setMenu(false)} items={[{ t: 'Change', icon: 'pencil', do: () => setEdit(true) }, null, { t: 'Remove from the list', icon: 'trash', red: true, do: () => void remove() }]} />}</span></div>
    <div role="status">
      {busy ? <p className="spot-s"><Mark s="work" />Connecting to {c.name}. This can take a minute</p>
        : c.problem ? <><p className="spot-s bad"><Mark s="warn" /><span>{c.problem}</span></p>
          {command && <p className="spot-c"><code>{command}</code><B k="gho" h={26} icon="copy" onClick={() => copy(command)}>Copy</B></p>}</>
        : c.seen && (c.seen.agents.length ? <p className="spot-s"><Mark s="ready" />{c.seen.agents.map((a) => [agentName(a.agent), a.version].filter(Boolean).join(' ')).join(', ')}<small>{clock(c.seen.at)}</small></p>
          : <p className="spot-s"><Mark s="warn" /><span>Savrion can get there, but found no Claude Code or Codex. Install one on {c.name}, sign in to it there, and check again.</span></p>)}
    </div>
  </div>
}

function Form({ kind, was, close }: { kind: SpotKind; was?: Computer; close: () => void }) {
  const [name, setName] = useState(was?.name ?? ''), [address, setAddress] = useState(was?.address ?? ''), [bad, setBad] = useState(''), [wait, setWait] = useState(false), first = useRef<HTMLInputElement>(null), wsl = kind === 'wsl'
  useEffect(() => { first.current?.focus() }, [])
  const save = async (e?: FormEvent) => {
    e?.preventDefault()
    if (!address.trim() || wait) return
    setWait(true)
    const before = new Set(spots.list?.all.map((c) => c.id)), wrong = await send(was ? { cmd: 'computer.change', args: { id: was.id, name: name.trim(), address: address.trim() } } : { cmd: 'computer.add', args: { kind, name: name.trim(), address: address.trim() } })
    setWait(false)
    if (wrong) return setBad(wrong)
    close()
    // Connecting is what you add it for, so the answer comes by itself.
    const id = was && was.address !== address.trim() ? was.id : spots.list?.all.find((c) => !before.has(c.id))?.id
    if (id) check(id)
  }
  return <form className="agent-add" aria-label={was ? `Change ${was.name}` : 'Add a computer'} onSubmit={(e) => void save(e)} onKeyDown={(e) => { if (e.key === 'Escape' && !wait) { e.stopPropagation(); close() } }}>
    {!wsl && <label><span>Address</span><input ref={first} type="text" className="mono" maxLength={300} value={address} autoComplete="off" autoCapitalize="off" spellCheck={false} placeholder="name@computer" onChange={(e) => { setAddress(e.target.value); setBad('') }} /></label>}
    <label><span>Name</span><input ref={wsl ? first : undefined} type="text" maxLength={60} value={name} autoComplete="off" spellCheck={false} placeholder="Studio" onChange={(e) => { setName(e.target.value); setBad('') }} /></label>
    {!was && !wsl && <p>The same as you type after <code>ssh</code> in a terminal. A name from your own ssh settings works too. It needs Linux or a Mac, with Claude Code or Codex on it, signed in there.</p>}
    {bad && <p role="alert" className="bad"><Mark s="warn" />{bad}</p>}
    <div><B k="pri" off={!address.trim() || wait} onClick={() => void save()}>{was ? 'Save' : 'Add and connect'}</B><B k="gho" off={wait} onClick={close}>Cancel</B></div><input type="submit" hidden /></form>
}

export function Computers() {
  useSignal(spots.s)
  const [add, setAdd] = useState(false), [failed, setFailed] = useState(''), { list } = spots
  // Here it also asks Windows which Linuxes there are.
  useEffect(() => { void send({ cmd: 'computers.read', args: { look: true } }).then((p) => setFailed(p ?? '')) }, [])
  if (!list) return <div className="set-in"><p className="dim" role="status">{failed || 'Loading your computers…'}</p></div>
  const addLinux = async (l: string) => { const bad = await send({ cmd: 'computer.add', args: { kind: 'wsl', name: '', address: l } }); if (bad) return say(bad, { bad: true }); const c = spots.list?.all.find((x) => x.kind === 'wsl' && x.address === l); if (c) check(c.id) }
  return <div className="set-in">
    <Block t="Your other computers" note="A task can run on another computer of yours, over ssh. You choose it under the box of a new task." act={list.ssh && !add && list.all.length > 0 && <B k="gho" h={28} icon="plus" onClick={() => setAdd(true)}>Add a computer</B>}>
      {list.all.map((c) => <Row key={c.id} c={c} />)}
      {add ? <Form kind="ssh" close={() => setAdd(false)} /> : !list.all.length && list.ssh && <div className="ln"><span className="ln-t"><b>None yet</b><span>You need a computer that you can reach with ssh from a terminal.</span></span><B h={30} icon="plus" onClick={() => setAdd(true)}>Add a computer</B></div>}
      {!list.ssh && <p className="spot-s"><Mark s="warn" /><span>This computer has no ssh. {onWindows() ? 'In Windows you add it in Settings, under Optional features: OpenSSH Client.' : 'Install OpenSSH.'} Then open this page again.</span></p>}
    </Block>
    {list.linuxes.length > 0 && <Block t="Linux on this computer" note="From WSL 2. A task there uses the agents and the files of that Linux.">
      {list.linuxes.map((l) => <div key={l} className="ln"><Icon n="square-terminal" z={16} className="dim" /><span className="ln-t"><b>{l}</b></span><B k="gho" h={28} icon="plus" onClick={() => void addLinux(l)}>Add</B></div>)}</Block>}
    <Block t="Good to know">
      <ul className="spot-k">
        <li><Icon n="lock" z={15} /><span>ssh signs in with your own keys and settings. Savrion never asks for a password and never stores a key.</span></li>
        <li><Icon n="shield-check" z={15} /><span>A computer that ssh doesn’t know yet, or that has another key than before, is refused until you looked at it yourself in a terminal.</span></li>
        <li><Icon n="undo-2" z={15} /><span>What an agent changes there stays there. Undo, Changes, checks and the terminal of Savrion only work on this computer.</span></li>
        <li><Icon n="bot" z={15} /><span>The agent uses the account, skills and tools of that computer. Codex can’t ask you before a step there; Claude Code can.</span></li>
        <li><Icon n="globe" z={15} /><span>Codex can also work in its own cloud, when it’s new enough. Claude Code has a cloud too, but other apps can’t start work there.</span></li>
      </ul>
    </Block>
  </div>
}
