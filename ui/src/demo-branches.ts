import type { BranchInfo, Head, Problem, Reply, Request, Task, World } from './types'

/// The branches of every project with Git, for the demo and the tests.
/// ?manybranches: 3,000 more. ?oddnames: names that other people can give theirs. ?detached: only a commit is open.
/// ?unsaved: opening another one would write over your change. ?halfway: a merge is half done. ?taskthere: a task works in the folder.
/// ?slowbranch: opening takes a while. ?heldfile: another program holds a file.
type Kit = { on: (k: string) => boolean; world: World; set: (t: Task, p: Partial<Task>) => void; wait: (ms: number) => Promise<void>; no: (kind: Problem['kind'], text: string) => never }
export const ODD = ['-f', '--orphan=x', '🚀/raket', 'שלום/עולם', 'login\u202Etxt.b', 'a\u00A0b', '<b>bold</b>', 'team/a-very-long-name-for-a-branch-that-somebody-gave-it-because-the-ticket-had-that-title-and-nobody-made-it-shorter']
export function branchesDemo({ on, world, set, wait, no }: Kit) {
  const open = new Map<string, Head>(), lists = new Map<string, BranchInfo[]>()
  const base = (id: string) => world.projects.find((p) => p.id === id)?.base ?? null
  const head = (id: string): Head => open.get(id) ?? (on('detached') ? { branch: null, commit: '4f9c2e1' } : { branch: base(id) })
  const list = (id: string) => {
    let l = lists.get(id)
    if (!l) lists.set(id, l = [
      { name: 'fix/double-charge' }, { name: base(id)! }, { name: 'release/2.3' }, { name: 'new-checkout', elsewhere: 'C:\\Work\\tidepool-checkout' }, { name: 'mira/faster-search', remote: 'origin' }, { name: 'noor/dark-mode', remote: 'origin' },
      ...(on('oddnames') ? ODD.map((name) => ({ name })) : []), ...(on('manybranches') ? Array.from({ length: 3000 }, (_, i) => ({ name: `team-${i % 40}/work-${i}`, ...(i % 3 === 0 && { remote: 'origin' }) })) : [])])
    return l
  }
  const goes = (id: string, name: string, along: number): Reply => {
    open.set(id, { branch: name }); const l = lists.get(id)!, b = l.find((x) => x.name === name)
    if (b) delete b.remote; else l.unshift({ name })
    for (const t of world.tasks) if (t.project === id && t.works === 'folder') set(t, { head: { branch: name } })
    return { is: 'branch_opened', opened: { branch: name, along, stuck: on('heldfile') ? ['assets/film.mp4'] : [] } }
  }
  return {
    /// Null: this call is about something else.
    async answer(r: Request): Promise<Reply | null> {
      if (r.cmd !== 'project.branches' && r.cmd !== 'project.branch.open' && r.cmd !== 'project.branch.new') return null
      const id = r.args.project
      if (!base(id)) return r.cmd === 'project.branches' ? { is: 'branches', branches: { open: null, list: [] } } : no('git', 'This folder has no branches: it has no Git of its own, or no commit yet.')
      if (r.cmd === 'project.branches') return { is: 'branches', branches: structuredClone({ open: head(id), list: list(id) }) }
      if (on('slowbranch')) await wait(1500)
      const works = world.tasks.find((t) => t.project === id && t.works === 'folder' && !t.deleted && ['working', 'starting', 'question'].includes(t.state))
      if (works && on('taskthere')) no('folder_busy', `"${works.title}" works in this folder now. Wait until it's done or stop it, then open another branch.`)
      if (on('halfway')) no('folder_busy', 'A merge is half done in this folder. Finish it or call it off first, with Git itself or by asking an agent.')
      if (r.cmd === 'project.branch.new') {
        if (/^-|\.\.|[~^:?*[\\]/.test(r.args.name)) no('other', "This can't be the name of a branch. Use letters, digits, - and /.")
        return goes(id, r.args.name, 2)
      }
      const { name } = r.args.branch
      if (!list(id).some((b) => b.name === name)) no('git', `The branch ${name} is gone. Choose another one.`)
      if (on('unsaved')) no('folder_busy', `Opening ${name} would write over changes that you didn't commit: payments/retry.ts, settings/profile.tsx. Commit or undo them first. Or start a task in its own copy from ${name}: that leaves your folder alone.`)
      return goes(id, name, 0)
    },
  }
}
