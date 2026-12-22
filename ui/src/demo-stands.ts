import type { Problem, Reply, Request, Task, World } from './types'

/// Where tasks stand in Git, as the engine says it (`Task::head`, `Task::behind`). All of these go with ?full.
/// By default: the ready task is 3 behind main (whether it merges isn't said then), after a solve up to date, the others are up to date, your folder is on main.
/// &uptodate: the ready task is up to date too. &behindwork: the working task is 2 behind, so the check waits for the agent.
/// &detached: no branch is open in your folder, only a commit. &unknown: an engine from before, which never says it.
/// &looking: not known at first, and known a moment after the window asks with `git.look`.
type Kit = { on: (k: string) => boolean; world: World; set: (t: Task, p: Partial<Task>) => void; wait: (ms: number) => Promise<void>; no: (kind: Problem['kind'], text: string) => never }
export function standsDemo({ on, world, set, wait, no }: Kit) {
  const of = (t: Task): Partial<Task> => {
    if (t.works === 'folder') return !world.projects.some((p) => p.id === t.project && p.base) ? {} : { head: on('detached') ? { branch: null, commit: '4f9c2e1' } : { branch: world.projects.find((p) => p.id === t.project)?.base ?? 'main', commit: '4f9c2e1' } }
    if (t.works !== 'copy' || t.state === 'merged' || t.state === 'merging' || !world.projects.some((p) => p.id === t.project && p.base)) return {}
    if (t.title.startsWith('Fix double')) return { behind: on('uptodate') || t.solve?.stage === 'solved' ? 0 : 3 }
    if (t.title.startsWith('Upgrade to Vite')) return { behind: on('behindwork') ? 2 : 0 }
    return { behind: 0 }
  }
  return {
    fill() {
      if (on('unknown') || on('looking')) return
      for (const t of world.tasks) Object.assign(t, of(t))
    },
    /// Null: this call is about something else.
    answer(r: Request, t?: Task): Reply | null {
      if (r.cmd !== 'git.look') return null
      if (on('unknown')) no('other', 'This version of the engine doesn’t know git.look')
      // The reply comes at once, the answer later as a change of the task.
      if (t && t.head == null && t.behind == null) { const x = t; void wait(700).then(() => { const c = of(x); if (Object.keys(c).length) set(x, c) }) }
      return { is: 'done' }
    },
  }
}
