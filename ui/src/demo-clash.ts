import type { Body, Change, ClashFile, Problem, Reply, Request, Solve, Task, World } from './types'

/// Work that clashes, for the demo and the tests. All of these go with ?full.
/// ?clash: the task that is ready doesn't fit on main anymore. &left: the agent left something open. &solved: it's put together. &onpull: with
/// a pull request. &manyfiles: 24 files. ?pair: two tasks change the same lines. ?newclash: what is new on GitHub clashes with your own work.
/// After the button it works for a moment, and then it's solved. &unfinished: the first time something stays open.
type Kit = { on: (k: string) => boolean; world: World; set: (t: Task, p: Partial<Task>) => void; ev: (t: Task, b: Body) => void; wait: (ms: number) => Promise<void>; send: (c: Change) => void; says: (t: Task, text: string) => void; me: (t: Task, text: string) => void; no: (kind: Problem['kind'], text: string, detail?: string) => never }
export function clashDemo({ on, world, set, ev, wait, send, says: agent, me, no }: Kit) {
  const long = (p: string) => (on('long') ? `packages/a-very-long-package-name-that-never-ends/source/${p}` : p), at = new Date(Date.now() - 40 * 60_000).toISOString()
  const files = (): ClashFile[] => [
    { path: long('payments/retry.ts'), kind: 'lines' }, { path: long('payments/old-keys.ts'), kind: 'gone_there' }, { path: 'pnpm-lock.yaml', kind: 'lock' },
    ...(on('manyfiles') ? Array.from({ length: 21 }, (_, i): ClashFile => ({ path: `payments/parts/part-${i + 1}.ts`, kind: 'lines' })) : [])]
  const says: [ClashFile['kept'], string | null][] = [['both', 'The retry waits longer each time, as Mira made it, and every order keeps its own key.'], ['project', 'It stays deleted. Nothing reads it anymore.'], ['both', null]]
  const solved = (l: ClashFile[], left: boolean): ClashFile[] => l.map((f, i) => ({ ...f, kept: says[i % 3][0], said: i < 3 ? says[i][1] : null, left: left && !i ? 'Two places still have both versions in them.' : null }))
  const found = (o: Partial<Solve> = {}): Solve => ({ stage: 'found', into: 'main', github: on('onpull'), files: files(), checks: [], back: false, commits: [
    { commit: 'a1b2c3d', by: 'Mira', at, title: 'Wait longer before every retry', text: 'The bank blocks us for a minute when we ask again too fast.', files: [files()[0].path] },
    { commit: 'd4e5f6a', by: 'Noor', at, title: 'Take away the keys of before 2024', text: '', files: [files()[1].path] }], ...o })
  const pairs = () => send({ is: 'clashes', clashes: structuredClone(world.clashes ?? []) })
  let tried = false
  async function solve(t: Task, text: string | null) {
    const l = t.solve?.files ?? files(), went = () => t.state === 'stopped'
    set(t, { state: 'starting', solve: { ...(t.solve ?? found()), stage: 'fitting' } }); await wait(900); if (went()) return set(t, { solve: { ...t.solve!, stage: 'found' } })
    ev(t, { type: 'note', data: { text: `The newest main is in the copy of this task now. ${l.length} files clash.` } })
    if (text) me(t, text)
    set(t, { state: 'working', solve: { ...t.solve!, stage: 'working', back: true } }); await wait(2600); if (went()) return
    agent(t, 'Both are in one version now. The retry waits longer each time, and every order keeps its own key.'); ev(t, { type: 'turn.done', data: { ms: 3500, lines: t.lines } })
    const left = on('unfinished') && !tried; tried = true
    set(t, { state: 'ready', solve: { ...t.solve!, stage: left ? 'left' : 'solved', files: solved(l, left) } })
  }
  return {
    fill() {
      const t = world.tasks.find((t) => t.title.startsWith('Fix double')); if (!t) return
      if (on('clash')) t.solve = on('solved') ? found({ stage: 'solved', back: true, files: solved(files(), false) }) : on('left') ? found({ stage: 'left', back: true, files: solved(files(), true) }) : found()
      if (on('clash') && on('onpull')) t.github = { repo: 'tide/tidepool', issue: null, pull: 412, url: 'https://github.com/tide/tidepool/pull/412', branch: 'fix-double-charge', branch_repo: 'tide/tidepool', head: 'b'.repeat(40), pushed: at, state: 'old', theirs: false, merged: false }
      const b = world.tasks.find((t) => t.title.startsWith('Upgrade to Vite'))
      if (on('pair') && b) world.clashes = [{ id: 'pair', project: t.project, tasks: [t.id, b.id], files: [long('payments/retry.ts'), long('payments/api.ts')], since: at, first: on('picked') ? t.id : null }]
    },
    /// Null: this call is about something else.
    answer(r: Request, t?: Task): Reply | null {
      switch (r.cmd) {
        case 'task.solve': void solve(t!, r.args.text ?? null); return { is: 'task', task: structuredClone(t!) }
        case 'task.solve.back': set(t!, { state: 'ready', solve: found() }); return { is: 'task', task: structuredClone(t!) }
        case 'clash.answer': world.clashes = world.clashes!.map((c) => (c.id === r.args.id ? { ...c, first: r.args.first, words: r.args.text } : c)); pairs(); return { is: 'done' }
        case 'project.pull': return on('newclash') ? no('merge_conflict', 'You changed these files yourself, and they also changed in origin/main.', 'payments/retry.ts\nsettings/profile.tsx') : { is: 'pulled', commits: 3, files: 8, from: 'origin/main' }
        default: return null
      }
    },
  }
}
