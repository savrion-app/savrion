import type { AllowRule, Body, Change, Given, Held, Id, Question, Step, Task, World } from './types'

/// Steps that you allow from now on, in the demo. The engine decides this for real; here every command in the copy can be allowed.
/// ?norules begins with an empty list.
export function allowedDemo(world: World, changes: (c: Change) => void, on: (k: string) => boolean) {
  const gone = new Map<Id, AllowRule>(), tell = () => changes({ is: 'allowed', allowed: [...world.allowed] })
  let n = 0
  const ago = (h: number) => new Date(Date.now() - h * 3600_000).toISOString()
  const rule = (project: Id, task: Id | null, text: string, o: Partial<AllowRule> = {}): AllowRule => ({ id: `rule${++n}`, project, task, kind: 'command', text, line: null, made: ago(30), used: null, uses: 0, ...o })
  return {
    /// The answers that the engine adds to a question.
    offer(q: Question, project: string): Question {
      const p = q.parts[0], s = q.step
      if (q.kind !== 'permission' || !s || p.answers.length !== 2) return q
      const all = q.steps.length ? q.steps : [s], far = all.some((x) => x.file && /^([a-z]:|\/|\\)/i.test(x.file)), never = s.kind === 'command' ? (/\bpush\b/.test(s.title) ? 'Pushing sends your work somewhere else.' : s.more.length || /[^\x20-\x7e]/.test(s.title) || s.title.length > 140 ? 'Savrion can’t fully read this command.' : null) : null
      if (far || (s.kind !== 'command' && s.kind !== 'edit')) return q
      if (never) return { ...q, parts: [{ ...p, line: `${p.line}\nThis one asks every time. ${never}` }] }
      const more = s.kind === 'edit' ? [{ id: 'allow_task', label: 'Allow all edits in this task', line: 'In its own copy. You still see each change in Review before a merge.', main: false }]
        : [{ id: 'allow_task', label: 'Always allow in this task', line: 'Only exactly this command.', main: false }, { id: 'allow_project', label: `Always allow in ${project}`, line: 'Only exactly this command. In its other tasks and new ones too.', main: false }]
      return { ...q, parts: [{ ...p, answers: [{ ...p.answers[0], label: 'Allow once' }, ...more, p.answers[1]] }] }
    },
    answered(t: Task, q: Question, given: Given[]) {
      const a = given[0]?.answers[0]
      if (!t.project || (a !== 'allow_task' && a !== 'allow_project') || !q.step) return
      const edits = q.step.kind === 'edit'
      world.allowed.push(rule(t.project, a === 'allow_task' ? t.id : null, edits ? 'Edits' : q.step.title, { kind: edits ? 'edits' : 'command', made: new Date().toISOString() })); tell()
    },
    /// The rule that lets this step go.
    covers: (t: Task, s: Step) => world.allowed.find((r) => r.project === t.project && (!r.task || r.task === t.id) && r.text === s.title),
    seed(project: Id, other: Id | null, task: Task) {
      if (on('norules')) return
      world.allowed.push(
        rule(project, null, 'pnpm test payments', { line: 'Runs “vitest run”.', used: ago(0.1), uses: 14 }),
        rule(project, null, 'pnpm tsc --noEmit', { used: ago(26), uses: 3 }),
        rule(project, null, 'docs.stripe.com', { kind: 'site', used: ago(80), uses: 2 }),
        rule(project, task.id, 'Edits', { kind: 'edits', used: ago(0.3), uses: 6 }),
        rule(project, task.id, on('long') ? `pnpm vitest run ${'packages/payments/src/integration/'.repeat(5)}retry.test.ts --reporter verbose --coverage.enabled=false` : 'pnpm vitest run payments/retry.test.ts'),
      )
      if (other) world.allowed.push(rule(other, null, 'python -m pytest tests', { used: ago(5), uses: 1 }))
    },
    remove(id: Id) { const r = world.allowed.find((x) => x.id === id); if (r) { gone.set(id, r); world.allowed = world.allowed.filter((x) => x !== r); tell() } },
    back(id: Id) { const r = gone.get(id); if (r) { gone.delete(id); world.allowed.push(r); tell() } },
  }
}

/// `?away`: Full access while nobody is there. A film that a command was going to delete, a choice the agent made itself, what is
/// left for you, and a question that still counts down.
export function awayDemo(t: Task, ev: (t: Task, body: Body) => void, done: (t: Task, ms: number) => void, me: (t: Task, text: string) => void, asks: (t: Task, q: Question) => void, q: Question, quick: boolean) {
  const was: Question = { ...q, id: 'qaway', parts: [{ title: 'Keep the old export too?', line: null, many: false, free: true, answers: [] }] }
  held = ['first', 'second'].map((n) => ({ id: n, task: t.id, title: t.title, path: `C:\\Projects\\tidepool\\raw\\${n} day.mov`, at: new Date().toISOString(), bytes: 16_200_000_000, folder: false }))
  ev(t, { type: 'step.rescued', data: { step: 'gone1', went: ['raw/first day.mov', 'raw/second day.mov'], left: [{ path: 'raw/third day.mov', why: 'It’s open in another program.' }], bytes: 32_400_000_000 } })
  ev(t, { type: 'question.asked', data: { question: was } }); ev(t, { type: 'question.answered', data: { question: was.id, given: [{ answers: [], text: 'Decide yourself' }], by: 'away' } })
  ev(t, { type: 'message.agent', data: { id: 'away-said', text: 'The old exports are gone, and the new one is in `out/`. I kept the old export format next to it, because that’s easy to remove later.' } })
  done(t, 48_000); me(t, 'Now the order keys.'); asks(t, q)
  ev(t, { type: 'question.waits', data: { question: q.id, until: new Date(Date.now() + (quick ? 3000 : 60_000)).toISOString() } })
}
let waits = false, held: Held[] = []
export const awayCalls = { read: () => ({ is: 'away' as const, waits }), set: (on: boolean) => { waits = on }, held: () => ({ is: 'held' as const, held }), back: (id: string) => { held = held.filter((h) => h.id !== id) } }
