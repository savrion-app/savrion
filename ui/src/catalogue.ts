import type { PlugKind, ReadySkill } from './types'

/// What people can add: skills, plugins and services. The lists are files in `catalogue/` of the project, built into the app. Nothing
/// is asked of the internet for them. `node catalogue/refresh.mjs` brings the numbers up to date. Without drawing anything.

export type Group = 'code' | 'design' | 'writing' | 'documents' | 'data' | 'marketing' | 'work' | 'everyday'
export type Used = { what: 'installs' | 'stars' | 'users' | 'customers' | 'downloads'; n: number; /** Who counted: claude, skills_sh, github, npm, or the maker. */ of?: string; /** The page with the number. */ from: string; at: string }
type Files = { repo: string; commit: string; paths: string[] }
type Own = { claude?: { market: string; plugin: string }; codex?: { plugin: string } }
export type Offer = {
  id: string; kind: PlugKind; name: string; maker: string
  /// official: by Anthropic or OpenAI, or by the maker of the service or tool it is about.
  by: 'savrion' | 'official' | 'community'
  about: string; group: Group; source: string
  /// null only for a service on the internet: then its own terms count.
  licence: string | null
  /// Only text, files that can run, a program on this computer, or a website.
  runs: 'text' | 'scripts' | 'program' | 'online'
  used?: Used[]; updated?: string; recommended?: number
  /// Where its numbers are looked up. Only for refresh.mjs.
  count?: { claude?: string; skills_sh?: string[] }
  add: { ready: string } | { files: Files } | { own: Own } | { text: string; names?: string[] }
  // Only for a service.
  /// The page of the service itself where the address was read, and when.
  docs?: string; checked?: string
  /// Whether it can also change things there. Left out: not known, and then nothing is said.
  changes?: boolean
  /// Who gets what an agent asks, in one line.
  sees?: string
  signin?: 'browser' | 'none' | 'key'
  /// Only when it doesn't work in both.
  agents?: ('claude' | 'codex')[]
  needs?: string
}

export const groups: [Group, string][] = [['code', 'Code'], ['design', 'Design'], ['writing', 'Writing'], ['documents', 'Documents'], ['data', 'Data'], ['marketing', 'Marketing'], ['work', 'Work'], ['everyday', 'Everyday']]

/// Both files, read when the screen opens.
export async function offers(): Promise<Offer[]> {
  const [skills, services] = await Promise.all([import('../../catalogue/skills.json'), import('../../catalogue/services.json')])
  return [...skills.default.items, ...services.default.items] as unknown as Offer[]
}
/// Savrion's own, as the engine tells them.
export const fromReady = (l: ReadySkill[]): Offer[] => l.map((r) => ({ id: `savrion/${r.id}`, kind: 'skill', name: r.title, maker: 'Savrion', by: 'savrion', about: r.about, group: r.group as Group, source: '', licence: 'Apache-2.0', runs: 'text', recommended: r.recommended ?? undefined, add: { ready: r.id } }))

// ---------- most used first

const measure = (u: Used) => `${u.what} ${u.of ?? ''}`
/// Installs, stars and customers can't be compared, so each one is ranked among its own kind: 1 for the most, down to nearly 0.
/// How often something is installed says more than how many people like the project it comes from.
export function scores(list: Offer[]): Map<string, number> {
  const all = new Map<string, number[]>(), out = new Map<string, number>()
  for (const o of list) for (const u of o.used ?? []) all.set(measure(u), [...(all.get(measure(u)) ?? []), u.n])
  const place = (u: Used) => { const l = all.get(measure(u))!; return l.filter((n) => n <= u.n).length / l.length }
  const mean = (l: Used[]) => l.reduce((s, u) => s + place(u), 0) / l.length
  for (const o of list) {
    const stars = (o.used ?? []).filter((u) => u.what === 'stars'), use = (o.used ?? []).filter((u) => u.what !== 'stars')
    out.set(o.id, use.length ? mean(use) * (stars.length ? .8 : 1) + (stars.length ? mean(stars) * .2 : 0) : stars.length ? mean(stars) * .7 : 0)
  }
  return out
}
export function mostUsed(list: Offer[], all = list): Offer[] {
  const s = scores(all)
  return [...list].sort((a, b) => s.get(b.id)! - s.get(a.id)! || a.name.localeCompare(b.name))
}
export const recommended = (list: Offer[]) => list.filter((o) => o.recommended).sort((a, b) => a.recommended! - b.recommended!).slice(0, 8)

// ---------- words

/// 1319975 becomes 1.3M, and never more than it is.
export const few = (n: number) => { const cut = (x: number) => (x < 10 ? Math.floor(x * 10) / 10 : Math.floor(x)); return n >= 1e6 ? `${cut(n / 1e6)}M` : n >= 1e3 ? `${cut(n / 1e3)}k` : `${n}` }
const counted: Record<string, string> = { claude: 'Anthropic, for Claude Code', skills_sh: 'skills.sh', github: 'GitHub', npm: 'npm', pypi: 'PyPI' }
const day = (at: string) => new Date(`${at}T12:00:00`).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' })
/// The one number in a row: how much it is used, or else how many people starred it. Its source and date come along.
export function number(o: Offer): { t: string; full: string } | null {
  const u = (o.used ?? []).filter((x) => x.what !== 'stars').sort((a, b) => b.n - a.n)[0] ?? o.used?.[0]
  if (!u) return null
  const word = { installs: 'installs', stars: 'stars', users: 'users', customers: 'customers', downloads: 'downloads a week' }[u.what]
  return { t: `${few(u.n)} ${word}`, full: `${u.n.toLocaleString('en-US')} ${word}${u.what === 'stars' ? ' for the whole project' : ''}, counted by ${counted[u.of ?? ''] ?? o.maker} on ${day(u.at)}` }
}
export const byWord = { savrion: 'By Savrion', official: 'Official', community: 'Community' }
export const runsWord = { text: 'Only text that agents read', scripts: 'Has files that an agent can run', program: 'Runs programs on this computer', online: 'Connects to a website' }

// ---------- finding

const host = (u?: string) => { try { return u ? new URL(u).hostname : '' } catch { return '' } }
const text = (o: Offer) => [o.name, o.maker, o.about, o.id.replace(/[/-]/g, ' '), byWord[o.by], groups.find((g) => g[0] === o.group)?.[1], host(o.source), host(o.docs), 'files' in o.add ? o.add.files.paths.map((p) => p.split('/').pop()).join(' ') : ''].join('\n').toLowerCase()
/// Every word has to be somewhere in it. One whose name begins with it comes first.
export function search(list: Offer[], q: string): Offer[] {
  const all = q.toLowerCase().split(/\s+/).filter(Boolean), sorted = mostUsed(list)
  const hit = sorted.filter((o) => { const t = text(o); return all.every((w) => t.includes(w)) }), first = (o: Offer) => o.name.toLowerCase().startsWith(all[0] ?? '')
  return [...hit.filter(first), ...hit.filter((o) => !first(o))]
}
