import type { Body, Change, FileChange, LeftAlone, Problem, Project, Reply, Request, Step, StepKind, Task, World } from './types'

/// Tasks in your own folder and chats without one, for the recording. Like demo.ts it's never part of the real app.
/// ?own (with those) has a file that can be your own change, one outside the folder, a folder with too many to list, and a task that waits for copies.
/// ?folder (with ?full) has a finished task in the folder, another one that changed the same file, and two chats without a project.

type File = FileChange & { diff: string }
type Needs = {
  on: (k: string) => boolean; world: World; files: Map<string, File[]>; put: (t: Task, f: File[]) => void; set: (t: Task, c: Partial<Task>) => void; ev: (t: Task, b: Body) => void; send: (...c: Change[]) => void
  task: (p: Project | null, title: string, agent?: 'claude' | 'codex', o?: Partial<Task>) => Task; me: (t: Task, text: string, f?: string[]) => void; says: (t: Task, text: string) => void; did: (t: Task, s: Step, ms: number, out?: string | null) => void
  done: (t: Task, ms: number) => void; pass: (s: number) => void; step: (k: StepKind, title: string, o?: Partial<Step>) => Step; edit: (f: File) => Step; file: (p: string, text: string, state?: FileChange['state']) => File; fix: () => File[]; id: (p: string) => string
  stateOf: (f: File[]) => string
}
const bad = (text: string, detail: string | null = null): Problem => ({ kind: 'other', text, detail })
const HOME = 'C:\\Users\\sam\\Documents\\Savrion'
const without = ({ diff: _, ...f }: File): FileChange => f

export function folderDemo(n: Needs) {
  const { world, files, put, set, ev } = n
  /// What the task had changed at each snapshot, so that Undo knows what to go back to.
  /// With ?noname Git doesn't know who commits are from, until you say it.
  let called = false
  const snaps = new Map<string, File[]>(), had = (t: Task) => files.get(t.id) ?? []
  const list = (t: Task) => n.send({ is: 'task_files', task: t.id, files: had(t).map(without), state: n.stateOf(had(t)) })
  const letter = () => n.file('Newsletter autumn.docx', '+', 'added')
  const made = (): File[] => [{ ...letter(), binary: true, added: 0, why: 'The letter, ready to send.' }, { ...n.file('Budget 2027.xlsx', '+', 'added'), binary: true, added: 0 }, { ...n.file('start-morning.png', '+', 'added'), binary: true, added: 0 }, n.file('notes/sources.md', '@@ -0,0 +1,3 @@\n+# Where the numbers come from\n+\n+The price list of September.', 'added'), n.file('Newsletter preview.html', '@@ -0,0 +1,1 @@\n+<h1>Autumn at the pool</h1>', 'added')]
  const last = new Map<string, Task['works']>(), home = (t: Task) => `${HOME}\\${t.title.replace(/[<>:"/\\|?*]/g, '').slice(0, 60)}`
  return {
    snap: (t: Task, commit: string) => snaps.set(commit, had(t)),
    /// Null: for a copy the recording has its own simple rule.
    since: (t: Task, from: string | null): File[] | null => { const was = from !== null && t.works !== 'copy' ? snaps.get(from) : null; return was ? had(t).filter((f) => !was.some((x) => x.path === f.path && x.diff === f.diff)) : null },
    begins(project: string, works: Task['works'] | null | undefined): Partial<Task> {
      if (!project) return { works: 'alone', folder: null }
      const p = world.projects.find((x) => x.id === project)!, w = works ?? last.get(project) ?? (n.on('copies') ? 'copy' : 'folder')
      if (works) { last.set(project, works); p.works = works; n.send({ is: 'project', project: structuredClone(p) }) }
      return w === 'copy' ? { works: w, folder: null } : { works: w, folder: p.folder, beside: world.tasks.filter((t) => t.project === project && t.works === 'folder' && !t.deleted && ['working', 'starting', 'question'].includes(t.state)).map((t) => t.id) }
    },
    ends: (t: Task): Task['state'] => (!t.lines.files ? 'answered' : t.works === 'copy' ? 'ready' : 'done'),
    /// What a chat without a project does: it answers, and with a word such as "make" it makes a file.
    async chat(t: Task, text: string, say: (x: string) => Promise<void>, doing: (s: Step, ms: number) => Promise<void>) {
      if (!/\b(make|write|draw|create|plan|letter|sheet)\b/i.test(text)) return say('Short answer: yes, as long as you round at the end and not at every step.\n\nRounding every line can make the total a few cents off. Add the exact amounts first, then round the sum to whole cents.')
      await say('I’ll write it and put it in a file you can open.')
      const all = had(t).length ? [...had(t), n.file(`Version ${had(t).length + 1}.md`, '@@ -0,0 +1,1 @@\n+Again', 'added')] : made().slice(0, 2)
      for (const f of all) if (!had(t).some((x) => x.path === f.path)) await doing(n.step('edit', f.path, { file: f.path, diff: f.binary ? null : f.diff }), 700)
      put(t, all); set(t, { folder: t.folder ?? home(t) }); list(t)
      await say('It’s ready. The letter is one page, and the numbers behind it are in the sheet.')
    },
    fill(p: Project) {
      if (!n.on('folder')) return
      const other = n.task(p, 'Use cents everywhere', 'codex', { works: 'folder', folder: p.folder }); n.me(other, 'Use whole cents everywhere instead of euros.'); n.did(other, n.step('read', 'payments/retry.ts'), 300)
      const r = { ...n.fix()[0] }; put(other, [r, n.file('src/lib/money.ts', '@@ -1,2 +1,2 @@\n-export const euro = (n) => n.toFixed(2)\n+export const euro = (cents) => (cents / 100).toFixed(2)')]); n.did(other, n.edit(r), 900); n.says(other, 'All amounts are whole cents now, and they’re only turned into euros when you see them.'); n.done(other, 41_000)
      n.pass(200); const t = n.task(p, 'Charge an order only once', 'claude', { works: 'folder', folder: p.folder }); n.me(t, 'Why can a parent be charged twice? Fix it.'); n.did(t, n.step('read', 'payments/retry.ts'), 300)
      const all = n.fix().map((f, i) => (i === 2 ? { ...f, maybe: true } : f)); for (const f of all.slice(0, 3)) n.did(t, n.edit(f), 900)
      put(t, all.slice(0, 3)); n.says(t, 'A retry made a new payment each time. Now every order has one key, so the bank charges it once.'); n.done(t, 63_000)
      n.pass(90); n.me(t, 'Add it to the database too.'); const env = n.file('.env.local', '@@ -1,1 +1,2 @@\n DB=tidepool\n+PAY_KEYS=on')
      n.did(t, n.edit(all[3]), 700); n.did(t, n.edit(env), 500); put(t, [...all, env]); n.says(t, 'Done. New orders get their key in the database, and it’s switched on in `.env.local`.'); n.done(t, 22_000)
      const why = 'Git leaves this file out, so there is no earlier version to put back.'
      set(other, { state: 'done', also: [{ path: r.path, task: t.id }] }); set(t, { state: 'done', also: [{ path: r.path, task: other.id }], no_undo: [{ path: env.path, why }] })
      if (n.on('own')) {
        const c = n.task(p, 'Make the pages again', 'claude', { works: 'folder', folder: p.folder }); n.me(c, 'Build the pages again and clean up the old ones.'); n.did(c, n.step('read', 'site/pages.ts'), 300)
        ev(c, { type: 'step.unkept', data: { step: 'own', files: ['raw/first day.mov', 'raw/second day.mov'].map((path) => ({ path, why: 'It’s larger than 100 MB.' })), count: 3, why: null, ran: true } })
        n.did(c, n.step('command', 'pnpm build'), 5200); const f = (path: string, o: Partial<File> = {}): File => ({ ...n.file(path, '@@ -1,1 +1,1 @@\n-old\n+new'), path, maybe: true, ...o }), many = f('public/cache/', { binary: true, added: 0, removed: 0 })
        put(c, [f('site/index.html'), f('site/prices.html'), f('C:/Users/sam/Documents/prices.md', { maybe: false }), many]); n.says(c, 'All pages are new.'); n.done(c, 9000); set(c, { state: 'done', no_undo: [{ path: many.path, why: '2,140 files changed in here. Git leaves this file out, so there is no earlier version to put back.' }] })
        const d = n.task(p, 'Round the totals', 'codex', { works: 'folder', folder: p.folder }); n.me(d, 'Round all totals.'); put(d, [f('src/total.ts'), f('src/sum.ts', { maybe: false })]); n.says(d, 'Done.'); n.done(d, 4000); set(d, { state: 'done' })
        const k = n.task(p, 'Sort the pictures', 'claude', { works: 'folder', folder: p.folder }); n.me(k, 'Sort the pictures by date.'); set(k, { state: 'working', keeping: { done: 1200, of: 2500 } })
      }
      const ask = n.task(null, 'Is it fine to round per line?', 'claude', { works: 'alone' }); n.me(ask, 'Is it fine to round per line on an invoice?'); n.says(ask, 'Better not. Add the exact amounts first, then round the total once.'); n.done(ask, 6000); set(ask, { state: 'answered' })
      n.pass(60); const c = n.task(null, 'Autumn newsletter', 'claude', { works: 'alone' }); n.me(c, 'Write the autumn newsletter for parents, with a budget for next year and a picture.', ['C:\\Users\\sam\\Documents\\prices.pdf'])
      for (const f of made()) n.did(c, n.step(/png$/.test(f.path) ? 'picture' : 'edit', f.path, { file: f.path, diff: f.binary ? null : f.diff, why: /png$/.test(f.path) ? 'Made a picture' : null }), 900)
      put(c, made()); set(c, { folder: home(c) }); n.says(c, 'The newsletter is one page. The budget for next year is in the sheet, and the picture goes at the top of the letter.'); n.done(c, 74_000); set(c, { state: 'done' })
    },
    answer(r: Request, t: Task): Reply | null {
      switch (r.cmd) {
        case 'task.undo': {
          const { from, files: only, look } = r.args, was = from ? snaps.get(from) : [], now = had(t)
          if (!was) throw bad('Savrion doesn’t know this moment anymore, so it can’t go back to it.')
          if (['working', 'starting', 'question'].includes(t.state) && !look) throw bad('Stop the task first, then undo.')
          const same = (a: File, b?: File) => !!b && a.diff === b.diff, at = (l: File[], p: string) => l.find((x) => x.path === p), touched = [...new Set([...now, ...was].map((f) => f.path))].filter((p) => (!only || only.includes(p)) && !(at(now, p) && same(at(now, p)!, at(was, p))))
          const left: LeftAlone[] = [...t.no_undo.filter((l) => touched.includes(l.path)), ...(n.on('changedsince') && from?.startsWith('undone') ? touched.slice(0, n.on('allchanged') ? 99 : 1).map((path) => ({ path, why: 'It changed again afterwards, so it stays as it is now.' })) : [])], moves = touched.filter((p) => !left.some((l) => l.path === p)), part = moves.filter((p) => t.also.some((a) => a.path === p)), undo = { back: moves.filter((p) => !part.includes(p)), part, left, ...(n.on('own') ? { maybe: moves.filter((p) => at(now, p)?.maybe) } : {}) }
          if (look || !moves.length) return { is: 'undo', undo }
          const commit = n.id('undone'); snaps.set(commit, now)
          put(t, [...now.filter((f) => !moves.includes(f.path)), ...was.filter((f) => moves.includes(f.path))]); ev(t, { type: 'files.undone', data: { undo, commit } }); set(t, { state: ['done', 'answered', 'ready'].includes(t.state) ? (!t.lines.files ? 'answered' : t.works === 'copy' ? 'ready' : 'done') : t.state }); list(t)
          return { is: 'undo', undo }
        }
        case 'git.name': if (!/^[^\s@]+@[^\s@]+$/.test(r.args.email)) throw bad('That isn’t a whole email address, such as you@example.com.'); called = true; return { is: 'done' }
        case 'task.commit.draft': case 'task.commit': {
          const p = world.projects.find((x) => x.id === t.project), left: LeftAlone[] = had(t).filter((f) => /(^|\/)\.env/.test(f.path)).map((f) => ({ path: f.path, why: 'This file can hold keys, so it stays out of the commit.' })), go = had(t).filter((f) => !left.some((l) => l.path === f.path))
          if (!p?.base) throw bad('This folder has no Git, so there is nothing to commit to.')
          if (r.cmd === 'task.commit.draft') return { is: 'commit_draft', draft: { message: `${t.title}\n\nEvery order gets one key, so a retry never charges twice.`, branch: p.base, files: go.map(without), left, state: n.stateOf(had(t)) } }
          if (r.args.seen !== n.stateOf(had(t))) throw bad('The files changed since you looked. Look again, then commit.')
          if (!called && /[?&]noname\b/.test(location.search)) throw { kind: 'git_name', text: "Git doesn't know your name and email address yet. Every commit needs them.", detail: null } satisfies Problem
          const f = go.filter((x) => !r.args.leave.includes(x.path)); ev(t, { type: 'commit.done', data: { commit: 'c0ffee1', branch: p.base, message: r.args.message, lines: { files: f.length, added: f.reduce((a, x) => a + x.added, 0), removed: f.reduce((a, x) => a + x.removed, 0) } } })
          return { is: 'task', task: structuredClone(t) }
        }
        case 'task.place': {
          if (['working', 'starting', 'question', 'merging'].includes(t.state)) throw bad('Wait until the agent is done, or stop it first.')
          const p = world.projects.find((x) => x.id === r.args.project), from = t.works, moves = r.args.bring ? had(t).map((f) => f.path) : [], stayed: LeftAlone[] = moves.includes('notes/sources.md') ? [{ path: 'notes/sources.md', why: 'This folder already has a file with this name.' }] : []
          ev(t, { type: 'task.placed', data: { from, to: r.args.works, project: p?.id ?? null, folder: r.args.works === 'folder' ? p!.folder : null, brought: moves.filter((x) => !stayed.some((s) => s.path === x)), stayed } })
          if (!r.args.bring) put(t, [])
          set(t, { project: p?.id ?? '', works: r.args.works, folder: r.args.works === 'folder' ? p!.folder : null, state: t.state === 'done' || t.state === 'ready' || t.state === 'answered' ? (!t.lines.files ? 'answered' : r.args.works === 'copy' ? 'ready' : 'done') : t.state }); list(t)
          return { is: 'task', task: structuredClone(t) }
        }
        case 'task.save': if (!r.args.over && /exists/.test(r.args.to)) throw bad('There is already a file with this name.'); ((window as { saved?: object[] }).saved ??= []).push(r.args); return { is: 'done' }
      }
      return null
    },
  }
}
