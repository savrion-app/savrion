import type { AgentInfo, Change, Limit, Reply, Request, ResetEnd, Resets, Task, World } from './types'

/// Saved resets, for the demo and the tests. Like demo.ts it's never part of the real app. ?resets=2: Codex has that many, and with
/// ?accounts its other account has one of its own. ?atlimit: the 5 hours of Codex and of Claude are used up, and a task of each stands
/// still. ?goeson: that of Codex goes on by itself. ?hardly: 12% is used. ?undated: Codex only says how many.
/// ?end=nothing, gone, unsure, already or refused: how the first use goes. ?lookfails: Codex doesn't answer.

type Needs = { on: (k: string) => boolean; wait: (ms: number) => Promise<unknown>; no: (text: string) => never; changes: (c: Change) => void; world: World; agents: AgentInfo[]; set: (t: Task, c: Partial<Task>) => void }
export function resetsDemo({ on, wait, no, changes, world, agents, set }: Needs) {
  const q = new URLSearchParams(location.search), n = Number(q.get('resets') ?? 0), codex = agents.find((a) => a.kind === 'codex'), claude = agents.find((a) => a.kind === 'claude'), days = (d: number) => new Date(Date.now() + d * 864e5).toISOString()
  const some = (count: number): Resets | null => count ? { count, list: on('undated') ? [] : Array.from({ length: count }, (_, i) => ({ name: 'Full reset', about: null, until: days(11 + 9 * i), dated: true })), unsure: false } : null
  let end = q.get('end') as ResetEnd | 'refused' | null, key = 1
  const asked: string[] = []
  ;(window as { resetsAsked?: string[] }).resetsAsked = asked
  if (codex && n) {
    codex.resets = some(n)
    const other = codex.accounts?.[0]
    if (other) Object.assign(other, { signed_in: true, limits: [{ name: '5 hours', used: 88, resets: days(0.1) }], resets: some(1) })
  }
  const full = (a?: AgentInfo) => { if (a) a.limits = a.limits.map((l) => l.name === '5 hours' ? { ...l, used: 100, resets: days(0.09) } : l) }
  if (on('atlimit')) { full(codex); full(claude) }
  if (codex && on('hardly')) codex.limits = codex.limits.map((l) => ({ ...l, used: l.name === 'Week' ? 4 : 12 }))
  const show = () => changes({ is: 'agents', agents: [...agents] })
  const of = (account: string): { limits: Limit[]; resets?: Resets | null } => (account ? codex!.accounts!.find((x) => x.id === account)! : codex!)
  return {
    begin() {
      if (!on('atlimit')) return
      for (const kind of ['codex', 'claude'] as const) {
        const t = world.tasks.find((x) => x.agent === kind && ['answered', 'ready', 'done', 'failed', 'stopped'].includes(x.state))
        if (t) (((window as { atlimit?: Record<string, string> }).atlimit ??= {})[kind] = t.title)
        if (t) set(t, { state: 'failed', question: null, problem: { kind: 'plan_limit', text: `${kind === 'codex' ? 'Codex' : 'Claude'} has used up its plan for now`, detail: null }, goes_on: kind === 'codex' && on('goeson') ? { at: days(0.09) } : null })
      }
    },
    async answer(r: Request): Promise<Reply | null> {
      if (r.cmd === 'reset.look') {
        await wait(400)
        if (on('lookfails')) no('Codex didn’t answer. Try again in a moment.')
        const x = of(r.args.account)
        return { is: 'reset_offer', used: false, offer: x.resets ? { key: `key-${key}`, agent: 'codex', account: r.args.account, limits: x.limits, count: x.resets.count, reset: x.resets.list[0] ?? { name: null, about: null, until: null, dated: false }, again: !!x.resets.unsure } : null }
      }
      if (r.cmd === 'reset.back') { asked.push(`back ${r.args.agent}`); return { is: 'done' } }
      if (r.cmd !== 'reset.use') return null
      const x = of(r.args.account), how = end ?? 'used'
      asked.push(`${r.args.account} ${r.args.key}`)
      // ?holds: it takes until `resetGo()`. ?atonce: no time at all.
      if (on('holds')) await new Promise<void>((go) => { (window as { resetGo?: () => void }).resetGo = go }); else if (!on('atonce')) await wait(900)
      end = null
      if (how === 'refused') return no('This version of Codex can’t use a saved reset. Nothing was used. Update Codex, then start Savrion again.')
      const left = x.resets!.count - 1, last = { is: 'reset_used' as const, limits: x.limits, tasks: 0 }
      if (how === 'unsure') { x.resets = { ...x.resets!, unsure: true }; show(); return { ...last, end: how, left: x.resets.count } }
      if (how === 'nothing') return { ...last, end: how, left: x.resets!.count }
      key++; x.resets = left ? { ...x.resets!, count: left, list: x.resets!.list.slice(1), unsure: false } : null
      if (how === 'gone') { show(); return { ...last, end: how, left } }
      x.limits = x.limits.map((l) => ({ ...l, used: 0, resets: l.resets && days(0.2) }))
      show()
      const waits = world.tasks.filter((t) => t.agent === 'codex' && t.problem?.kind === 'plan_limit' && t.goes_on)
      for (const t of waits) set(t, { state: 'working', problem: null, goes_on: { at: null } })
      return { ...last, end: how, limits: x.limits, left, tasks: waits.length }
    },
  }
}
