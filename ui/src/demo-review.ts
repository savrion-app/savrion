import type { AiReview, AgentKind, FileChange, Problem, Reply, Request, Task } from './types'

/// An agent that looks at the changes, for the recording. ?nolist: it gives an answer without a list. ?fine: it finds nothing.
/// ?slowlook: it takes a minute. Like demo.ts it's never part of the real app.
type Needs = { on: (k: string) => boolean; files: (t: Task) => (FileChange & { diff: string })[]; state: (t: Task) => string; id: (p: string) => string; wait: (ms: number) => Promise<void> }

export function reviewDemo(n: Needs) {
  const now = new Map<string, { agent: AgentKind; stop: boolean }>(), last = new Map<string, AiReview>()
  const of = (t: Task): Reply => ({ is: 'ai_review', agent: now.get(t.id)?.agent ?? null, review: last.get(t.id) ?? null })
  return async (r: Request, t: Task): Promise<Reply | null> => {
    switch (r.cmd) {
      case 'task.review': {
        const run = { agent: r.args.agent, stop: false }, all = n.files(t); now.set(t.id, run)
        for (let ms = n.on('slowlook') ? 60_000 : 900; ms > 0 && !run.stop; ms -= 100) await n.wait(100)
        now.delete(t.id)
        if (run.stop) throw { kind: 'other', text: 'Stopped. What it did until then may still count for your plan.', detail: null } satisfies Problem
        const line = (f: { diff: string }) => Number(/^@@ -\d+(?:,\d+)? \+(\d+)/m.exec(f.diff)?.[1] ?? 1) + 1
        const words = ['When the bank answers late, the order is paid twice.', 'An empty cart gives a wrong total.', 'The message says “retry”, but nothing is tried again.'], weights = ['high', 'medium', 'low'] as const
        const findings = n.on('nolist') || n.on('fine') ? [] : all.filter((f) => !f.binary).slice(0, 3).map((f, i) => ({ file: f.path, line: line(f), weight: weights[i], text: words[i] }))
        last.set(t.id, { id: n.id('look'), agent: r.args.agent, at: new Date().toISOString(), state: n.state(t), findings, text: n.on('nolist') ? 'I read all of it. **The total** can still be wrong when a cart is empty.' : null, left_out: [] })
        return of(t)
      }
      case 'task.commit.write': {
        const run = { agent: t.agent, stop: false }; now.set(t.id, run)
        for (let ms = n.on('slowlook') ? 60_000 : 900; ms > 0 && !run.stop; ms -= 100) await n.wait(100)
        now.delete(t.id)
        if (run.stop) throw { kind: 'other', text: 'Stopped. What it did until then may still count for your plan.', detail: null } satisfies Problem
        return { is: 'text', text: 'Charge each order once\n\nA retry now uses the key of the first try, so the bank sees one payment.' }
      }
      case 'task.review.read': while (r.args.wait && now.has(t.id)) await n.wait(100); return of(t)
      case 'task.aside.stop': { const run = now.get(t.id); if (run) run.stop = true; return { is: 'done' } }
    }
    return null
  }
}
