// The overview and the search window with made up tasks, for `npm run dev` at /overview.html and for pictures. Never part of the real app.
// ?n=12 tasks (0, 1, 12, 500 …), ?long has very long names, ?calm needs nothing, ?limit has a plan that is almost used up, ?still never changes by itself.
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { ChatView } from './chat'
import { Speak, TaskTitle, TitleBar, Toast } from './frame'
import { useKeys } from './keys'
import { Shortcuts } from './shortcuts'
import type { Link } from './link'
import { OverviewNav, toOverview } from './nav'
import { Overview, OverviewBar } from './overview'
import { Search } from './palette'
import { Sidebar } from './side'
import { Review } from './review'
import { NewTask } from './start'
import { sWorld, use, useSignal, world as live } from './store'
import { Settings } from './settings'
import { begin } from './theme'
import type { Answer, FileChange, Problem, Project, Push, Question, Reply, Request, Step, Task, World } from './types'
import { go, leave, narrow, useUi, useView } from './ui'

const o = new URLSearchParams(location.search), on = (k: string) => o.has(k), N = +(o.get('n') ?? 12)
const t0 = Date.now(), ago = (m: number) => new Date(t0 - m * 60_000).toISOString()
const long = (s: string) => (on('long') ? `${s} Donaudampfschifffahrtsgesellschaftskapitänsmützenabzeichenverordnung and everything that belongs to it` : s)
const project = (id: string, used: number): Project => ({ id, name: long(id), folder: `C:\\Projects\\${id}`, base: 'main', tasks: 4, used: ago(used) })
const ans = (label: string, main = false, line: string | null = null): Answer => ({ id: label, label, line, main })
const choice = (title: string, line: string | null, answers: Answer[], many = false): Question['parts'][0] => ({ title: long(title), line, answers, many, free: true })
const ask = (id: string, parts: Question['parts'], kind: Question['kind'] = 'choice', step: Step | null = null): Question => ({ id: 'q' + id, kind, asked: ago(3), parts, step, steps: [] })
const run = (title: string, why: string | null): Step => ({ id: 's', kind: 'command', title, why, file: null, diff: null, more: [] })
const may = [ans('Allow'), ans('Decline')]
const lines = (files = 0, added = 0, removed = 0) => ({ files, added, removed })
const problem = (kind: Problem['kind'], text: string, detail: string | null = null): Problem => ({ kind, text, detail })

let n = 0
const task = (title: string, p: string, state: Task['state'], since: number, created: number, x: Partial<Task> = {}): Task => {
  const id = `t${n++}`
  return { id, project: p, chat: 'c' + id, title: long(title), agent: 'claude', model: 'opus-5.5', effort: 'high', setting: 'automatic', state, since: ago(since), created: ago(created), lines: lines(), question: null, problem: null, queue: [], context: null, merge: null, seq: 1, now: null, deleted: null, checks: [], ...x } as Task
}
const codex = { agent: 'codex', model: 'gpt-6.2-sol' } as const
const queued = (text: string) => ({ id: 'u' + text, text, files: [], when: 'after_step' as const })
const twelve = () => [
  task('Show cancelled lessons', 'coach-app', 'question', 20, 32, { lines: lines(3, 41, 8), question: ask('look', [choice('How should cancelled lessons look?', 'I’d cross them out. Then a coach sees why there is a gap.', [ans('Crossed out', true), ans('Hidden')])]) }),
  task('Fix double charge on retry', 'tidepool', 'question', 12, 40, { lines: lines(4, 46, 4), question: ask('mig', [{ title: 'Run this command?', line: 'It runs in the task’s own copy. It can’t reach your other files.', answers: may, many: false, free: false }], 'permission', run('pnpm db migrate --to 0042 --database copy', 'Adds one empty column to the copy of the database')) }),
  task('Keys for old orders', 'tidepool', 'question', 4, 25, { lines: lines(2, 18, 0), question: ask('keys', [choice('Should orders from before today get a key too?', 'Without it, a retry of an older order can still charge a parent twice.', [ans('Yes, add it', true, 'Fills 2,100 empty keys'), ans('No, leave them', false, 'Only new orders are safe'), ans('Only open orders', false, 'About 40 of them')]), choice('What should the log keep?', null, [ans('The key'), ans('The time of every retry'), ans('The name of the parent')], true)]) }),
  task('Fix broken anchors', 'docs-site', 'failed', 6, 30, { ...codex, lines: lines(1, 6, 6), problem: problem('offline', 'Codex couldn’t reach its servers', 'connect ETIMEDOUT') }),
  task('Add CSV export to attendance', 'tidepool', 'ready', 12, 96, { ...codex, lines: lines(8, 212, 18) }),
  task('Rate-limit the login endpoint', 'tidepool', 'working', 6, 31, { ...codex, lines: lines(5, 124, 14) }),
  task('Move sessions to Redis', 'tidepool', 'working', 14, 62, { lines: lines(6, 158, 97), queue: [queued('Keep the old cookie name')] }),
  task('Rewrite the hosting guide', 'docs-site', 'working', 0.5, 18, { ...codex, lines: lines(3, 126, 88) }),
  task('Dark mode for the calendar', 'tidepool', 'stopped', 5, 120, { lines: lines(24, 452, 57) }),
  task('Fix phone number check', 'tidepool', 'merged', 50, 130, { lines: lines(2, 12, 5) }),
  task('Faster class search', 'tidepool', 'merged', 155, 260, { ...codex, lines: lines(4, 48, 31) }),
  task('Update 6 packages', 'tidepool', 'merged', 1900, 2000, { lines: lines(2, 41, 41) }),
]
const some = 'Fix Add Move Rewrite Remove Test Show Hide Speed Explain Rename Split'.split(' '), what = 'double charge,login page,calendar,invoice mail,photo upload,price table,hosting guide,retry of payments,search box,weekly report,phone numbers,old sessions'.split(',')
const many = (count: number) => Array.from({ length: count }, (_, i): Task => {
  const p = ['tidepool', 'coach-app', 'docs-site'][i % 3], title = `${some[i % 12]} the ${what[(i * 7) % 12]} ${i}`, a = i % 2 ? codex : {}, l = lines(1 + (i % 9), (i * 37) % 400, (i * 13) % 90)
  return i % 10 < 2 ? task(title, p, 'question', i % 900, i + 900, { ...a, lines: l, question: ask(String(i), [choice(`Should the ${what[i % 12]} also work without internet?`, null, [ans('Yes', true), ans('No')])]) })
    : i % 10 === 2 ? task(title, p, 'ready', i, i + 60, { ...a, lines: l }) : i % 10 < 6 ? task(title, p, 'working', i % 60, i + 5, { ...a, lines: l }) : i % 10 === 6 ? task(title, p, 'stopped', i, i + 80, { ...a, lines: l }) : task(title, p, 'merged', i * 9, i * 10, { ...a, lines: l })
})
const tasks = N === 0 ? [] : N === 1 ? [twelve()[0]] : N <= 12 ? twelve().slice(0, N) : [...twelve(), ...many(N - 12)]
const left = on('calm') ? tasks.filter((t) => !['question', 'failed', 'ready'].includes(t.state)) : tasks
const efforts = ['low', 'medium', 'high'] as const
const world: World = {
  terms: [], autos: [], skills: [], git: null, waits: [],
  projects: [project('tidepool', 1), project('coach-app', 60), project('docs-site', 90)].slice(0, N === 0 ? 1 : 3), tasks: left, allowed: [],
  agents: [
    { kind: 'claude', version: '3.4.1', found: true, signed_in: true, estimates: [], limits: [{ name: '5 hours', used: N === 0 ? 0 : 39, resets: ago(-100) }], models: [{ id: 'opus-5.5', name: 'Opus 5.5', efforts: [...efforts], default: true }] },
    { kind: 'codex', version: N === 0 ? null : '1.9.0', found: N !== 0, signed_in: N === 0 ? null : true, estimates: [], limits: on('limit') ? [{ name: '5 hours', used: 92, resets: ago(-100) }] : [], models: [{ id: 'gpt-6.2-sol', name: 'GPT-6.2 Sol', efforts: [...efforts], default: true }] },
  ],
}

let send: (p: Push) => void = () => {}
const set = (id: string, x: Partial<Task>) => { const i = world.tasks.findIndex((t) => t.id === id); if (i < 0) return; const t = (world.tasks[i] = { ...world.tasks[i], ...(x.state ? { since: new Date().toISOString() } : {}), ...x }); send({ t: 'changes', changes: [{ is: 'task', task: t }] }) }
const file = (path: string, added: number, removed: number): FileChange => ({ path: on('long') ? `packages/a-very-long-package-name/source/TheMostImportantPartOf${path.split('/').at(-1)}` : path, from: null, state: 'changed', added, removed, binary: false, maybe: false })
let merge = 0
function answer(r: Request): Reply {
  const id = 'task' in r.args ? (r.args as { task: string }).task : '', t = world.tasks.find((x) => x.id === id)
  switch (r.cmd) {
    case 'task.answer': set(id, { state: 'working', question: null }); if (!on('still')) setTimeout(() => set(id, { state: 'ready', lines: lines(3, 58, 9) }), 9000); break
    case 'task.continue': set(id, { state: 'working', problem: null, queue: [] }); break
    case 'task.stop': set(id, { state: 'stopped' }); break
    case 'task.set': set(id, { title: r.args.title ?? t!.title }); break
    case 'task.merge': { const until = new Date(Date.now() + 10_000).toISOString(); set(id, { state: 'merging', merge: { until, into: 'main', started: false } }); merge = window.setTimeout(() => { set(id, { merge: { until, into: 'main', started: true } }); setTimeout(() => set(id, { state: 'merged', merge: null }), 900) }, 10_000); break }
    case 'task.merge.undo': clearTimeout(merge); set(id, { state: 'ready', merge: null }); break
    case 'task.delete': world.tasks = world.tasks.filter((x) => x.id !== id); send({ t: 'changes', changes: [{ is: 'task_gone', id }] }); break
    case 'task.start': { const x = task(r.args.text.split(' ').slice(0, 6).join(' '), r.args.project, 'working', 0, 0, { agent: r.args.agent }); world.tasks.push(x); set(x.id, {}); return { is: 'task', task: x } }
    case 'task.files': return { is: 'files', state: 's1', files: t?.lines.files ? [file('attendance/export.ts', 8, 1), file('attendance/classes.ts', 6, 0), ...Array.from({ length: t.lines.files - 2 }, (_, i) => file(`attendance/part${i}.ts`, 9, 2))] : [] }
    case 'task.diff': return { is: 'text', text: '' }
    case 'chat.read': return { is: 'events', events: [], more: false }
    case 'agents.check': return { is: 'agents', agents: world.agents }
  }
  return { is: 'done' }
}
const none = () => {}
const link: Link = {
  attach(f) { send = (p) => queueMicrotask(() => f(structuredClone(p))); send({ t: 'snapshot', snapshot: world }) },
  send(r) { const ok = answer(r); setTimeout(() => send({ t: 'reply', id: r.id, result: { ok } }), 30) },
  pickFolder: async () => null, pickFiles: async () => [], picture: () => null, openUrl: none, showFolder: async () => {}, openEditor: async () => {}, startup: async () => null, setStartup: async () => {}, saveAs: async () => null, window: { minimise: none, maximise: none, close: none, fullScreen: none, drag: none, zoom: none, onFullScreen: () => none }, onDrop: none,
}
// For the tests: change a task from outside, as the engine does.
Object.assign(window, { overviewDemo: { set, world, live, merge: (id: string) => void answer({ id: 0, cmd: 'task.merge', args: { task: id, seen: 's1', message: null } }) } })

function App() {
  useKeys(); useSignal(sWorld)
  const u = useUi(), v = useView(), at = v.at as string, id = 'task' in v ? v.task : ''
  if (!live.projects.size) return null
  if (v.at === 'settings') return <div className="app"><Settings page={v.page} project={v.project} open={(page, project) => go({ at: 'settings', page, ...(project && { project }) })} leave={leave} /><Toast /><Shortcuts /><Search /></div>
  return (
    <div className="app">
      {(narrow() ? u.over === 'side' : u.side) && <Sidebar />}
      <main>{at === 'overview' ? <OverviewBar /> : at === 'new' ? <TitleBar /> : <TaskTitle key={id} id={id} />}
        <div className="body">{at === 'overview' ? <Overview /> : at === 'new' ? <NewTask /> : at === 'chat' ? <ChatView key={id} id={id} /> : <Review key={id} id={id} />}</div></main>
      {on('nav') && <nav style={{ position: 'fixed', left: 0, bottom: 60, width: '296rem' }}><OverviewNav /></nav>}
      <Toast /><Speak /><Shortcuts /><Search />
    </div>
  )
}
localStorage.clear(); begin()
toOverview()
createRoot(document.getElementById('root')!).render(<StrictMode><App /></StrictMode>)
use(link)
