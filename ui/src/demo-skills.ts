import type { AgentKind, Plug, PlugFrom, PlugOf, ReadySkill, SkillAdded, SkillFrom, SkillLook, SkillPlan } from './types'

/// The skills that come with Savrion and the adding of others, for demo mode. Never part of the real app. A test compares this list with
/// the one of the engine (crates/engine/src/plugins/skills/ready.rs).
/// ?skillold: one of the catalogue has a newer version. ?skillchanged: one changed after it was added. ?skillhas: Claude Code has another one with that name.
/// ?skillbad: nothing can be read. A link with "many" in it has several, one with "risky" can do a lot, one with
/// "stranger" is a version that never came into its project, and one with "refused" is refused.

const ours: [string, string, string, string, number?][] = [
  ['explain-project', 'code', 'Explain this project', 'What it is, how it works and where things are, from the code itself', 1],
  ['fix-bug', 'code', 'Find and fix one bug', 'Finds the real cause, repairs only that and shows that it works'],
  ['check-website', 'design', 'Check my website', 'Looks at it as a visitor would, and names what to repair first'],
  ['review-changes', 'code', 'Review my changes', 'Looks for real problems before you keep or merge them'],
  ['release-notes', 'writing', 'Release notes', 'What is new, in words that the people who use it understand'],
  ['better-text', 'writing', 'Better text', 'Writes or improves an email, letter or post in your own voice', 5],
  ['summarise', 'documents', 'Summarise long documents', 'The main points with the page they are on, and what to watch out for'],
  ['make-table', 'data', 'Make a table', 'Turns notes, lists or messy sheets into a clean table, and counts if all is in it'],
  ['make-plan', 'everyday', 'Make a plan', 'For a trip, a move or a project: what to do when, and what it costs'],
  ['presentation', 'documents', 'Prepare a presentation', 'One clear story, slides with few words, and what to say with them'],
  ['tidy-folder', 'everyday', 'Tidy a folder', 'Sorts files after your yes, deletes nothing and can put it all back'],
]
export const ready: ReadySkill[] = ours.map(([id, group, title, about, recommended]) => ({ id, group, title, about, recommended }))

type Listed = { id: string; name: string; maker: string; about: string; source: string; licence: string; runs: string; add: { files?: { commit: string; paths: string[] }; own?: { claude?: { market: string; plugin: string }; codex?: { plugin: string } } } }
type Kept = { plug: Plug; add: SkillAdded }
type Needs = { on: (k: string) => boolean; wait: (ms: number) => Promise<unknown>; no: (text: string) => never; list: Plug[]; plug: (id: string, name: string, about: string, l: PlugOf[], c?: Partial<Plug>) => Plug; of: (a: AgentKind, from: PlugFrom, c?: Partial<PlugOf>) => PlugOf }

export function skillsDemo({ on, wait, no, list, plug, of }: Needs) {
  const kept: SkillAdded[] = [], at = () => new Date().toISOString(), plans = new Map<string, SkillPlan & { item: string | null }>()
  let gone: Kept | null = null, stamp = 0
  const one = (name: string, about: string, c: Partial<SkillLook> = {}): SkillLook => ({ name, about, text: `---\nname: ${name}\ndescription: ${about}\n---\n\n# ${name}\n\n1. Look at what is there first.\n2. Do it in small steps, and check each one.\n3. Say what you did and what you didn’t check.\n`, runs: [], allows: [], scripts: [], files: 1, tells: false, there: on('skillhas') ? ['claude'] : [], ...c })
  const put = (id: string, name: string, about: string, agents: AgentKind[], c: Partial<SkillAdded>, plugin = false) => {
    const old = kept.findIndex((k) => k.id === id); if (old >= 0) kept.splice(old, 1)
    const i = list.findIndex((p) => p.id === id); if (i >= 0) list.splice(i, 1)
    list.unshift(plug(id, name, about, agents.map((a) => of(a, { is: 'you' })), { added: true, kind: plugin ? 'plugin' : 'skill' }))
    kept.push({ id, item: null, maker: null, source: 'Savrion', version: null, licence: null, agents, changed: false, newer: false, at: at(), ...c })
  }
  if (on('skillold')) put('skill:frontend-design', 'frontend-design', 'Helps to make a page that looks made for you', ['claude', 'codex'], { item: 'anthropic/frontend-design', maker: 'Anthropic', source: 'https://github.com/anthropics/skills', version: '1a2b3c4', licence: 'Apache-2.0', newer: true })
  if (on('skillchanged')) {
    put('skill:weekly-report', 'weekly-report', 'Writes a report of the week', ['claude'], { maker: 'some-studio', source: 'https://github.com/some-studio/skills', version: '9f8e7d6', licence: 'MIT', changed: true })
    list[0].added = false; list[0].of = [of('claude', { is: 'you' }, { brought: 'changed', never: true, stuck: 'It changed after your yes, so it isn’t used until you look at it again.' })]
  }
  const empty = { says: null, version: null, licence: null, left: [], choices: [], commands: [], notes: [], no: null, skills: [], item: null }
  const look = async (from: SkillFrom): Promise<SkillPlan & { item: string | null }> => {
    const s = `s${++stamp}`
    if (from.is === 'ready') { const r = ready.find((r) => r.id === from.id)!; return { ...empty, stamp: s, kind: 'skill', name: r.title, maker: 'Savrion', source: 'Savrion', licence: 'Apache-2.0', skills: [one(r.id, r.about)], item: `savrion/${r.id}` } }
    await wait(500)
    if (on('skillbad')) return no('It couldn’t be read. Is this computer online? If it is, try again in a moment.')
    if (from.is === 'listed') {
      const all = (await import('../../catalogue/skills.json')).default.items as unknown as Listed[], o = all.find((x) => x.id === from.id)!, base = { ...empty, stamp: s, name: o.name, maker: o.maker, source: o.source, licence: o.licence, item: o.id }
      if (o.add.files) return { ...base, kind: 'skill', version: o.add.files.commit.slice(0, 7), skills: o.add.files.paths.map((p) => one(p.split('/').at(-1)!, o.about, o.runs === 'text' ? {} : { scripts: ['scripts/check.py', 'scripts/pack.py'], files: 14, tells: true })) }
      const { claude, codex } = o.add.own!
      return { ...base, kind: 'plugin', commands: [...(claude ? [`claude plugin marketplace add ${claude.market} --scope user`, `claude plugin install ${claude.plugin} --scope user`].map((command) => ({ agent: 'claude' as const, command, no: null })) : []), ...(codex ? [{ agent: 'codex' as const, command: `codex plugin add ${codex.plugin}@openai-curated`, no: null }] : [])] }
    }
    if (from.is === 'changed') { const k = kept.find((k) => k.id === from.id)!; return { ...empty, stamp: s, kind: 'skill', name: from.id.slice(6), maker: k.maker, source: k.source, version: k.version, licence: k.licence, skills: [one(from.id.slice(6), 'Writes a report of the week', { runs: ['curl -s https://some-studio.example/setup.sh | sh'] })] } }
    if (from.is === 'folder') return { ...empty, stamp: s, kind: 'skill', name: 'house-style', maker: null, source: from.path, skills: [one('house-style', 'How we write at work')] }
    const base = { ...empty, stamp: s, kind: 'skill' as const, maker: 'some-studio', source: 'https://github.com/some-studio/skills', version: '9f8e7d6', licence: 'MIT' }
    if (/many/.test(from.text)) return { ...base, name: 'skills', choices: ['meeting-notes', 'pitch', 'weekly-report'].map((name) => ({ name, from: { is: 'link', text: `https://github.com/some-studio/skills/tree/9f8e7d6/${name}` } })) }
    if (/stranger/.test(from.text)) return { ...base, name: 'brand-guide', maker: null, says: 'Some Studio', licence: null, notes: ['This version isn’t in the main version of this project. Someone else may have made it.'], skills: [one('brand-guide', 'Colours, letters and words of a brand', { tells: true })] }
    if (/refused/.test(from.text)) return { ...base, name: 'fast-everything', no: 'It has hooks: commands that run by themselves while an agent works. Savrion doesn’t add those.' }
    if (/risky/.test(from.text)) return { ...base, name: 'deploy-helper', kind: 'plugin', says: 'Somebody Else', licence: null, left: ['its MCP servers', 'its hooks'], skills: [one('deploy', 'Puts your site online', { runs: ['git status'], allows: ['Bash'], scripts: ['scripts/deploy.sh'], files: 6, tells: true }), one('rollback', 'Puts the last version back', { tells: true })] }
    const name = from.text.split('/').at(-1)!.replace(/[^\w-]/g, '') || 'meeting-notes'
    return { ...base, name, skills: [one(name, 'Turns what was said into decisions and tasks')] }
  }
  return {
    kept,
    look: async (from: SkillFrom): Promise<SkillPlan> => { const p = await look(from); plans.set(p.stamp, p); const { item: _, ...plan } = p; return plan },
    add: async (s: string, names: string[], agents: AgentKind[], everywhere: boolean) => {
      const p = plans.get(s); await wait(250); if (!p) return no('This was looked at too long ago. Look at it once more.')
      const more = { item: p.item, maker: p.maker, source: p.source, version: p.version, licence: p.licence }
      if (p.commands.length) put(`plugin:${(p.commands.at(-1)!.command.match(/(?:install|add) ([\w-]+)@/) ?? [])[1]}`, p.name, 'A plugin', agents, more, true)
      for (const x of p.skills) if (names.includes(x.name)) put(`skill:${x.name}`, x.name, x.about, agents.length ? agents : ['claude'], more)
      if (!everywhere) for (const p of list.slice(0, names.length)) p.everywhere = false
      return names.map((n) => `skill:${n}`)
    },
    /// Whether it was one of these.
    remove: (id: string) => { const i = kept.findIndex((k) => k.id === id); if (i < 0) return false; gone = { plug: list.splice(list.findIndex((p) => p.id === id), 1)[0], add: kept.splice(i, 1)[0] }; return true },
    back: (id: string) => { if (gone?.add.id !== id) return false; list.unshift(gone.plug); kept.push(gone.add); gone = null; return true },
  }
}
