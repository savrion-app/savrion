import { useEffect } from 'react'
import { tell } from './ask'
import { Line, Switch } from './setkit'
import { shown } from './shown'
import { agentName, ask, hears, keep, Signal, useSignal, useWorld } from './store'
import type { AgentKind, AgentsNew } from './types'
import { say } from './ui'

/// Claude Code and Codex are updated by themselves (self_update.rs): the switch in Settings, and one quiet message afterwards.

let now: AgentsNew | null = null
const sNew = new Signal(), TOLD = 'agents-new-told'
const name = (k: AgentKind) => (k === 'claude' ? 'Claude Code' : agentName(k))

/// The words for what is new since `told`, or null. Two at once are one message.
export function news(n: AgentsNew, told: string): { text: string; at: string } | null {
  const fresh = n.agents.flatMap((a) => (a.updated && a.updated.at > told ? [{ who: name(a.agent), ...a.updated }] : []))
  if (!fresh.length) return null
  return { text: `${fresh.map((f) => `${f.who} is ${f.to}`).join(' and ')} now`, at: fresh.map((f) => f.at).sort().at(-1)! }
}
const is = (n: AgentsNew) => { now = n; sNew.fire() }
const read = () => ask({ cmd: 'agents.new.read', args: {} }).then((r) => { if (r.is === 'agents_new') is(r.new) }, () => {})

/// Only the main window says it, also when it happened while no window was open.
export function begin() {
  const said = () => {
    const n = now && news(now, keep.get(TOLD, ''))
    if (n) { keep.set(TOLD, n.at); say(shown(n.text)) }
  }
  hears.add((c) => { if (c?.is === 'agents_new') { is(c.new); said() } else if (!c) void read().then(said) })
  void read().then(said)
}

/// What the switch shows. Also for Privacy.
export function useAgentsNew() {
  useSignal(sNew)
  useEffect(() => {
    const hear = (c: Parameters<Parameters<typeof hears.add>[0]>[0]) => { if (c?.is === 'agents_new') is(c.new) }
    hears.add(hear); void read()
    return () => { hears.delete(hear) }
  }, [])
  return now
}

export function AgentsNewRow() {
  const n = useAgentsNew(), here = useWorld().agents.filter((a) => (a.kind === 'claude' || a.kind === 'codex') && a.version !== null)
  if (!n || !here.length) return null
  const them = here.map((a) => name(a.kind)).join(' and '), one = here.length === 1
  const set = (on: boolean) => { is({ ...n, on }); void tell({ cmd: 'agents.new.set', args: { on } }).then((r) => is(r?.is === 'agents_new' ? r.new : { ...n, on: !on })) }
  return <>
    <Line className="agents-new" r={{ t: `Keep ${them} up to date`, note: n.on ? `Only when nothing on this computer works with ${one ? 'it' : 'them'}, while Savrion is open` : `Now you update ${one ? 'it' : 'them'} yourself`,
      hint: `Savrion asks npm once a day for the newest version, and then runs the agent’s own update command. The old version comes back if the new one doesn’t start.`,
      ui: <Switch label={`Keep ${them} up to date`} on={n.on} set={set} /> }} />
    {n.on && n.agents.map((a) => a.trouble && <div key={a.agent} className="agent-more" data-trouble={a.agent}><span role="status">{shown(a.trouble)}</span></div>)}
  </>
}
