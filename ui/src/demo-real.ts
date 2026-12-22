import type { AgentInfo, AgentKind, Body, Effort, FileChange, Problem, Project, Step, StepKind, Task } from './types'

/// ?real: the computer of someone who only tries things: one folder with a name of nothing, without Git, chats of one word, model
/// names as the agents give them, plans that are nearly used, and a Codex that stumbles over its own settings.
/// ?realgit (with it): that folder has Git, and one chat worked in a copy.

type File = FileChange & { diff: string }
type Needs = {
  on: (k: string) => boolean; project: (name: string, folder: string, base?: string | null) => Project; task: (p: Project | null, title: string, agent?: AgentKind, o?: Partial<Task>) => Task
  me: (t: Task, text: string, f?: string[]) => void; says: (t: Task, text: string) => void; did: (t: Task, s: Step, ms: number, out?: string | null, ok?: boolean) => void; done: (t: Task, ms: number) => void; pass: (s: number) => void
  ev: (t: Task, b: Body) => void; put: (t: Task, f: File[]) => void; set: (t: Task, c: Partial<Task>) => void; step: (k: StepKind, title: string, o?: Partial<Step>) => Step; edit: (f: File) => Step; file: (p: string, text: string, state?: FileChange['state']) => File
}
const all: Effort[] = ['low', 'medium', 'high', 'extra', 'max'], later = (hours: number) => new Date(Date.now() + hours * 3.6e6).toISOString()
export function realAgents(agents: AgentInfo[]) {
  const claude = agents.find((a) => a.kind === 'claude')!, codex = agents.find((a) => a.kind === 'codex')!
  Object.assign(claude, { version: '2.1.206', estimates: [], limits: [{ name: '5 hours', used: 83, resets: later(1.6) }, { name: 'Week', used: 41, resets: later(70) }],
    models: [['default', 'Default · Opus 5.6', all], ['sonnet', 'Sonnet 5.6', all], ['sonnet[1m]', 'Sonnet 5.6 (1M context)', all], ['haiku', 'Haiku 5.5', []]].map(([id, name, efforts], i) => ({ id, name, efforts, default: i === 0 })) })
  Object.assign(codex, { version: '0.144.2', estimates: [], limits: [{ name: '5 hours', used: 78, resets: later(3.2) }, { name: 'Week', used: 64, resets: later(101) }],
    models: [['gpt-6.2-sol', 'GPT-6.2-Sol'], ['gpt-6.2-luna', 'GPT-6.2-Luna'], ['gpt-6.1-codex-max', 'GPT-6.1-Codex-Max'], ['gpt-6.1-codex-mini', 'GPT-6.1-Codex-Mini']].map(([id, name], i) => ({ id, name, efforts: ['low', 'medium', 'high', 'extra'] as Effort[], default: i === 0 })) })
}
const LINE = 'C:\\Users\\sam\\.codex\\config.toml: 3:9: expected `=`'
const page = (n: Needs) => n.file('snake.html', `@@ -0,0 +1,9 @@\n+<!doctype html>\n+<title>Snake</title>\n+<canvas id="game" width="400" height="400"></canvas>\n+<script>\n+  const game = document.querySelector('#game').getContext('2d')\n+  let snake = [{ x: 10, y: 10 }], food = { x: 5, y: 5 }\n+  setInterval(step, 120)\n+  function step() { /* moves one square */ }\n+</script>`, 'added')
export function real(n: Needs) {
  const { task, me, says, did, done, pass, set, ev, put } = n, git = n.on('realgit')
  const p = n.project('dsfgdsfg', 'C:\\Users\\sam\\OneDrive\\Desktop\\nieuwe map (2)\\dsfgdsfg', git ? 'master' : null), here = git ? {} : { works: 'folder' as const, folder: p.folder }, own = { works: 'alone' as const, model: 'default', effort: null }
  const short = (t: Task, text: string, answer: string) => { me(t, text); says(t, answer); done(t, 2400); set(t, { state: 'answered' }); pass(400) }
  short(task(null, 'd', 'claude', own), 'd', 'It looks like you sent just “d”. What would you like to do?')
  short(task(null, 'hi', 'claude', own), 'hi', 'Hi! What can I help you with?')
  short(task(null, 'hi', 'codex', { ...own, model: 'gpt-6.2-sol' }), 'hi', 'Hi. What do you want to work on?')
  short(task(null, 'hiiiiii', 'claude', own), 'hiiiiii', 'Hey! What’s up?')
  const stop = task(null, 'can you see my screen or not because i want that you look at it and tell me whats wrong with my wifi', 'claude', own)
  me(stop, 'can you see my screen or not because i want that you look at it and tell me whats wrong with my wifi'); ev(stop, { type: 'turn.stopped', data: { ms: 3100, text: null } }); set(stop, { state: 'stopped' }); pass(300)
  const game = task(p, 'make a snake game', 'claude', { ...here, model: 'default', effort: 'medium' }), f = page(n)
  me(game, 'make a snake game'); did(game, n.step('command', 'dir', { why: 'See what is in the folder' }), 400, ' Volume in drive C is Windows\n Directory of C:\\Users\\sam\\OneDrive\\Desktop\\nieuwe map (2)\\dsfgdsfg\n\n               0 File(s)              0 bytes'); did(game, n.edit(f), 900); put(game, [f])
  says(game, 'I made a snake game in `snake.html`. Open the file in your browser and use the arrow keys.'); done(game, 41_000); set(game, { state: git ? 'ready' : 'done', context: { used: 171_000, max: 200_000 } }); pass(500)
  const bad = task(p, 'make it faster', 'codex', { ...here, model: 'gpt-6.2-sol' }); me(bad, 'make it faster'); ev(bad, { type: 'note', data: { text: `There is a mistake in the settings of Codex, so it uses its standard ones and not yours. ${LINE}` } })
  const why: Problem = { kind: 'agent_old', text: "Codex can't read its settings file, so Savrion didn't start it. Update Codex, or repair the line in Details.", detail: LINE }; ev(bad, { type: 'turn.failed', data: { problem: why } }); set(bad, { state: 'failed', problem: why }); pass(200)
  short(task(p, 'd', 'claude', { ...here, model: 'sonnet', effort: 'low' }), 'd', 'I got “d”. Do you want me to change something in the snake game?')
}
