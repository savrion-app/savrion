import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import './set-plugins.css'
import { tell } from './ask'
import { BroughtWindow } from './brought'
import { AgentLogo, ago, B, count, cx, Empty, Icon, Mark, Menu } from './kit/kit'
import { copy } from './md'
import { Block, Found, Seg, Switch } from './setkit'
import { shown, shownName } from './shown'
import { ask, useWorld } from './store'
import type { AgentKind, Id, Plug, PlugKind, PlugOf, PlugPage, PlugPlan, Problem } from './types'
import { say, useLayer } from './ui'

/// Settings, Plugins: the skills, tool servers and plugins that Claude Code and Codex have, and a switch for each. Opening this
/// page only reads files. Names and descriptions were written by somebody else, so they're shown as plain text.

const FEW = 15
const agentNames = { claude: 'Claude Code', codex: 'Codex' } as Record<string, string>, nameOf = (a: AgentKind) => agentNames[a] ?? a
const both = (l: AgentKind[]) => [...new Set(l)].map(nameOf).join(' and ')
const live = (p: Plug) => p.of.filter((o) => !o.never && !o.off)
/// The ones where the switch counts.
const free = (p: Plug) => live(p).filter((o) => !o.stuck)
const isOn = (p: Plug) => p.here ?? p.everywhere
const fromOf = (o: PlugOf) => ({ you: 'Yours', project: 'From this project', plugin: `From the plugin ${o.from.is === 'plugin' ? shownName(o.from.name) : ''}`, account: 'From your Claude account', savrion: 'Added in Savrion', written: `Added here, kept in ${nameOf(o.agent)}` })[o.from.is]
const words = { works: 'Works', sign_in: 'Needs a sign-in', failed: 'Doesn’t work' }
/// The worst of what its agents said. Works in one and not in the other is not "Works".
const seenOf = (p: Plug) => { const l = live(p).flatMap((o) => (o.seen ? [o.seen.state] : [])); return l.find((s) => s.is === 'failed') ?? l.find((s) => s.is === 'sign_in') ?? l[0] }
// A remembered failure on a disabled or unapproved connection needs no action here.
const issue = (p: Plug) => {
  if (p.kind !== 'server' || (free(p).length ? !isOn(p) : asksOf(p))) return
  const state = seenOf(p)?.is
  if (state === 'failed' || state === 'sign_in') return state
}

/// Why there is no switch, in a few words. The whole reason stands under it.
const asksOf = (p: Plug) => { const l = p.of.flatMap((o) => (o.brought && o.brought !== 'yes' ? [o.brought] : [])); return l.find((s) => s === 'changed') ?? l.find((s) => s === 'asks') ?? l[0] }
const noSwitch = (p: Plug) => {
  const asks = asksOf(p); if (asks) return asks === 'changed' ? 'Changed, not used' : asks === 'asks' ? 'Waits for your yes' : 'You said no'
  const off = p.of.filter((o) => o.off && !o.never), l = live(p)
  if (!l.length) return off.length ? `Off in ${both(off.map((o) => o.agent))}` : 'Not used here'
  return l[0].from.is === 'plugin' ? 'With its plugin' : 'Always on'
}

type Do = { look: () => void; page: (f: () => ReturnType<typeof ask>, bad?: (p: Problem) => void) => Promise<boolean>; project: Id | null; busy: ReadonlySet<string>; check: (p: Plug[]) => void }
function Row({ p, q, act, where }: { p: Plug; q: string; act: Do; where: string }) {
  const [open, setOpen] = useState(false), can = free(p), on = can.length > 0 ? isOn(p) : live(p).length > 0, seen = p.kind === 'server' ? seenOf(p) : undefined, busy = act.busy.has(p.id)
  const turn = (to: boolean | null) => void act.page(() => ask({ cmd: 'plugins.switch', args: { id: p.id, project: act.project, on: to } }))
  const remove = async () => {
    const at = act.project
    if (await act.page(() => ask({ cmd: 'plugins.remove', args: { id: p.id, project: at } }))) say(`${shownName(p.name)} is taken out`, { undo: () => void act.page(() => ask({ cmd: 'plugins.back', args: { id: p.id, project: at } })) })
  }
  const from = [...new Set(p.of.map(fromOf))].join(', '), about = p.about || p.brings.join(', ')
  // One reason for all, or one for each agent that differs.
  const why = [...new Map(p.of.filter((o) => o.stuck).map((o) => [o.stuck!, o])).values()], mixed = can.length > 0 && p.of.some((o) => o.never || o.off || o.stuck)
  const state: ReactNode = busy ? <><Mark s="work" />Checking</> : !can.length && !issue(p) ? noSwitch(p) : !on ? 'Off' : seen ? <><Mark s={seen.is === 'works' ? 'ready' : seen.is === 'failed' ? 'fail' : 'warn'} />{words[seen.is]}</> : p.kind === 'server' ? 'Not checked yet' : ''
  return <div className={cx('pl', !on && 'off', open && 'open')} data-plug={p.id}>
    <div className="pl-r">
      <button type="button" className="pl-b" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="pl-a" title={both(p.of.map((o) => o.agent))}>{[...new Set(p.of.map((o) => o.agent))].map((a) => <AgentLogo key={a} a={a} z={16} />)}</span>
        <span className="pl-n"><b><Found t={shownName(p.name)} q={q} /></b>{about && <span title={shownName(about)}><Found t={shownName(about)} q={q} /></span>}</span>
        <span className="pl-s">{state}{act.project && p.here !== null && can.length > 0 && <small title={`Only in ${where}`}>Only in {where}</small>}</span>
        <Icon n={open ? 'chevron-down' : 'chevron-right'} z={14} className="dim" />
      </button>
      {can.length > 0 ? <Switch label={`${shownName(p.name)}${act.project ? ` in ${where}` : ''}`} on={isOn(p)} set={turn} /> : <span className="pl-no" />}
    </div>
    {open && <div className="pl-d">
      {p.kind !== 'server' && about.length > 60 && <p>{shownName(about)}</p>}
      {p.brings.length > 0 && <p>Brings {p.brings.join(' and ')}.</p>}
      {p.of.map((o, i) => <div key={i} className="pl-o"><AgentLogo a={o.agent} z={16} /><div>
        <span><b>{nameOf(o.agent)}</b> {o.off ? `${fromOf(o)}, switched off in ${nameOf(o.agent)} itself` : fromOf(o)}</span>
        {o.runs && <code>{shown(o.runs)}</code>}
        {o.names.length > 0 && <span>Gets {o.names.map(shownName).join(', ')}</span>}
        {o.seen && <span>{words[o.seen.state.is]}{o.seen.state.is === 'failed' && `: ${shownName(o.seen.state.why).replace(/\.$/, '')}`}, {seenAt(o.seen.at)}</span>}
        {o.seen?.state.is === 'sign_in' && <span className="pl-how">{o.stuck ? 'Sign in at Claude' : <>Type <code>{shown(o.seen.state.how)}</code> in a terminal <B k="gho" h={26} icon="copy" lab="Copy the command" onClick={() => copy((o.seen!.state as { how: string }).how)} /></>}</span>}
        {o.stuck && (mixed || why.length > 1) && <span>{o.stuck}</span>}
      </div></div>)}
      {why.length === 1 && !mixed && <p>{why[0].stuck}</p>}
      {p.kind === 'skill' && can.length === 0 && live(p).length === 0 && !why.length && <p>{from}</p>}
      <div className="pl-x">
        {p.kind === 'server' && live(p).some((o) => o.from.is !== 'account') && <B icon="refresh-cw" off={busy} onClick={() => act.check([p])}>{busy ? 'Checking' : 'Check'}</B>}
        {act.project && p.here !== null && can.length > 0 && <B k="gho" icon="undo-2" onClick={() => turn(null)}>Same as everywhere</B>}
        {act.project && p.of.some((o) => o.brought) && <B icon="eye" aria-haspopup="dialog" onClick={act.look}>{asksOf(p) ? 'Look at it' : 'What this project brings'}</B>}
        {p.added && <B k="gho" icon="trash" onClick={() => void remove()}>Take it out</B>}
      </div>
    </div>}
  </div>
}
const seenAt = (at: string) => { const t = ago(at); return t === 'now' ? 'just now' : `${t} ago` }

// ---------- adding one

function Add({ close, act, where }: { close: () => void; act: Do; where: string }) {
  const [text, setText] = useState(''), [plan, setPlan] = useState<PlugPlan | null>(null), [name, setName] = useState(''), [bad, setBad] = useState(''), [wait, setWait] = useState(false)
  const [to, setTo] = useState<AgentKind[]>(['claude', 'codex']), [write, setWrite] = useState<'savrion' | 'agents'>('savrion'), first = useRef<HTMLTextAreaElement>(null), yes = useRef<HTMLDivElement>(null), asked = useRef(0)
  useEffect(() => { if (!plan) first.current?.focus() }, [!plan]); useEffect(() => { if (plan) yes.current?.focus() }, [!!plan])
  useLayer(() => { if (wait) return; if (plan) setPlan(null); else close() })
  const look = async (named: string | null) => {
    const mine = ++asked.current
    setBad('')
    try { const r = await ask({ cmd: 'plugins.look', args: { text, name: named } }); if (mine === asked.current && r.is === 'plugin_plan') { setPlan(r.plan); if (named === null) setName(r.plan.name) } } catch (p) { if (mine === asked.current) setBad((p as Problem).text) }
  }
  const blocked = write === 'agents' ? plan?.commands.filter((c) => to.includes(c.agent) && c.no) ?? [] : [], can = !!plan && plan.name === name && to.length > 0 && !blocked.length && !wait && !bad
  const add = async () => {
    if (!can) return
    setWait(true); setBad('')
    const ok = await act.page(() => ask({ cmd: 'plugins.add', args: { text, name, runs: plan.runs, agents: to, write: write === 'agents', project: act.project } }), (p) => setBad(p.text))
    setWait(false); if (ok) { say(`${shownName(name)} is added`); close() }
  }
  if (!plan) return <form className="pl-add" aria-label="Add a tool server" onSubmit={(e) => { e.preventDefault(); if (text.trim()) void look(null) }}>
    <label htmlFor="pl-text">A link or a command</label>
    <textarea id="pl-text" ref={first} rows={3} spellCheck={false} value={text} aria-invalid={!!bad} placeholder={'https://mcp.example.com/mcp\nnpx -y @playwright/mcp@latest'} onChange={(e) => { setText(e.target.value); setBad('') }} onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); if (text.trim()) void look(null) } }} />
    <p>Paste it from the documentation of the tool server (MCP). A line with <code>claude mcp add</code> or the settings in JSON work too. You see what it does first, and nothing runs yet.</p>
    {bad && <p role="alert" className="bad"><Mark s="warn" />{bad}</p>}
    <div><B k="pri" off={!text.trim()} onClick={() => void look(null)}>Look at it</B><B k="gho" onClick={close}>Cancel</B></div>
  </form>
  return <div className="pl-add" role="group" aria-label="Add this tool server?" tabIndex={-1} ref={yes}>
    <h3>{plan.online ? 'Connect your agents to this?' : 'Let your agents run this?'}</h3>
    <code className="pl-run">{shown(plan.runs)}</code>
    <p>From {shownName(plan.source)}. {plan.online ? 'What an agent asks it goes to that website, and its answers come back into the chat.' : 'It runs on this computer with the same rights as you: your files, your programs and the internet. Only add it if you trust who made it.'}</p>
    {plan.notes.map((n) => <p key={n}>{n}</p>)}
    {plan.names.length > 0 && <div className="pl-keys"><p>It gets these from the environment variables of this computer. Savrion keeps only the names.</p>{plan.names.map((n) => <span key={n.name}><Mark s={n.there ? 'ready' : 'warn'} /><code>{shownName(n.name)}</code>{n.there ? 'is set' : 'isn’t set yet. Set it in Windows and start Savrion again'}</span>)}</div>}
    <label><span>Name</span><input type="text" value={name} maxLength={60} autoComplete="off" spellCheck={false} onChange={(e) => { setName(e.target.value); void look(e.target.value) }} /></label>
    <div className="pl-l"><span>For</span><span className="pl-who">{(['claude', 'codex'] as AgentKind[]).map((a) => <button key={a} type="button" role="checkbox" aria-checked={to.includes(a)} onClick={() => setTo(to.includes(a) ? to.filter((x) => x !== a) : [...to, a])}><i>{to.includes(a) && <Icon n="check" z={12} />}</i><AgentLogo a={a} z={16} />{nameOf(a)}</button>)}<small>{act.project ? `Only in ${where}` : 'In every project'}</small></span></div>
    <div className="pl-l"><span>Keep it in</span><Seg label="Keep it in" value={write} of={[['savrion', 'Savrion only'], ['agents', 'The agents themselves']]} set={setWrite} /></div>
    {write === 'agents' ? <div className="pl-keys"><p>Then it also works outside Savrion. {to.length > 1 ? 'These commands run' : 'This command runs'} when you say yes:</p>{plan.commands.filter((c) => to.includes(c.agent)).map((c) => <span key={c.agent} className="pl-cmd"><AgentLogo a={c.agent} z={16} /><span><code>{shown(c.command)}</code>{c.no && <span>{c.no}</span>}</span><B k="gho" h={26} icon="copy" lab={`Copy the command for ${nameOf(c.agent)}`} onClick={() => copy(c.command)} /></span>)}</div>
      : <p>The settings of Claude Code and Codex don’t change. It starts with the next message to an agent, or when you press Check.</p>}
    {bad && <p role="alert" className="bad"><Mark s="warn" />{bad}</p>}
    <div><B k="pri" off={!can} onClick={() => void add()}>{wait ? 'Adding it' : 'Yes, add it'}</B><B k="gho" off={wait} onClick={() => setPlan(null)}>Back</B><B k="gho" off={wait} onClick={close}>Cancel</B></div>
  </div>
}

// ---------- the page

const kinds: [PlugKind, string, string][] = [
  ['server', 'Tool servers', 'Programs and websites that give an agent more tools, also called MCP servers'],
  ['plugin', 'Plugins', 'Packs of skills and tool servers'],
  ['skill', 'Skills', 'Instructions that an agent reads when they fit. Type / in a message to pick one'],
]
const unused = (p: Plug) => !live(p).length
function Kind({ k, t, note, list, q, act, where, children }: { k: PlugKind; t: string; note: string; list: Plug[]; q: string; act: Do; where: string; children?: ReactNode }) {
  const [all, setAll] = useState(false), sorted = [...list.filter((p) => !unused(p)), ...list.filter(unused)], few = all || q || sorted.length <= FEW + 2 ? sorted : sorted.slice(0, FEW)
  return <Block t={t} note={note}>{children}{few.map((p) => <Row key={p.id} p={p} q={q} act={act} where={where} />)}
    {few.length < sorted.length && <B k="gho" h={30} icon="chevron-down" onClick={() => setAll(true)}>{sorted.length - few.length} more</B>}
    {!list.length && !children && <p className="nothing-s">{q ? 'Nothing with that word.' : k === 'server' ? 'No tool servers yet. Add one with a link or a command.' : k === 'plugin' ? 'No plugins in Claude Code or Codex.' : 'No skills in Claude Code or Codex.'}</p>}</Block>
}

export function Plugins() {
  const w = useWorld(), projects = [...w.projects.values()].sort((a, b) => b.used.localeCompare(a.used)), [at, setAt] = useState<Id | null>(null), project = at && w.projects.has(at) ? at : null
  const [page, setPage] = useState<PlugPage | null>(null), [bad, setBad] = useState<Problem | null>(null), [q, setQ] = useState(''), [menu, setMenu] = useState(false), [add, setAdd] = useState(false), [busy, setBusy] = useState<ReadonlySet<string>>(new Set()), [look, setLook] = useState(false), now = useRef(0), shownFor = useRef(project)
  shownFor.current = project
  // A switch can move between Needs attention and Tool servers after a change.
  const focused = useRef<string | undefined>(undefined)
  useLayoutEffect(() => {
    const id = focused.current
    focused.current = undefined
    if (id && document.activeElement === document.body) {
      document.querySelector<HTMLElement>(`.pl-page [data-plug="${CSS.escape(id)}"] [role=switch]`)?.focus()
    }
  }, [page])
  // Only the last answer counts, and only for the project you look at.
  const put = async (f: () => ReturnType<typeof ask>, wrong = (p: Problem) => say(p.text)) => {
    const mine = ++now.current, from = project
    try {
      const r = await f()
      if (mine === now.current && from === shownFor.current && r.is === 'plugins') {
        focused.current = document.querySelector<HTMLElement>('.pl-page [data-plug]:has([role=switch]:focus-visible)')?.dataset.plug
        setPage(r.page)
        setBad(null)
      }
      return true
    } catch (p) { wrong(p as Problem); return false }
  }
  const read = () => void put(() => ask({ cmd: 'plugins.read', args: { project } }), setBad)
  useEffect(() => { read() }, [project])
  // Changed in the agent itself or in a file, while you were away.
  useEffect(() => { const f = () => read(); addEventListener('focus', f); return () => removeEventListener('focus', f) }, [project])
  const where = project ? shownName(w.projects.get(project)!.name) : 'every project'
  const check = async (l: Plug[]) => {
    const ids = l.map((p) => p.id); if (!ids.length) return
    setBusy((b) => new Set([...b, ...ids]))
    const r = await tell({ cmd: 'plugins.check', args: { ids, project } })
    setBusy((b) => new Set([...b].filter((x) => !ids.includes(x)))); if (r) read()
  }
  const act: Do = { look: () => setLook(true), page: put, project, busy, check: (l) => void check(l) }, f = q.trim().toLowerCase()
  const plugs = page?.plugs ?? [], list = f ? plugs.filter((p) => [p.name, p.about, ...p.of.flatMap((o) => [fromOf(o), nameOf(o.agent)])].some((x) => x.toLowerCase().includes(f))) : plugs
  const failed: Plug[] = [], signIn: Plug[] = [], rest: Plug[] = []
  for (const p of list) {
    const state = issue(p)
    if (state === 'failed') failed.push(p)
    else if (state === 'sign_in') signIn.push(p)
    else rest.push(p)
  }
  const attention = [...failed, ...signIn]
  const servers = plugs.filter((p) => p.kind === 'server' && free(p).length > 0 && isOn(p))
  if (!page) return <div className="set-in">{bad ? <p className="nothing-s" role="alert">{bad.text} <B k="gho" h={26} onClick={read}>Try again</B></p> : <div className="wait-s tall" role="status" aria-label="Reading what Claude Code and Codex have" />}</div>
  const none = !plugs.length && !add && !page.trouble.length
  return <div className="set-in pl-page">
    {!none && <div className="pl-t">
      <span className="drop down"><B aria-label={`Where the switches count: ${project ? where : 'Everywhere'}`} aria-haspopup="menu" aria-expanded={menu} icon={project ? 'folder-git-2' : 'layers'} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setMenu(!menu)}><span className="pl-w" title={where}>{project ? where : 'Everywhere'}</span></B>
        {menu && <Menu label="Where the switches count" close={() => setMenu(false)} items={[{ t: 'Everywhere', radio: true, on: !project, do: () => setAt(null) }, ...projects.map((p) => ({ t: shownName(p.name), radio: true, on: p.id === project, do: () => setAt(p.id) }))]} />}</span>
      <label className={cx('set-find', q && 'full')}><Icon n="search" z={15} /><input type="text" aria-label="Search plugins" placeholder="Search" value={q} spellCheck={false} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape' && q) { e.stopPropagation(); setQ('') } }} />{q && <B k="gho" h={24} icon="x" lab="Clear the search" onClick={() => setQ('')} />}</label>
      <B icon="refresh-cw" off={!servers.length || busy.size > 0} title="Starts each tool server for a moment" onClick={() => act.check(servers)}>{busy.size ? 'Checking' : 'Check all'}</B>
      {!add && plugs.length > 0 && <B icon="plus" onClick={() => setAdd(true)}>Add a tool server</B>}
    </div>}
    {!none && <p className="pl-i">{project ? `What you switch here counts only in ${where}.` : 'Off means that Savrion starts an agent without it. Outside Savrion nothing changes.'}</p>}
    {project && plugs.some((p) => asksOf(p) && asksOf(p) !== 'no') && <div className="pl-ask" role="note"><Mark s="ask" /><span>{where} brings its own skills or tool servers, and they wait for your yes.</span><B aria-haspopup="dialog" onClick={() => setLook(true)}>Look at them</B></div>}
    {look && project && <BroughtWindow project={project} all close={(done) => { setLook(false); if (done) read() }} />}
    {page.trouble.length > 0 && <div className="pl-bad" role="alert">{page.trouble.map((t) => <p key={t.file}><Mark s="warn" /><span>{nameOf(t.agent)}: <code>{shownName(t.file)}</code> {t.why}</span></p>)}</div>}
    {add && <Add close={() => setAdd(false)} act={act} where={where} />}
    {attention.length > 0 && <Kind key={`attention ${project}`} k="server" t="Needs attention" note="Open a connection to see what went wrong or how to sign in" list={attention} q={q.trim()} act={act} where={where} />}
    {none ? <Empty t="No plugins yet" help="Plugins give agents extra tools, such as a database or a browser. Claude Code and Codex have none on this computer." act={<B k="pri" h={32} icon="plus" onClick={() => setAdd(true)}>Add a tool server</B>} />
      : f && !list.length ? <Empty k="low" live t={`Nothing found for “${q.trim()}”`} help="Looked at the names and what they do." act={<B h={30} icon="x" onClick={() => setQ('')}>Clear the search</B>} />
        : kinds.map(([k, t, note]) => { const l = rest.filter((p) => p.kind === k); return (l.length > 0 || (!f && (k !== 'server' || !attention.length))) && <Kind key={`${k} ${project}`} k={k} t={t} note={f ? count(l.length, 'result') : note} list={l} q={q.trim()} act={act} where={where} /> })}
  </div>
}
