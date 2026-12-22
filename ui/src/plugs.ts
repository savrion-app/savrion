import type { AgentKind, Plug, PlugKind, PlugOf, PlugSeen } from './types'
import { shownName } from './shown'

/// What the Plugins screen makes of the engine's list, without drawing anything. Names and texts come from files of others.

export const agentNames: Record<string, string> = { claude: 'Claude Code', codex: 'Codex' }
export const nameOf = (a: AgentKind) => agentNames[a] ?? a
export const both = (l: AgentKind[]) => [...new Set(l)].map(nameOf).join(' and ')

// ---------- one part: a row of the engine

export const live = (p: Plug) => p.of.filter((o) => !o.never && !o.off)
/// The agents where the switch counts.
export const free = (p: Plug) => live(p).filter((o) => !o.stuck)
export const isOn = (p: Plug) => p.here ?? p.everywhere
export const fromOf = (o: PlugOf) => ({ you: 'Yours', project: 'From this project', plugin: `From the plugin ${o.from.is === 'plugin' ? shownName(o.from.name) : ''}`, account: 'From your Claude account', savrion: 'Added in Savrion', written: `Added here, kept in ${nameOf(o.agent)}` })[o.from.is]
/// The same, short, for a row.
export const shortFrom = (o: PlugOf) => ({ you: 'Yours', project: 'This project', plugin: o.from.is === 'plugin' ? shownName(o.from.name) : '', account: 'Claude account', savrion: 'Added in Savrion', written: 'Added in Savrion' })[o.from.is]
export const words = { works: 'Works', sign_in: 'Not connected', failed: 'Doesn’t work' }
/// The worst of what its agents said. Works in one and not in the other is not "Works".
const worst = (l: PlugOf[]) => { const s = l.flatMap((o) => (o.seen ? [o.seen.state] : [])); return s.find((x) => x.is === 'failed') ?? s.find((x) => x.is === 'sign_in') ?? s[0] }
export const seenOf = (p: Plug) => worst(live(p))
/// What a project brings and waits for a yes, or was changed since.
export const asksOf = (p: Plug) => { const l = p.of.flatMap((o) => (o.brought && o.brought !== 'yes' ? [o.brought] : [])); return l.find((s) => s === 'changed') ?? l.find((s) => s === 'asks') ?? l[0] }
// A remembered failure on a disabled or unapproved connection needs no action here.
const issueOf = (p: Plug) => {
  if (p.kind !== 'server' || (free(p).length ? !isOn(p) : asksOf(p))) return
  const state = seenOf(p)?.is
  if (state === 'failed' || state === 'sign_in') return state
}
/// Why there is no switch, in a few words.
const noSwitch = (p: Plug) => {
  const asks = asksOf(p); if (asks) return asks === 'changed' ? 'Changed, not used' : asks === 'asks' ? 'Waits for your yes' : 'You said no'
  const off = p.of.filter((o) => o.off && !o.never), l = live(p)
  if (!l.length) return off.length ? `Off in ${both(off.map((o) => o.agent))}` : 'Not used here'
  return l[0].from.is === 'plugin' ? 'With its plugin' : 'Always on'
}

// ---------- one item: what you see as one row

/// The same thing in two agents is one row. The engine already does that for skills and servers, which share an id. A plugin of
/// Codex has an id of its own (`codex-plugin:`), because Codex switches its plugins differently: all of them or none, and off until
/// you switch one on. So the same plugin came twice. Here they become one item with a part for each, and each part keeps its switch.
export const keyOf = (p: Plug) => { const id = p.id.replace(/^codex-plugin:/, 'plugin:'); return `${p.kind}:${id.slice(id.indexOf(':') + 1).toLowerCase()}` }
export type Item = { key: string; kind: PlugKind; name: string; about: string; parts: Plug[]; brings: string[]; added: boolean }
export function merge(plugs: Plug[]): Item[] {
  const all = new Map<string, Item>()
  for (const p of plugs) {
    const key = keyOf(p), it = all.get(key)
    if (!it) { all.set(key, { key, kind: p.kind, name: p.name, about: p.about, parts: [p], brings: [...p.brings], added: p.added }); continue }
    it.parts.push(p); it.about ||= p.about; it.added ||= p.added
    for (const b of p.brings) if (!it.brings.includes(b)) it.brings.push(b)
  }
  return [...all.values()]
}
export const agentsOf = (it: Item) => [...new Set(it.parts.flatMap((p) => p.of.map((o) => o.agent)))]
/// Brought by a project, and not one that you added yourself and that changed.
export const ofProject = (it: Item) => it.parts.some((p) => p.of.some((o) => o.brought && o.from.is === 'project'))
/// The parts with a switch that counts.
export const switchable = (it: Item) => it.parts.filter((p) => free(p).length > 0)
export const itemOn = (it: Item) => { const s = switchable(it); return s.length ? s.some(isOn) : it.parts.some((p) => live(p).length > 0) }
export const issue = (it: Item) => { const l = it.parts.map(issueOf); return l.find((s) => s === 'failed') ?? l.find((s) => s === 'sign_in') }
export const seen = (it: Item) => it.kind === 'server' ? worst(it.parts.flatMap(live)) : undefined
export const asks = (it: Item) => it.parts.map(asksOf).find(Boolean)
export const unused = (it: Item) => !it.parts.some((p) => live(p).length)
export const sources = (it: Item) => [...new Set(it.parts.flatMap((p) => p.of.map(fromOf)))]
export const shortSources = (it: Item) => [...new Set(it.parts.flatMap((p) => p.of.map(shortFrom)))]
/// Why it doesn't work, with the name of the program it starts with: that is what you can install. The engine can't tell a
/// missing program from a file that the program itself misses, so this says no more than that.
export const whyNot = (why: string, runs?: string | null) => {
  const m = runs && !/^https?:/.test(runs) ? /^"([^"]+)"|^(\S+)/.exec(runs) : null, p = (m?.[1] ?? m?.[2])?.split(/[\\/]/).at(-1)
  return p && /^Its program isn.t on this computer/.test(why) ? `Something it needs isn’t on this computer. Is ${p} installed?` : why
}
/// The engine says "tool server" and "MCP server" in a few texts. This screen calls them apps, and says MCP server on the page of one.
export const apps = (s: string) => s.replace(/\b(tool|MCP) servers?\b/g, (w) => (w.endsWith('s') ? 'apps' : 'app'))
export const runsOf = (it: Item) => [...new Set(it.parts.flatMap((p) => p.of.flatMap((o) => (o.runs ? [o.runs] : []))))]
export const namesOf = (it: Item) => [...new Set(it.parts.flatMap((p) => p.of.flatMap((o) => o.names)))]
/// Whether it's on for one agent, and why not.
export function forAgent(it: Item, a: AgentKind): { on: boolean; why: string; part: Plug; o: PlugOf } {
  const part = it.parts.find((p) => p.of.some((o) => o.agent === a))!, o = part.of.find((x) => x.agent === a)!
  if (o.never) return { on: false, why: asksOf(part) === 'no' ? 'You said no' : asksOf(part) ? 'Waits for your yes' : 'Not used', part, o }
  if (o.off) return { on: false, why: `Switched off in ${nameOf(a)} itself`, part, o }
  if (o.stuck) return { on: true, why: o.from.is === 'plugin' ? 'With its plugin' : 'Always on', part, o }
  return { on: isOn(part), why: isOn(part) ? 'On' : 'Off', part, o }
}
/// The few words on the right of a row. Empty when there is nothing to say beyond the switch.
export function stateOf(it: Item): { t: string; sign?: 'ready' | 'fail' | 'warn' } {
  const is = issue(it)
  if (is) return { t: issueWord(it, is), sign: is === 'failed' ? 'fail' : 'warn' }
  if (!switchable(it).length) return { t: noSwitch(it.parts[0]) }
  if (!itemOn(it)) return { t: 'Off' }
  const ag = agentsOf(it), on = ag.filter((a) => forAgent(it, a).on)
  if (ag.length > 1 && on.length < ag.length) return { t: `Only in ${both(on)}` }
  const s = seen(it)
  if (s) return { t: s.is === 'works' && signedIn(it).length ? 'Connected' : words[s.is], sign: s.is === 'works' ? 'ready' : s.is === 'failed' ? 'fail' : 'warn' }
  return it.kind === 'server' ? { t: 'Not checked yet' } : { t: '' }
}

// ---------- signing in

const onlineOf = (o: PlugOf) => /^https?:/.test(o.runs ?? '')
/// The agents that Savrion can sign in to this one. Not for what comes from the Claude account or a project: that isn't ours to start.
export const signable = (it: Item) => (it.kind === 'server' ? it.parts.flatMap((p) => live(p).filter((o) => onlineOf(o) && o.from.is !== 'account' && o.from.is !== 'project').map((o) => ({ id: p.id, agent: o.agent, o }))) : [])
export const toSign = (it: Item) => signable(it).filter((x) => x.o.seen?.state.is === 'sign_in')
export const signedIn = (it: Item) => signable(it).filter((x) => x.o.seen?.state.is === 'works' && x.o.seen.sign === 'in')
/// The state of one agent there, in two words.
export const seenWord = (s: PlugSeen) => (s.state.is === 'works' ? (s.sign === 'in' ? 'Connected' : words.works) : s.state.is === 'failed' ? words.failed : s.sign === 'expired' ? 'Sign-in expired' : s.sign === 'refused' ? 'Access refused' : words.sign_in)
/// The same for the whole row: what you have to do something about counts most.
export function issueWord(it: Item, is: 'failed' | 'sign_in') {
  if (is === 'failed') return words.failed
  const l = it.parts.flatMap(live).flatMap((o) => (o.seen?.state.is === 'sign_in' ? [o.seen] : []))
  return seenWord(l.find((s) => s.sign === 'refused') ?? l.find((s) => s.sign === 'expired') ?? l[0])
}
/// What helps, and what the button says.
export const signHelp: Record<string, { t: string; do: string }> = {
  'Not connected': { t: 'You sign in once, in your own browser', do: 'Connect' },
  'Sign-in expired': { t: 'It wants you to sign in again', do: 'Sign in again' },
  'Access refused': { t: 'It ended with a no in the browser. Nothing is connected', do: 'Try again' },
}
/// A service of the catalogue, for the window that adds it.
export type Known = { name: string; maker: string; by: string; about: string; licence: string | null; source: string; docs?: string; checked?: string; changes?: boolean; sees?: string; signin?: 'browser' | 'none' | 'key'; agents?: AgentKind[]; needs?: string; add: { text: string; names?: string[] } }
/// The name an agent knows it by: "Cal.com" is cal-com.
export const nameFor = (k: Known) => k.name.toLowerCase().normalize('NFD').replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')

// ---------- finding

export const kindWord: Record<PlugKind, [string, string, string]> = { skill: ['Skill', 'Skills', 'skills'], server: ['App', 'Apps', 'apps'], plugin: ['Plugin', 'Plugins', 'plugins'] }
/// "MCP" and "server" still find them: other programs and their guides say so.
export const hay = (it: Item) => [it.name, it.about, kindWord[it.kind][0], it.kind === 'server' ? 'MCP server' : '', ...sources(it), ...agentsOf(it).map(nameOf), ...runsOf(it)].join('\n').toLowerCase()
export const fits = (it: Item, q: string) => !q || hay(it).includes(q.toLowerCase())
/// Text that could be added with Add from a link: an address, or a command that starts an MCP server.
export const linkish = (q: string) => /^https?:\/\/\S+$/.test(q.trim()) || /^(npx|uvx|node|docker|claude mcp add|codex mcp add) \S/.test(q.trim())
/// Text that points at a skill and not at an MCP server: a page on GitHub or skills.sh, a SKILL.md, or the line that such a page gives.
export const skillLink = (q: string) => { const t = q.trim(); return /^https:\/\/((www\.)?github\.com|raw\.githubusercontent\.com|(www\.)?skills\.sh)\/\S+$/i.test(t) || /^https?:\/\/\S+\/SKILL\.md([?#]\S*)?$/.test(t) || /^(\$ )?\S+ (-\S+ )*skills(@\S+)? add \S/.test(t) || /^[\w-]+\/[\w.-]+$/.test(t) }

// ---------- the page of one

/// What the engine doesn't send yet. Each part is shown only when it is known.
export type Does = { kind: 'skill' | 'command' | 'server' | 'hook' | 'agent'; name: string; about: string }
export type More = { version?: string; maker?: string; from?: string; does?: Does[]; tools?: string[]; licence?: string; /** Its page on the internet. */ page?: string; /** Changed since it was added here. */ yours?: boolean; /** Gets the newer version of the catalogue. */ update?: () => void }
export const doesWord: Record<Does['kind'], string> = { skill: 'Skill', command: 'Command', server: 'App', hook: 'Hook', agent: 'Subagent' }
/// Where it is set up, for the page: "Your settings of Claude Code and Codex".
export function setUpIn(it: Item): string[] {
  const l = it.parts.flatMap((p) => p.of), by = (is: PlugOf['from']['is']) => l.filter((o) => o.from.is === is).map((o) => o.agent)
  return [
    by('you').length ? `Your settings of ${both(by('you'))}` : '',
    by('project').length ? 'The folder of this project' : '',
    ...[...new Set(l.flatMap((o) => (o.from.is === 'plugin' ? [shownName(o.from.name)] : [])))].map((n) => `The plugin ${n}`),
    by('account').length ? 'Your Claude account' : '',
    by('savrion').length ? 'Savrion' : '',
    by('written').length ? `Savrion, kept in ${both(by('written'))}` : '',
  ].filter(Boolean)
}
/// How to remove one that Savrion didn't add: the words, and a command to copy when there is one.
export function removeHow(it: Item): { t: string; run?: string } | null {
  const l = it.parts.flatMap((p) => p.of), you = l.filter((o) => o.from.is === 'you').map((o) => o.agent), name = it.name
  if (l.some((o) => o.from.is === 'plugin')) return { t: 'To remove it, remove its plugin.' }
  if (l.some((o) => o.from.is === 'account')) return { t: 'To remove it, go to the settings of your Claude account.' }
  if (l.some((o) => o.from.is === 'project')) return { t: 'To remove it, take it out of the folder of this project.' }
  if (!you.length) return null
  // A command to copy only for a name that means the same in every shell: letters, digits and . _ - @ : /, not starting with a dash.
  // Then it needs no quotes in bash, PowerShell or cmd. Any other name gets the words only.
  const safe = /^[A-Za-z0-9][A-Za-z0-9._@:/-]{0,127}$/.test(name)
  if (!safe && it.kind !== 'skill') return { t: it.kind === 'plugin' && you.includes('claude') ? 'To remove it, use claude plugin uninstall in a terminal with its name.' : `To remove it, use mcp remove in ${both(you)} with its name.` }
  if (it.kind === 'skill') return { t: `To remove it, delete its folder from the skills of ${both(you)}.` }
  if (it.kind === 'plugin') return you.includes('claude') ? { t: `To remove it, type this in a terminal${you.includes('codex') ? ', and remove it from Codex in Codex itself' : ''}:`, run: `claude plugin uninstall ${name}` } : { t: 'To remove it, remove it in Codex itself.' }
  return { t: `To remove it, type ${you.length > 1 ? 'these lines' : 'this'} in a terminal:`, run: you.map((a) => `${a} mcp remove ${name}`).join('\n') }
}
