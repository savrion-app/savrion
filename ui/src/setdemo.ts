import { burned } from './demo-accounts'
import { heldCalls } from './demo-held'
import type { HouseRule, Reply, Request, Task, UsageRow, World } from './types'

/// What the engine says for the pages of the settings, for the demo and the tests. ?unused: nothing was used and there are no rules. ?busy: a computer that is almost full. ?rulesfail: your rules can’t be read. ?usefail: what was used can’t be read. ?usewait: it never answers.
let rules: HouseRule[] | null = null
const own = (w: World): HouseRule[] => ([['Show prices in euros, with a comma', 0], ['Never change files in the refunds folder without asking me first', 0], ['Use the date helper that is there, don’t add a library', null], ['Write commit messages in English', null]] as [string, number | null][]).map(([text, p], i) => ({ id: `rule${i}`, text, on: i !== 2, projects: p === null || !w.projects[p] ? [] : [w.projects[p].id] }))
const live = (t: Task) => !t.deleted && ['working', 'starting', 'question', 'ready'].includes(t.state)
export function settle(r: Request, w: World, on: (k: string) => boolean): Reply | Promise<Reply> {
  const now = Math.floor(Date.now() / 3.6e6), none = on('unused')
  if (r.cmd === 'rules.set') { if (on('refuse')) throw { kind: 'other', text: 'The disk is full, so this couldn’t be saved', detail: null }; rules = r.args.rules.filter((x) => x.text.trim()); return { is: 'rules', rules } }
  if (r.cmd === 'rules.read' && on('rulesfail')) throw { kind: 'other', text: 'The file with your rules is locked by another program', detail: null }
  if (r.cmd === 'rules.read') return { is: 'rules', rules: (rules ??= none ? [] : own(w)) }
  if (r.cmd === 'usage.read') {
    if (on('usefail')) throw { kind: 'other', text: 'The file with your use is locked by another program', detail: null }
    if (on('usewait')) return new Promise(() => {})
    if (none) return { is: 'usage', rows: [], limits: [] }
    const rows: UsageRow[] = w.tasks.slice(0, 40).flatMap((t, i) => [0, 1, 2].map((k) => ({ task: t.id, project: t.project, title: t.title, agent: t.agent, model: t.model, hour: now - ((i * 37 + k * 5) % 330), input: 9000 + ((i * 7919) % 41_000), cached: 400_000 + ((i * 104_729) % 900_000), output: 3000 + ((i * 3571) % 19_000), turns: 1 + (i % 4), ms: 60_000 * (2 + (i % 9)) })))
    const peaks = { claude: [34, 48, 61, 43, 0, 11, 38, 56, 83, 49, 60, 0, 0, 39], codex: [42, 70, 100, 57, 0, 0, 63, 88, 100, 78, 90, 0, 0, 91] }
    // With ?burn, today's hours are the ones of the window (demo-accounts.ts).
    const hours = burned.filter((x) => x.hour <= now), mine = new Set(hours.map((x) => x.agent))
    return { is: 'usage', rows: rows.sort((a, b) => a.hour - b.hour), limits: [...(['claude', 'codex'] as const).flatMap((agent) => peaks[agent].map((used, i) => ({ agent, name: '5 hours', hour: now - (13 - i) * 24, used })).filter((x) => x.used && !(mine.has(x.agent) && x.hour === now))), ...hours].sort((a, b) => a.hour - b.hour) }
  }
  if (r.cmd === 'resources.read') {
    const GB = 1e9, loads = w.tasks.filter(live).slice(0, on('busy') ? 40 : 6).map((t, i) => ({ task: t.id, memory: Math.round((on('busy') ? 1.3 : 0.69) * GB / (1 + i * 0.4)), cpu: [9.2, 2.1, 4.4, 0, 1.7, 0][i % 6], programs: 3 + i, goes_on: (t.programs ?? []).filter((p) => p.state === 'running').map((p, k) => ({ id: p.id, name: p.name, memory: (142 - k * 31) * 1e6 })) }))
    return { is: 'resources', resources: { memory: 16.8 * GB, free: (on('busy') ? 0.4 : 5.2) * GB, cpu: on('busy') ? 97 : 23.4, loads: [...loads, { task: null, memory: 0.168 * GB, cpu: 0.8, programs: 7, goes_on: [] }] } }
  }
  return { is: 'storage', storage: { folder: 'C:\\Users\\Sam\\AppData\\Local\\Savrion', chats: none ? 0 : 214e6, files: none ? 0 : 38e6, desks: none ? 0 : 61e6, held: heldCalls.sum(w, on), other: 12e6, free: on('busy') ? 9.4e9 : 214e9, size: 512e9, copies: none ? [] : w.tasks.slice(0, 30).map((t, i) => ({ task: t.id, size: (420 - i * 11) * 1e6 })) } }
}
