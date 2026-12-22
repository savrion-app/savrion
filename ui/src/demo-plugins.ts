import { skillsOf } from './demo-prompt'
import { ready, skillsDemo } from './demo-skills'
import type { AgentKind, BroughtItem, Change, Id, Plug, PlugFrom, PlugOf, PlugPlan, PlugState, Reply, Request, World } from './types'

/// Skills, tool servers and plugins. Like demo.ts it's never part of the real app.
/// ?signwait: a sign-in waits until you stop it. ?signno: the service says no. ?signbad: it doesn't work. ?signold: one that expired.
/// ?noplugs: none. ?plugbad: a file can't be read. ?plugfail: the list can't be read, the first time. ?manyplugs: 60 skills and 10 servers more. ?messy: a real computer, with 12 plugins, 9 servers of which 5 want a sign-in, and 40 skills. ?plugswitchfail: the first switch doesn't work.

type Needs = { brought: (project: Id) => BroughtItem[]; on: (k: string) => boolean; wait: (ms: number) => Promise<unknown>; no: (text: string) => never; long: (s: string) => string; changes: (c: Change) => void; world: World }
const STUCK = { asks: 'It’s in the folder of this project. It’s used when you say yes to it.', changed: 'It changed since you said yes, so it waits until you say yes to it again.', no: 'You said no to this one.' }
/// A computer that was used for a year: many of everything, long names, old ones that broke, and half of it signed out.
function messy(plug: (id: string, name: string, about: string, l: PlugOf[], c?: Partial<Plug>) => Plug, of: (agent: AgentKind, from: PlugFrom, c?: Partial<PlugOf>) => PlugOf, you: PlugFrom, seen: (state: PlugState, min: number) => PlugOf['seen']): Plug[] {
  const both = (i: number, c: Partial<PlugOf> = {}) => (i % 3 === 2 ? [of('claude', you, c), of('codex', you, c)] : [of(i % 3 ? 'codex' : 'claude', you, c)])
  const signs = [['sentry', 'mcp.sentry.dev'], ['linear', 'mcp.linear.app'], ['notion-workspace-of-the-old-company', 'mcp.notion.com'], ['figma', 'mcp.figma.com'], ['atlassian', 'mcp.atlassian.com']]
  const packs = ['frontend-design', 'commit-commands', 'code-review', 'feature-dev', 'security-guidance', 'pr-review-toolkit', 'hookify', 'plugin-dev', 'ralph-loop', 'typescript-lsp', 'explanatory-output-style', 'claude-md-management']
  const words = ['release-notes', 'db-migrate', 'pdf', 'docx', 'xlsx', 'pptx', 'brand-guidelines', 'canvas-design', 'mcp-builder', 'webapp-testing']
  return [
    ...signs.map(([n, at], i) => plug(`server:${n}`, n, `Online, at ${at}`, [of(i % 2 ? 'codex' : 'claude', you, { runs: `https://${at}/mcp`, seen: seen({ is: 'sign_in', how: `${i % 2 ? 'codex' : 'claude'} mcp login ${n}` }, 12 + i) })])),
    plug('server:postgres', 'postgres', 'Runs postgres-mcp on this computer', both(1, { runs: 'uvx postgres-mcp …', names: ['DATABASE_URL'], seen: seen({ is: 'failed', why: 'Its program isn’t on this computer.' }, 300) })),
    plug('server:filesystem', 'filesystem', 'Runs @modelcontextprotocol/server-filesystem on this computer', both(2, { runs: 'npx -y @modelcontextprotocol/server-filesystem "D:\\Old laptop\\Documents"', seen: seen({ is: 'failed', why: 'It stopped right away: Error accessing directory D:\\Old laptop\\Documents: ENOENT: no such file or directory' }, 1500) })),
    plug('server:playwright', 'playwright', 'Runs @playwright/mcp on this computer', both(2, { runs: 'npx -y @playwright/mcp@latest', seen: seen({ is: 'works' }, 12) })),
    plug('server:context7', 'context7', 'Runs @upstash/context7-mcp on this computer', both(0, { runs: 'npx -y @upstash/context7-mcp', seen: seen({ is: 'works' }, 12) })),
    ...packs.map((n, i) => plug(`plugin:${n}`, n, i % 4 ? 'From the marketplace claude-plugins-official' : '', [of('claude', you, { off: i % 5 === 4 })], { brings: [`${i + 1} skills`] })),
    ...Array.from({ length: 40 }, (_, i) => plug(`skill:${words[i % 10]}-${i}`, i < 10 ? words[i] : `${words[i % 10]}-${['old', 'v2', 'copy'][Math.floor(i / 10) - 1]}`, i % 7 === 3 ? '' : i % 7 === 5 ? 'Use this skill whenever the user wants to do anything with these files. This includes reading, combining, splitting, rotating, watermarking, filling in forms, and also when the user only mentions such a file without asking for something.' : 'Use this when the user asks for it by name', both(i))),
  ]
}
export function plugsDemo({ brought, on, wait, no, long, changes, world }: Needs) {
  const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString()
  const of = (agent: AgentKind, from: PlugFrom, c: Partial<PlugOf> = {}): PlugOf => ({ agent, from, stuck: null, never: false, off: false, runs: null, names: [], seen: null, ...c })
  const plug = (id: string, name: string, about: string, l: PlugOf[], c: Partial<Plug> = {}): Plug => ({ id, kind: id.split(':')[0] as Plug['kind'], name: long(name), about: long(about), of: l, brings: [], everywhere: true, here: null, added: false, ...c })
  const you: PlugFrom = { is: 'you' }, pack: PlugFrom = { is: 'plugin', name: 'frontend-design' }, seen = (state: PlugState, min: number) => ({ state, at: ago(min) })
  const PACK = 'It comes with this plugin. Switch the plugin off to leave it out.'
  const list: Plug[] = on('noplugs') ? [] : [
    plug('server:playwright', 'playwright', 'Runs @playwright/mcp on this computer', [of('claude', you, { runs: 'npx -y @playwright/mcp@latest', seen: seen({ is: 'works' }, 12) }), of('codex', you, { runs: 'npx -y @playwright/mcp@latest', seen: seen({ is: 'works' }, 180) })]),
    plug('server:sentry', 'sentry', 'Online, at mcp.sentry.dev', [of('claude', you, { runs: 'https://mcp.sentry.dev/mcp', names: ['Authorization'], seen: { ...seen({ is: 'sign_in', how: 'claude mcp login sentry' }, 12), sign: on('signold') ? 'expired' : null } })]),
    plug('server:postgres', 'postgres', 'Runs postgres-mcp on this computer', [of('codex', you, { runs: 'uvx postgres-mcp …', names: ['DATABASE_URL'], seen: seen({ is: 'failed', why: 'Its program isn’t on this computer.' }, 300) })]),
    plug('server:claude.ai gmail', 'Gmail', 'Online, through your account at Claude', [of('claude', { is: 'account' }, { stuck: 'It comes from your account at Claude. Switch it off there.', seen: seen({ is: 'works' }, 12) })]),
    plug('plugin:frontend-design', 'frontend-design', 'Makes web pages that don’t look made by a machine', [of('claude', you)], { brings: ['2 skills', '1 tool server'] }),
    plug('codex-plugin:frontend-design', 'frontend-design', 'Makes web pages that don’t look made by a machine', [of('codex', you)], { kind: 'plugin', brings: ['2 skills'], everywhere: false }),
    plug('plugin:commit-commands', 'commit-commands', 'Commits, pushes and opens pull requests', [of('claude', you, { off: true })], { brings: ['3 skills'] }),
    plug('skill:release-notes', 'release-notes', 'Writes what changed since the last version, in words a customer understands.', [of('claude', you), of('codex', you)]),
    plug('skill:db-migrate', 'db-migrate', 'Makes a migration for the database and tries it on a copy first.', [of('claude', you)]),
    plug('skill:frontend-design:design', 'design', 'Chooses colours and type before it writes a page', [of('claude', pack, { stuck: PACK })]),
    ...(on('manyplugs') ? [
      ...[['github', 'Online, at api.githubcopilot.com'], ['linear', 'Online, at mcp.linear.app'], ['figma', 'Online, at mcp.figma.com'], ['notion', 'Online, at mcp.notion.com'], ['stripe', 'Online, at mcp.stripe.com'], ['supabase', 'Online, at mcp.supabase.com'], ['redis', 'Runs redis-mcp-server on this computer'], ['cloudflare', 'Online, at bindings.mcp.cloudflare.com'], ['vercel', 'Online, at mcp.vercel.com'], ['context7', 'Runs @upstash/context7-mcp on this computer']].map(([n, about], i) => plug(`server:${n}`, n, about, [of('claude', you, { seen: seen({ is: 'works' }, 30 + i) }), ...(i % 3 ? [of('codex', you)] : [])])),
      ...Array.from({ length: 60 }, (_, i) => plug(`skill:many-${i}`, `skill-${i}`, 'One of many', [of(i % 2 ? 'codex' : 'claude', you)])),
    ] : []),
  ]
  if (on('messy')) list.splice(0, list.length, ...messy(plug, of, you, seen))
  const skills = skillsDemo({ on, wait, no, list, plug, of })
  const own: Plug[] = [
    plug('skill:orders', 'orders', 'How an order goes through this shop', [of('codex', { is: 'project' })]),
    plug('server:shop-db', 'shop-db', 'Runs scripts/db.js on this computer', [of('claude', { is: 'project' }, { runs: 'node scripts/db.js' })]),
  ]
  const mine = (project: Id) => { const b = brought(project); return (b.length ? b.map((i) => plug(i.id, i.name, i.about, i.agents.map((a) => of(a, { is: 'project' }, { runs: i.kind === 'server' ? i.runs[0] : null, brought: i.state, never: i.state !== 'yes', stuck: i.state === 'yes' ? null : STUCK[i.state] })))) : own.map((p) => ({ ...p, of: p.of.map((o) => ({ ...o, brought: 'yes' as const })) }))) }
  const here = new Map<Id, Map<string, boolean>>(); let gone: Plug | null = null, signing: (() => void) | null = null, fails = on('plugfail'), stuck = on('plugswitchfail')
  const page = (project: Id | null): Reply => ({ is: 'plugins', page: {
    plugs: [...list, ...(project && list.length ? mine(project) : [])].map((p) => ({ ...p, here: here.get(project ?? '')?.get(p.id) ?? null })),
    trouble: on('plugbad') ? [{ agent: 'codex', file: 'C:\\Users\\sam\\.codex\\config.toml', why: 'It can’t be read. Something is wrong at line 14.' }] : [], ready, skills: [...skills.kept],
  } })
  /// What is off leaves the / menu.
  const menu = () => { for (const p of world.projects) for (const l of skillsOf(p.id)) changes({ is: 'skills', list: { ...l, skills: l.skills.filter((s) => { const x = list.find((x) => x.id === `skill:${s.name}`); return !x || (here.get(p.id)?.get(x.id) ?? x.everywhere) }) } }) }
  const plan = (text: string, name: string | null): PlugPlan => {
    const t = text.trim().replace(/^(claude|codex) mcp add \S+ -- /, ''), online = /^https:\/\//.test(t)
    if (/api[-_]?key|token=/i.test(t)) return no('This has a key in it. Leave the key out, and put it in an environment variable.')
    if (!online && !/^(npx|uvx|node|docker) /.test(t)) return no('This isn’t a link or a command of a tool server.')
    const n = name ?? (online ? new URL(t).hostname.split('.').at(-2)! : t.split(/[\s/@]+/).find((w) => !/^(npx|uvx|node|docker|-y|)$/.test(w) && w !== 'latest') ?? 'server'), run = (a: AgentKind) => (online ? a === 'claude' ? `claude mcp add --scope user --transport http ${n} ${t}` : `codex mcp add --url ${t} ${n}` : `${a} mcp add ${a === 'claude' ? '--scope user ' : ''}${n} -- ${t}`)
    if (!/^[\w-]+$/.test(n)) return no('A name can only have letters, numbers, - and _.')
    return { name: n, runs: t, online, source: online ? new URL(t).hostname : `npm, ${t.split(' ').at(-1)!.replace(/@latest$/, '')}`, names: on('plugnames') ? [{ name: 'GITHUB_TOKEN', there: true }, { name: 'SENTRY_URL', there: false }] : [], notes: t.includes('@latest') ? ['It takes the newest version each time, so it can change without you seeing it.'] : [], commands: (['claude', 'codex'] as AgentKind[]).map((agent) => ({ agent, command: run(agent), no: null })) }
  }
  return async (r: Request): Promise<Reply | null> => {
    switch (r.cmd) {
      case 'plugins.read': if (fails) { fails = false; return no('The settings of Claude Code and Codex can’t be read now.') } return page(r.args.project)
      case 'plugins.switch': {
        await wait(160)
        if (stuck) { stuck = false; return no('Savrion couldn’t save the choice, because the disk is full. Make some room and try again.') }
        const { id, project, on } = r.args, p = [...list, ...own].find((p) => p.id === id)!
        if (project) { const m = here.get(project) ?? new Map<string, boolean>(); if (on === null || on === p.everywhere) m.delete(id); else m.set(id, on); here.set(project, m) } else p.everywhere = !!on
        menu(); return page(project)
      }
      case 'plugins.check':
        await wait(900); for (const p of list) if (r.args.ids.includes(p.id)) p.of = p.of.map((o) => ({ ...o, seen: { state: p.name === 'postgres' || p.name === 'sentry' && o.seen?.sign !== 'in' ? o.seen!.state : { is: 'works' }, at: new Date().toISOString(), sign: o.seen?.sign ?? null } }))
        return page(r.args.project)
      // No browser and no service: the page is a made-up one, and `openUrl` of the demo opens nothing.
      case 'plugins.signin': {
        const { id, agent, project } = r.args, p = list.find((x) => x.id === id), o = p?.of.find((x) => x.agent === agent)
        if (!p || !o) return no('This isn’t in the list anymore.')
        await wait(150); changes({ is: 'plug_signin', id, agent, url: `https://auth.${p.name.replace(/^claude\.ai /, '')}.example/authorize?state=demo` })
        if (on('signwait')) await new Promise<void>((f) => { signing = f }).then(() => no('You stopped the sign-in.')); else await wait(1100)
        if (on('signbad')) return no('This service only lets in programs that it knows, and this agent isn’t one of them.')
        const state: PlugState = on('signno') ? { is: 'sign_in', how: `${agent} mcp login ${p.name}` } : { is: 'works' }
        p.of = p.of.map((x) => (x === o ? { ...x, seen: { state, at: new Date().toISOString(), sign: on('signno') ? 'refused' : 'in' } } : x))
        return page(project)
      }
      case 'plugins.signin.stop': signing?.(); signing = null; return { is: 'done' }
      case 'plugins.signout': {
        const { id, agent, project } = r.args, p = list.find((x) => x.id === id)
        await wait(300); if (p) p.of = p.of.map((x) => (x.agent === agent ? { ...x, seen: { state: { is: 'sign_in', how: `${agent} mcp login ${p.name}` }, at: new Date().toISOString(), sign: null } } : x))
        return page(project)
      }
      case 'plugins.look': return { is: 'plugin_plan', plan: plan(r.args.text, r.args.name) }
      case 'plugins.add': {
        const { text, name, agents, write, project } = r.args, p = plan(text, name), id = `server:${name.toLowerCase()}`
        await wait(200); if (list.some((x) => x.id === id)) return no(`Claude Code already has one with the name ${name}. Choose another name.`)
        list.unshift(plug(id, name, p.online ? `Online, at ${p.source}` : 'Runs a program on this computer', agents.map((a) => of(a, { is: write ? 'written' : 'savrion' }, { runs: p.runs })), { added: true, everywhere: !project })); if (project) here.set(project, new Map([...(here.get(project) ?? []), [id, true]]))
        return page(project)
      }
      case 'skills.look': return { is: 'skill_plan', plan: await skills.look(r.args.from) }
      case 'skills.add': {
        const { stamp, skills: names, agents, project } = r.args, ids = await skills.add(stamp, names, agents, !project)
        if (project) { const m = here.get(project) ?? new Map<string, boolean>(); for (const id of ids) m.set(id, true); here.set(project, m) }
        return page(project)
      }
      case 'plugins.remove': { if (skills.remove(r.args.id)) return page(r.args.project); const i = list.findIndex((p) => p.id === r.args.id); gone = { ...list[i], of: list[i].of.map((o) => ({ ...o, seen: null })) }; list.splice(i, 1); return page(r.args.project) }
      case 'plugins.back': if (skills.back(r.args.id)) return page(r.args.project); if (gone) list.unshift(gone); gone = null; return page(r.args.project)
      default: return null
    }
  }
}
