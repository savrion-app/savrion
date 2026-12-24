import type { Change, Extras, Problem, Project, Reply, Request, World } from './types'

/// What a computer can lack, for the demo and the tests. ?nogit: Git isn't there until you check again twice. ?oldgit: the same, but there is an old one. ?gitupdate: one without its security update. ?gituntried: one that couldn't be tried out. ?slowgit: work that
/// doesn't end. ?slowagent: Claude is installed but doesn't answer, and with ?empty Codex isn't there. ?lacks: a clone with large files and other projects in it;
/// with ?nolfs Git LFS isn't there. ?untrusted: another account owns the folder you add. ?moved: the folder of a project is gone.
export function computerDemo({ on, world, send, wait, add }: { on: (k: string) => boolean; world: World; send: (...c: Change[]) => void; wait: (ms: number) => Promise<void>; add: (folder: string) => Project }) {
  let asked = 0, trusted = !on('untrusted')
  const stops = new Set<string>()
  const decided = new Set<string>()
  const no = (kind: Problem['kind'], text: string, detail: string | null = null): never => { throw { kind, text, detail } satisfies Problem }
  const gone = new Set<string>()
  if (on('nogit')) world.git = { kind: 'git_missing', text: 'Git isn’t installed on this computer. Savrion needs it for projects.', detail: null }
  // The words of the engine (crates/git/src/run.rs).
  // Where the first Git of a Mac is, and that of the others.
  const itsGit = /Mac/.test(navigator.platform) ? '/Library/Developer/CommandLineTools/usr/bin/git' : '/usr/bin/git'
  if (on('oldgit')) world.git = { kind: 'git_missing', text: 'Savrion needs Git 2.34 or newer. It found /usr/bin/git. Update that copy or put the newer Git first in PATH and restart Savrion.', detail: 'git version 2.25.1\n' + itsGit }
  if (on('gitupdate')) world.git = { kind: 'git_missing', text: 'Git in /usr/bin/git misses a security update from May 2024. Install the updates of your system, or Git 2.45.1 or newer.', detail: 'git version 2.43.0\n' + itsGit }
  if (on('gituntried')) world.git = { kind: 'git_missing', text: 'Savrion couldn\'t try out Git in /usr/bin/git, because it can\'t write in its own folder. Is the disk full?', detail: '/home/x/.savrion/trash/offline-1-0: No space left on device' }
  if (on('slowgit')) world.waits = [{ id: 'w1', text: 'Git has been busy in “tidepool” for a while. Maybe its drive doesn’t answer.', at: new Date(Date.now() - 42_000).toISOString() }]
  if (on('slowagent')) Object.assign(world.agents.find((a) => a.kind === 'claude')!, { version: null, signed_in: null, models: [], found: true })
  if (on('slowagent') && on('empty')) Object.assign(world.agents.find((a) => a.kind === 'codex')!, { version: null, signed_in: null, models: [], found: false })
  const lack = (): Extras => ({ large: 14, inside: 2, from: ['github.com/tide/photos', 'github.com/tide/charts-with-a-long-name'], lfs: !on('nolfs') })
  return async (r: Request): Promise<Reply | null> => {
    const away = world.projects.find((x) => x.name === 'tidepool')
    if (on('moved') && !gone.size && away) gone.add(away.id)
    switch (r.cmd) {
      case 'git.check': if (world.git && ++asked >= 2) { world.git = null; send({ is: 'git', problem: null }) } return { is: 'done' }
      case 'wait.stop': await wait(500); world.waits = []; send({ is: 'waits', waits: [] }); return { is: 'done' }
      case 'git.trust': await wait(300); trusted = true; return { is: 'done' }
      case 'project.trust':
        if (on('trustfail') || r.args.stamp !== 'demo-stamp') no('other', 'Your choice couldn’t be saved.')
        decided.add(r.args.folder)
        return { is: 'done' }
      case 'project.add':
        if (world.git) throw world.git
        if (!trusted) no('git_untrusted', 'Git doesn’t trust this folder, because another Windows account owns it.', 'fatal: detected dubious ownership')
        if (on('programs') && !decided.has(r.args.folder)) no('folder_programs', 'Do you trust this folder?', JSON.stringify({
          folder: r.args.folder, stamp: 'demo-stamp',
          programs: ['Before a commit, Git runs .git/hooks/pre-commit', 'To connect to another computer, Git runs tools/connect\u202E.cmd'],
        }))
        return { is: 'project', project: add(r.args.folder) }
      case 'project.move': {
        const p = world.projects.find((x) => x.id === r.args.project)!
        gone.delete(p.id); gone.add(''); Object.assign(p, { folder: 'D:\\Work\\' + p.name }); send({ is: 'project', project: structuredClone(p) })
        return { is: 'project', project: structuredClone(p) }
      }
      case 'project.extras': return { is: 'extras', extras: on('lacks') ? lack() : { large: 0, inside: 0, from: [], lfs: true } }
      case 'project.extras.get':
        for (const [phase, percent] of [['Getting the other repositories', 60], ['Getting the large files', 35]] as const) { send({ is: 'cloning', id: r.args.id, phase, percent }); for (let i = 0; i < 6; i++) { if (stops.has(r.args.id)) no('other', 'You stopped this. What was already here stays.'); await wait(100) } }
        return { is: 'extras', extras: on('nolfs') ? { ...lack(), inside: 0, from: ['github.com/tide/photos'] } : { large: 0, inside: 0, from: [], lfs: true } }
      case 'project.clone.stop': stops.add(r.args.id); return null
      case 'task.start': { const p = world.projects.find((x) => x.id === r.args.project); return p && gone.has(p.id) ? no('folder_gone', 'The folder of this project is gone.', p.folder) : null }
      default: return null
    }
  }
}
