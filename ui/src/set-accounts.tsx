import { useEffect, useRef, useState } from 'react'
import './accounts.css'
import './folder.css'
import { eachAccount, type Seen, usualName } from './accounts'
import { tell } from './ask'
import { B, count, Mark, Menu, Meter } from './kit/kit'
import { copy } from './md'
import { Switch } from './setkit'
import { shownName } from './shown'
import { SignB, SignHow, SignMore } from './signin'
import { agentName, ask, world } from './store'
import type { Account, AgentInfo, Problem } from './types'
import { say } from './ui'
import { planNow, usageTitle, useUsageNow } from './usage'

/// Settings, Agents: more than one account of Claude Code or Codex. Each has a folder of its own, where the agent's own program
/// keeps the sign-in. Savrion only tells the agent which folder.

const full = (a: AgentInfo) => (a.kind === 'claude' ? 'Claude Code' : agentName(a.kind))
const listed = (l: string[]) => (l.length < 2 ? l.join('') : `${l.slice(0, -1).join(', ')} and ${l.at(-1)}`)
/// What the agent finds when it works with this account.
function hasWords(a: AgentInfo, x: Account) {
  const h = x.has, rules = `your rules in ${a.kind === 'claude' ? 'CLAUDE.md' : 'AGENTS.md'}`, l = [h.skills && count(h.skills, 'skill'), h.plugins && count(h.plugins, 'plugin'), h.servers && count(h.servers, 'tool server'), h.rules && rules].filter(Boolean) as string[]
  return l.length ? `With this account ${agentName(a.kind)} has ${listed(l)}.` : `With this account ${agentName(a.kind)} has no skills, plugins, tool servers or rules of yours.`
}

function Name({ was, done }: { was: string; done: (name: string | null) => void }) {
  const [t, setT] = useState(was), el = useRef<HTMLInputElement>(null)
  useEffect(() => { el.current?.focus(); el.current?.select() }, [])
  return <form className="agent-add" aria-label="Rename this account" onSubmit={(e) => { e.preventDefault(); if (t.trim()) done(t.trim()) }} onKeyDown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); done(null) } }}>
    <label><span>Name</span><input ref={el} type="text" maxLength={40} value={t} autoComplete="off" spellCheck={false} onChange={(e) => setT(e.target.value)} /></label>
    <div><B k="pri" off={!t.trim()} onClick={() => done(t.trim())}>Save</B><B k="gho" onClick={() => done(null)}>Cancel</B></div><input type="submit" hidden /></form>
}

function Row({ a, s }: { a: AgentInfo; s: Seen }) {
  useUsageNow()
  const [menu, setMenu] = useState(false), [open, setOpen] = useState(false), [naming, setNaming] = useState(false)
  const x = a.accounts?.find((o) => o.id === s.account), id = x?.id ?? '', name = x?.name ?? usualName(a), u = planNow(s)
  const where = (x?.projects ?? []).flatMap((p) => { const n = world.projects.get(p)?.name; return n ? [shownName(n)] : [] })
  const set = (c: { name?: string; same?: boolean }) => tell({ cmd: 'account.set', args: { agent: a.kind, account: id, name: c.name ?? null, same: c.same ?? null } })
  const remove = async () => {
    if (!x || !await tell({ cmd: 'account.remove', args: { agent: a.kind, account: id } })) return
    gone.set({ a: a.kind, x })
    say(`${name} is off the list`, { undo: () => void tell({ cmd: 'account.back', args: { agent: a.kind, account: id } }).then((r) => { if (r) gone.set(null) }) })
  }
  if (naming) return <Name was={name} done={(n) => { setNaming(false); if (n && n !== name) void set({ name: n }) }} />
  return <div data-account={id || 'usual'}><div className="acc-r"><span><b>{name}</b></span>
    <span className="use" title={u ? usageTitle(s) : undefined}>{s.signed_in === false ? <><Mark s="warn" />Not signed in</> : u ? <><Meter p={u.pct} z={14} tone={u.tone} />{u.line}</> : s.signed_in ? 'Signed in' : 'Shows with its first task'}</span>
    <span className="drop down"><B k="gho" icon="ellipsis" lab={`More for ${name}`} aria-haspopup="menu" aria-expanded={menu} onClick={() => setMenu(!menu)} />
      {menu && <Menu className="end" label={`More for ${name}`} close={() => setMenu(false)} items={[{ t: 'Rename', icon: 'pencil', do: () => setNaming(true) }, ...(x ? [{ t: 'What it has', icon: 'layers' as const, do: () => setOpen(!open) }, { t: 'Take it off the list', icon: 'trash' as const, do: () => void remove() }] : [])]} />}</span></div>
    {x && s.signed_in === false && <div className="acc-m"><SignHow a={s} /><div><SignB a={s} h={28} /></div><SignMore a={s} /></div>}
    {x && open && <div className="acc-d"><p>{hasWords(a, x)}</p>
      <div><span>Use the same skills, plugins, tool servers and rules as {a.usual || 'your usual account'}</span><Switch label={`The same as ${usualName(a)}`} on={x.same} set={(same) => void set({ same })} /></div>
      {x.same && x.has.lacks.map((t) => <p key={t}>{shownName(t)}</p>)}
      {where.length > 0 && <p>New tasks in {listed(where)} use this account.</p>}
      <p>Its folder: <code>{shownName(x.folder)}</code></p>
      <div><B h={28} onClick={() => setOpen(false)}>Close</B><B k="gho" h={28} icon="copy" onClick={() => copy(x.folder)}>Copy the folder</B></div></div>}
  </div>
}

/// The folder of an account that was just taken off the list. Deleting that is a question of its own.
type Left = { a: AgentInfo['kind']; x: Account } | null
const gone = { it: null as Left, on: new Set<() => void>(), set(v: Left) { this.it = v; for (const f of this.on) f() } }
function Gone({ a }: { a: AgentInfo }) {
  const [, again] = useState(0), [wait, setWait] = useState(false)
  useEffect(() => { const f = () => again((n) => n + 1); gone.on.add(f); return () => { gone.on.delete(f) } }, [])
  const it = gone.it
  if (!it || it.a !== a.kind || a.accounts?.some((x) => x.id === it.x.id)) return null
  const wipe = async () => { setWait(true); const r = await tell({ cmd: 'account.wipe', args: { agent: a.kind, account: it.x.id } }); setWait(false); if (r) { gone.set(null); say(`The folder of ${it.x.name} is deleted`) } }
  return <div className="acc-d" role="group" aria-label={`The folder of ${it.x.name}`}>{it.x.ours
    ? <><p>{it.x.name} is off the list. Its folder is still there, with its sign-in and the chats {agentName(a.kind)} keeps in it. Delete it too? That can’t be undone.</p><code>{shownName(it.x.folder)}</code><div><B h={28} off={wait} onClick={() => gone.set(null)}>Keep the folder</B><B k="gho" h={28} icon="trash" off={wait} onClick={() => void wipe()}>{wait ? 'Deleting it' : 'Delete the folder'}</B></div></>
    : <><p>{it.x.name} is off the list. Its folder was yours already, so it stays as it is.</p><code>{shownName(it.x.folder)}</code><div><B h={28} onClick={() => gone.set(null)}>OK</B></div></>}</div>
}

function Add({ a, close }: { a: AgentInfo; close: () => void }) {
  const [name, setName] = useState(''), [same, setSame] = useState(false), [own, setOwn] = useState(false), [folder, setFolder] = useState(''), [bad, setBad] = useState(''), [wait, setWait] = useState(false), first = useRef<HTMLInputElement>(null), claude = a.kind === 'claude'
  const can = !!name.trim() && (!own || !!folder.trim()) && !wait
  useEffect(() => first.current?.focus(), [])
  const send = async () => {
    if (!can) return
    setWait(true); setBad('')
    try {
      const path = !own || /^Linux/i.test(navigator.platform) ? folder : folder.trim()
      await ask({ cmd: 'account.add', args: { agent: a.kind, name: name.trim(), folder: own ? path : null, same } })
      if (own) void ask({ cmd: 'agents.check', args: {} }).catch(() => {})
      say(own ? `${name.trim()} is in the list` : `${name.trim()} is in the list. Now sign in to it`); close()
    } catch (p) { setBad((p as Problem).text); setWait(false) }
  }
  return <form className="agent-add" aria-label={`Add an account for ${full(a)}`} onSubmit={(e) => { e.preventDefault(); void send() }} onKeyDown={(e) => { if (e.key === 'Escape' && !wait) { e.stopPropagation(); close() } }}>
    <label><span>Name</span><input ref={first} type="text" maxLength={40} value={name} autoComplete="off" spellCheck={false} placeholder="Work" onChange={(e) => { setName(e.target.value); setBad('') }} /></label>
    <p>It gets a folder of its own, and you sign in with {full(a)} itself. Your other account stays as it is. Your skills, plugins, tool servers and rules aren’t in the new one, unless you use the same here:</p>
    <label className="acc-c"><input type="checkbox" checked={same} onChange={() => setSame(!same)} /><span>Use the same as {a.usual || 'your usual account'}<small>{claude ? 'Skills, commands, subagents, plugins and rules. Tool servers too, except those with a key in their settings.' : 'Skills, rules and tool servers, except servers with a key in their settings. Plugins can’t be shared, so install those in this account too.'} The sign-in is never shared.</small></span></label>
    <label className="acc-c"><input type="checkbox" checked={own} onChange={() => setOwn(!own)} /><span>This account has a folder already<small>For when you already use {claude ? 'CLAUDE_CONFIG_DIR' : 'CODEX_HOME'}.</small></span></label>
    {own && <label><span>Folder</span><input type="text" className="mono" value={folder} autoComplete="off" spellCheck={false} placeholder={claude ? 'C:\\Users\\you\\.claude-work' : 'C:\\Users\\you\\.codex-work'} onChange={(e) => { setFolder(e.target.value); setBad('') }} /></label>}
    {bad && <p role="alert" className="bad"><Mark s="warn" />{bad}</p>}
    <div><B k="pri" off={!can} onClick={() => void send()}>Add it</B><B k="gho" off={wait} onClick={close}>Cancel</B></div><input type="submit" hidden /></form>
}

/// With one account nothing shows here: Add an account is in the agent's own menu, and `adding` opens the form from there.
export function Accounts({ a, adding = false, done }: { a: AgentInfo; adding?: boolean; done?: () => void }) {
  const [add, setAdd] = useState(false), more = !!a.accounts?.length, open = add || adding, close = () => { setAdd(false); done?.() }
  return <div className="acc" role="group" aria-label={`Accounts of ${full(a)}`} data-none={!more && !open || undefined}>
    {more && eachAccount(a).map((s) => <Row key={s.account ?? ''} a={a} s={s} />)}
    <Gone a={a} />
    {open ? <Add a={a} close={close} /> : more && <B k="gho" h={28} icon="plus" onClick={() => setAdd(true)}>Add another account</B>}</div>
}
