import type { Id, Program, Reply, Request, Task } from './types'

/// Programs that go on after their turn. Like demo.ts it's never part of the real app.
/// ?runs (with ?full): a website of a task that is ready. &dead: it isn't running. &why: it ended by itself. &named: only its address is known.
/// &other: something else is there. &several: four of them. &window: one with a window of its own.

type Needs = { on: (k: string) => boolean; tasks: () => Task[]; set: (t: Task, c: Partial<Task>) => void; wait: (ms: number) => Promise<unknown>; no: (text: string) => never; long: (s: string) => string }
export function runsDemo({ on, tasks, set, wait, no, long }: Needs) {
  const since = new Date().toISOString(), web = (port: number, c: Partial<Program> = {}): Program => ({ id: `run${port}`, name: `localhost:${port}`, address: `http://localhost:${port}/`, state: 'running', command: 'npm run dev', since, why: null, ...c })
  const change = (t: Task, id: Id, c: Partial<Program>) => set(t, { programs: t.programs!.map((p) => (p.id === id ? { ...p, ...c, since: new Date().toISOString() } : p)) })
  return {
    fill() {
      const t = tasks().find((t) => t.title.startsWith('Fix double')); if (!t || !on('runs')) return
      t.programs = on('several') ? [web(5173), web(8080, { command: 'python -m http.server 8080' }), web(5432, { address: null, command: 'postgres -D data' }), web(6006, { state: 'stopped', command: 'npm run storybook' })]
        : [on('window') ? web(1, { name: long('Snake'), address: null, command: 'python snake.py' }) : web(5173, on('why') ? { state: 'stopped', why: 'Error: Cannot find module ‘vite’' } : on('named') ? { state: 'stopped', command: null } : on('other') ? { state: 'other' } : on('dead') ? { state: 'stopped' } : {})]
    },
    answer(r: Request, t?: Task): Reply | null {
      switch (r.cmd) {
        case 'task.program.look': return { is: 'done' }
        case 'task.program.stop': change(t!, r.args.program, { state: 'stopped', why: null }); return { is: 'done' }
        case 'task.program.forget': set(t!, { programs: t!.programs!.filter((p) => p.id !== r.args.program) }); return { is: 'done' }
        case 'task.program.start': {
          const p = t!.programs!.find((p) => p.id === r.args.program); if (!p?.command) return no('Savrion doesn’t know how this was started. Ask the agent to start it.')
          change(t!, p.id, { state: 'starting', why: null }); void wait(900).then(() => change(t!, p.id, on('fails') ? { state: 'stopped', why: 'Error: Cannot find module ‘vite’' } : { state: 'running' })); return { is: 'done' }
        }
        default: return null
      }
    },
  }
}
