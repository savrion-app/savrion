import type { Event } from './protocol'

export type Filled = 'start' | 'msg' | 'read' | 'edit' | 'run'
/// What fills the memory of a chat. Agents only say how full it is after every answer of the model, so what came in between
/// gets the growth. That makes it an estimate, and the card says "about". `turns`: how many of your messages it took.
export function filling(events: readonly Event[], used: number): { parts: [Filled, number][]; perTurn: number | null; summed: boolean } {
  const from = events.findLastIndex((e) => e.type === 'context.compacted'), sum: Record<Filled, number> = { start: 0, msg: 0, read: 0, edit: 0, run: 0 }
  let was: number | null = null, now = new Map<Filled, number>(), last = now, turns = 0, first = 0
  const add = (k: Filled, chars: number) => now.set(k, (now.get(k) ?? 0) + Math.max(chars, 80))
  for (const e of events.slice(from + 1)) {
    if (e.helper) continue
    if (e.type === 'message.user') { add('msg', e.data.text.length); turns++ }
    else if (e.type === 'message.agent' || e.type === 'thinking') add('msg', e.data.text.length)
    else if (e.type === 'step.done') { const s = e.data.step, out = (e.data.output ?? '').length; if (s.kind === 'read') add('read', out); else if (s.kind === 'edit') add('edit', (s.diff ?? '').length); else add('run', out) }
    else if (e.type === 'context.size') {
      const n = e.data.context.used, size = [...now.values()].reduce((a, b) => a + b, 0)
      if (was === null) {
        // All that was there before the first words: the rules, the tools, and after summing up also the summary.
        const said = Math.min(n, size / 4); sum.start = n - said; first = sum.start
        for (const [k, v] of now) sum[k] += (said * v) / size
      } else if (n > was) {
        // Nothing new since the last time: it was still taking in what came before.
        const by = now.size ? now : last, all = [...by.values()].reduce((a, b) => a + b, 0)
        if (all) for (const [k, v] of by) sum[k] += ((n - was) * v) / all; else sum.start += n - was
      } else if (n < was) for (const k of Object.keys(sum) as Filled[]) sum[k] *= n / was
      was = n; if (now.size) { last = now; now = new Map() }
    }
  }
  const all = Object.values(sum).reduce((a, b) => a + b, 0)
  if (!all) return { parts: [], perTurn: null, summed: from >= 0 }
  const parts = (Object.entries(sum) as [Filled, number][]).map(([k, v]): [Filled, number] => [k, (v * used) / all]).filter(([, v]) => v >= used / 200).sort((a, b) => b[1] - a[1])
  return { parts, perTurn: turns > 1 && used > first ? (used - first) / turns : null, summed: from >= 0 }
}
/// In steps you can believe: 3, 12, 30, 150.
export const roughly = (n: number) => (n < 10 ? Math.floor(n) : n < 20 ? Math.round(n) : n < 100 ? Math.round(n / 5) * 5 : Math.round(n / 50) * 50)
