import { resetsDemo } from './demo-resets'
import type { Account, AgentInfo, Brought, BroughtItem, Cap, Change, Id, Question, Reply, Request, Task, UsageLimit, World } from './types'

/// More than one account, limits that the user set, and what a project brings. Like demo.ts it's never part of the real app.
/// ?accounts: two more accounts, one of them not signed in. ?caps: three limits. ?brings: the project has its own skills and servers.
/// ?capped: the task with "Fix double charge" stands at a limit. ?brought: one of them changed since the yes.

type Needs = { on: (k: string) => boolean; wait: (ms: number) => Promise<unknown>; no: (text: string) => never; long: (s: string) => string; changes: (c: Change) => void; world: World; agents: AgentInfo[]; id: (p: string) => Id; set: (t: Task, c: Partial<Task>) => void }
export function accountsDemo({ on, wait, no, long, changes, world, agents, id, set }: Needs) {
  const account = (agent: string, aid: Id, name: string, x: Partial<Account> = {}): Account => ({ id: aid, name: long(name), folder: `C:\\Users\\Sam\\AppData\\Local\\Savrion\\accounts\\${agent}-${name.toLowerCase()}`, ours: true, signed_in: true, models: [], limits: [], same: false, has: { skills: 0, plugins: 0, servers: 0, rules: false, lacks: [] }, projects: [], ...x })
  const of = (k: string) => agents.find((a) => a.kind === k)!
  for (const a of agents) if (a.kind === 'claude' || a.kind === 'codex') Object.assign(a, { accounts: [], usual: null, counts: on('keyonly') || on('key') ? ['tokens', 'money'] : ['tokens'] })
  const shared = { skills: 12, plugins: 3, servers: 2, rules: true, lacks: ['Not here, because there is a key in its settings: sentry. Set it up in this account too, if you need it.'] }
  if (on('accounts')) {
    of('claude').accounts = [account('claude', 'acc-work', 'Work', { limits: [{ name: '5 hours', used: 12, resets: new Date(Date.now() + 1.1e7).toISOString() }, { name: 'Week', used: 64, resets: null }], same: true, has: shared })]
    if (of('codex')) of('codex').accounts = [account('codex', 'acc-client', 'Client', { signed_in: false })]
    of('claude').usual = 'Personal'
  }
  // ?use=0,40,85,100,x: the plan rings at these numbers, for pictures. Claude, its Work account, Codex, its Work and its Home account.
  // x: the last number is from before the plan started again, so how much is used now isn't known. 40@3.5: it starts again in 3.5 hours.
  // off as the third: no Codex. ?burn: the first account of each agent has been used at a steady pace since its window started, the
  // others were used earlier and rest now. The usage graph gets the numbers of each hour, and the pace is known.
  const use = new URLSearchParams(location.search).get('use')?.split(',')
  let paces: Record<string, unknown> | null = null
  if (use) {
    const reset = (h: number) => new Date(Date.now() + h * 3.6e6).toISOString(), lim = (v: string | undefined, h: number) => { const [u, hh] = v?.includes('@') ? [v.split('@')[0], +v.split('@')[1]] : [v, h]; return u === 'x' ? [{ name: '5 hours', used: 64, resets: reset(-1) }] : u && u !== 'off' ? [{ name: '5 hours', used: +u, resets: reset(hh) }] : [] }
    of('claude').limits = lim(use[0], 3.2); of('claude').accounts = use[1] ? [account('claude', 'acc-work', 'Work', { limits: lim(use[1], 1.4) })] : []
    if (use[1]) of('claude').usual ||= 'Personal'
    of('codex').limits = lim(use[2], 2.1); of('codex').accounts = [...(use[3] ? [account('codex', 'acc-cwork', 'Work', { limits: lim(use[3], 0.6) })] : []), ...(use[4] ? [account('codex', 'acc-home', 'Home', { limits: lim(use[4], 4) })] : [])]
    if (use[2] === 'off') Object.assign(of('codex'), { version: null, found: false, accounts: [] })
    if (on('burn')) paces = burn(agents)
    // A new number for Claude, as after a turn: `dispatchEvent(new CustomEvent('demo-use', { detail: 72 }))`.
    window.addEventListener('demo-use', (e) => { of('claude').limits = lim(String((e as CustomEvent<number>).detail), 3.2); changes({ is: 'agents', agents: [...agents] }) })
  }
  let caps: Cap[] = on('caps') || on('capped') ? [{ id: 'cap1', agent: 'claude', unit: 'tokens', per: 'day', amount: 200_000, used: 146_200, more: 0 }, { id: 'cap2', agent: 'codex', unit: 'percent', per: 'week', limit: '5 hours', amount: 90, used: 91, more: 0 }, { id: 'cap3', agent: null, unit: 'tokens', per: 'task', amount: 1_500_000, used: null, more: 0 }] : []
  let gone: { agent: string; a: Account } | null = null
  const resets = resetsDemo({ on, wait, no, changes, world, agents, set })
  const show = (): Reply => { changes({ is: 'agents', agents: [...agents] }); return { is: 'agents', agents: [...agents] } }, showCaps = () => changes({ is: 'caps', caps: [...caps] })
  const item = (iid: string, name: string, about: string, x: Partial<BroughtItem> = {}): BroughtItem => ({ id: iid, kind: iid.startsWith('server') ? 'server' : 'skill', name: long(name), about: long(about), agents: ['claude'], state: 'asks', runs: [], files: [], no: null, ...x })
  const items: BroughtItem[] = on('brings') || on('brought') ? [
    item('server:shop-db', 'shop-db', 'Runs scripts/db.js on this computer', { agents: ['claude', 'codex'], runs: ['node scripts/db.js --read-only', 'Gets from this computer: DATABASE_URL'] }),
    item('skill:orders', 'orders', 'How an order goes through this shop', { agents: ['codex'] }),
    item('skill:release', 'release', 'Writes the notes of a version and checks the numbers', { runs: ['git log --oneline -20'], files: ['notes.md', 'check.ps1'], state: on('brought') ? 'changed' : 'asks' }),
    item('skill:seed-data', 'seed-data', 'Fills the database with test orders', { files: ['seed.sql'] }),
  ] : []
  if (on('brought')) for (const i of items) if (i.state === 'asks') i.state = 'yes'
  const first = () => (world.projects.find((p) => p.name.startsWith('tidepool')) ?? world.projects[0])?.id, brought = (project: Id): Brought => ({ project, items: project === first() ? items.map((i) => ({ ...i })) : [], stamp: 'now' })
  const asks = (): Question => ({ id: id('q'), kind: 'choice', asked: new Date().toISOString(), step: null, steps: [], plan: null, parts: [{ title: 'Your limit of 200,000 tokens a day is reached. How should this go on?', line: 'Today, Claude used 203,400 tokens. Nothing is lost, and the agent finished its step.', many: false, free: false,
    answers: [['more', 'Go on with 200,000 tokens more'], ['free', 'Go on without this limit today'], ['other', 'Hand it to another agent'], ['stop', 'Stop here']].map(([aid, label]) => ({ id: aid, label, line: null, main: false, preview: null, picture: null })) }] })
  return {
    caps: () => caps, brought: (p: Id) => brought(p).items,
    /// After the tasks are there.
    begin() {
      // After the demo has cleared what an earlier start kept.
      if (paces) localStorage.setItem('rates', JSON.stringify({ ...JSON.parse(localStorage.getItem('rates') ?? '{}'), ...paces }))
      resets.begin()
      if (on('accounts')) of('claude').accounts![0].projects = [first()!].filter(Boolean)
      const t = on('capped') ? world.tasks.find((x) => x.title.startsWith('Fix double charge')) : undefined
      if (t) { const q = asks(); set(t, { state: 'question', question: q, capped: { cap: 'cap1', question: q.id } }) }
    },
    async answer(r: Request, t: Task | undefined): Promise<Reply | null> {
      const reset = await resets.answer(r)
      if (reset) return reset
      switch (r.cmd) {
        case 'account.add': {
          const { agent, name, folder, same } = r.args, a = of(agent)
          await wait(200)
          if ([a.usual ?? 'Usual account', ...a.accounts!.map((x) => x.name)].some((n) => n.toLowerCase() === name.toLowerCase())) no('Another account already has this name.')
          a.accounts = [...a.accounts!, account(agent, id('acc'), name, { signed_in: false, same, ours: !folder, ...(folder ? { folder } : {}), has: same ? shared : account(agent, '', '').has })]
          return show()
        }
        case 'account.set': { const { agent, account: aid, name, same } = r.args, a = of(agent), x = a.accounts!.find((x) => x.id === aid); if (!aid) a.usual = name; else if (x) a.accounts = a.accounts!.map((o) => (o === x ? { ...x, name: name ?? x.name, same: same ?? x.same, has: same === null || same === undefined ? x.has : same ? shared : account('', '', '').has } : o)); return show() }
        case 'account.remove': { const a = of(r.args.agent), x = a.accounts!.find((x) => x.id === r.args.account)!; gone = { agent: a.kind, a: x }; a.accounts = a.accounts!.filter((o) => o !== x); return show() }
        case 'account.back': if (gone) of(gone.agent).accounts = [...of(gone.agent).accounts!, gone.a]; gone = null; return show()
        case 'account.wipe': await wait(200); gone = null; return show()
        case 'account.use': { const { project, agent, account: aid } = r.args, a = of(agent); a.accounts = a.accounts!.map((x) => ({ ...x, projects: [...x.projects.filter((p) => p !== project), ...(x.id === aid ? [project] : [])] })); return show() }
        case 'agent.signin': { const x = r.args.account ? of(r.args.agent).accounts?.find((x) => x.id === r.args.account) : undefined; if (!x) return null; changes({ is: 'agent_signin', agent: r.args.agent, account: x.id, url: 'https://claude.ai/oauth/authorize?code=true&client_id=demo', code: false, wrong: false }); await wait(700); of(r.args.agent).accounts = of(r.args.agent).accounts!.map((o) => (o.id === x.id ? { ...o, signed_in: true } : o)); return show() }
        case 'cap.set': { const c = r.args.cap; if (on('refuse')) no('The disk is full, so this couldn’t be saved'); caps = c.id ? caps.map((x) => (x.id === c.id ? { ...c, used: x.used } : x)) : [...caps, { ...c, id: id('cap'), used: c.per === 'task' && c.unit !== 'percent' ? null : 0 }]; showCaps(); return { is: 'done' } }
        case 'cap.remove': caps = caps.filter((x) => x.id !== r.args.id); showCaps(); return { is: 'done' }
        case 'brought.read': return { is: 'brings', brought: brought(r.args.project) }
        case 'brought.answer': for (const i of items) { if (r.args.yes.includes(i.id)) i.state = 'yes'; if (r.args.no.includes(i.id)) i.state = 'no' } return { is: 'done' }
        case 'task.answer': if (t?.capped?.question === r.args.question) { const a = r.args.given[0].answers[0]; set(t, { capped: null, question: null, state: a === 'stop' ? 'stopped' : 'working' }); return { is: 'done' } } return null
        case 'task.move': if (t?.capped && !r.args.until && !r.args.limit) set(t, { capped: null, question: null }); return null
        default: return null
      }
    },
  }
}

/// ?burn: what the chats saw of each hour of this window, for the usage graph (setdemo.ts adds it to the usage).
export const burned: UsageLimit[] = []
function burn(agents: AgentInfo[]) {
  const HOUR = 3.6e6, now = Date.now(), first: Record<string, { resets: string | null; used: number; at: number }> = {}
  for (const a of agents.filter((x) => x.kind === 'claude' || x.kind === 'codex')) {
    [{ id: '', limits: a.limits }, ...(a.accounts ?? [])].filter((x) => x.limits[0]?.resets && Date.parse(x.limits[0].resets) > now).forEach((x, i) => {
      const l = x.limits[0], start = Date.parse(l.resets!) - 5 * HOUR, gone = now - start
      // The first one is used now, a little faster lately. The others stopped a while ago.
      const stop = i ? Math.max(start + gone / 2, now - 70 * 60_000) : now, used = (t: number) => l.used * Math.min(1, Math.max(0, (t - start) / (stop - start))) ** (i ? 1 : 1.15)
      const seen = i ? stop : Math.max(start + 5 * 60_000, now - 75 * 60_000)
      first[`${a.kind}${x.id ? ` ${x.id}` : ''} ${l.name}`] = { resets: l.resets, used: Math.round(used(seen) * 10) / 10, at: seen }
      for (let h = Math.ceil(start / HOUR); h * HOUR < now; h++) { const v = Math.round(used(Math.min((h + 1) * HOUR, now))); if (v > 0) burned.push({ agent: a.kind, account: x.id, name: l.name, hour: h, used: v }) }
    })
  }
  return first
}
