import type { Change, Ci, FileChange, GitHub, GitHubPart, Id, Issue, IssuePage, Problem, Pull, PullFile, PullPage, Reply, Request, Said, Talk, Task, World } from './types'

/// GitHub of the recording. Nothing here goes to the internet, and what you post stays in this window.
/// ?ghmissing: the program isn't there. ?ghout: signed out. ?ghoffline: no internet, with what was read before. ?ghnever: no internet and
/// nothing was read. ?ghwait: GitHub asks for a break. ?ghempty: nothing is open. ?ghnone: no project is on GitHub. ?ghtheirs: someone pushed first.
/// ?ghdone: a task that is already in a pull request. ?ghpush: someone pushes after you opened the first pull request.

const MIN = 60_000, HOUR = 60 * MIN, DAY = 24 * HOUR
type File = FileChange & { diff: string }
export function githubDemo({ on, world, long, send, files, start, wait }: { on: (k: string) => boolean; world: World; long: (s: string) => string; send: (c: Change) => void; files: (t: Task) => File[]; start: (r: { project: Id; title: string; text: string }) => Task; wait: (ms: number) => Promise<void> }) {
  let reads = 0 // the title bar and the page both read it
  const hubs = new Map<Id, GitHub>(), ago = (ms: number) => new Date(Date.now() - ms).toISOString(), no = (kind: Problem['kind'], text: string): never => { throw { kind, text, detail: null } }
  const ci = (name: string, state: Ci['state'], ms = 60_000, o: Partial<Ci> = {}): Ci => ({ id: state === 'waiting' ? null : '9' + name.length + name.charCodeAt(0), run: '7001', name, state, began: ago(9 * MIN), ended: state === 'passed' || state === 'failed' ? new Date(Date.now() - 9 * MIN + ms).toISOString() : null, url: 'https://github.com/tide/tidepool/actions/runs/7001', says: null, ...o })
  const pull = (number: number, title: string, o: Partial<Pull>): Pull => ({ number, title: long(title), url: `https://github.com/tide/tidepool/pull/${number}`, author: 'sam', mine: true, state: 'open', head: String(number).repeat(14).slice(0, 40), branch: title.toLowerCase().replace(/[^a-z]+/g, '-'), fork: null, into: 'main', lines: { files: 3, added: 48, removed: 12 }, opened: ago(5 * HOUR), updated: ago(20 * MIN), merged: null, merged_by: null, fits: 'clean', verdict: 'none', approved_by: [], changes_by: [], asked: [], asks_me: false, ci: [ci('Types', 'passed', 41_000), ci('Unit tests', 'passed', 96_000), ci('Build', 'passed', 130_000)], open_talks: 0, comments: 0, labels: [], closes: [], risk: 'low', risk_why: null, matter: [], read: [], merging: null, stopped: null, ...o })
  const said = (author: string, ms: number, text: string): Said => ({ id: 'c' + Math.abs([...author + text].reduce((n, c) => (n * 31 + c.charCodeAt(0)) | 0, 7)), author, at: ago(ms), text })

  const refund = `@@ -20,11 +20,15 @@ import { mail } from "./mail";\n \n // Sends the money back and tells the parent\n export async function refund(order: Order) {\n-  await bank.refund(order.payment);\n+  const part = order.refunded ?? 0;\n+  if (part >= order.total) return;\n+  await bank.refund(order.payment, { amount: order.total - part });\n+  await db.orders.update(order.id, { refunded: order.total });\n   await mail.send(order.parent, {\n     kind: "refund",\n-    amount: order.total,\n+    amount: order.total - part,\n   });\n }\n`
  const job = `@@ -1,6 +1,9 @@\n import { every } from "./cron";\n+import { refund } from "../payments/refund";\n \n every("night", async () => {\n   await closeOldCarts();\n+  for (const o of await db.orders.cancelled()) await refund(o);\n });\n`
  const copy = `@@ -8,4 +8,4 @@\n export const refundText = {\n-  title: "Refund sent",\n+  title: "Your money is on its way",\n   days: 5,\n };\n`
  const spec = `@@ -12,7 +12,7 @@ test("a refund reaches the parent", async () => {\n   const order = await orders.make({ total: 4800 });\n   await refund(order);\n-  expect(mail.last().amount).toBe(4800);\n+  expect(mail.last().amount).toBe("€48.00");\n });\n`
  const file = (path: string, diff: string | null, why: string | null = null, o: Partial<FileChange> = {}): PullFile => { const l = (diff ?? '').split('\n'); return { change: { path: on('long') ? `packages/a-very-long-package-name-that-never-ends/${path}` : path, from: null, state: 'changed', added: l.filter((x) => x[0] === '+').length, removed: l.filter((x) => x[0] === '-').length, binary: false, maybe: false, ...o }, diff: diff && `diff --git a/${path} b/${path}\n--- a/${path}\n+++ b/${path}\n${diff}`, why } }
  type Body = Omit<PullPage, 'pull'>
  const pages = new Map<number, Body>(), page = (o: Partial<Body>): Body => ({ text: '', files: [], comments: [], reviews: [], talks: [], more: false, can_push: true, ...o })
  const talk = (f: string, line: number | null, l: Said[], o: Partial<Talk> = {}): Talk => ({ file: on('long') ? `packages/a-very-long-package-name-that-never-ends/${f}` : f, line, old: false, solved: false, outdated: false, said: l, ...o })
  pages.set(412, page({ text: 'Teachers can save the attendance of a group as a file.\n\nCloses #377.', files: [file('attendance/export.ts', `@@ -0,0 +1,9 @@\n+import { rows } from "./rows";\n+\n+// One line per child, in the order of the list\n+export function toCsv(group: Group) {\n+  return rows(group)\n+    .map((r) => [r.name, r.date, r.there ? "yes" : "no"])\n+    .map((l) => l.map(quote).join(";"))\n+    .join("\\r\\n");\n+}\n`), file('attendance/refund-mail.test.ts', spec), file('attendance/button.tsx', copy)],
    talks: [talk('attendance/export.ts', 7, [said('mira', 70 * MIN, 'Does a name with a `;` in it stay in one column? Maybe add a test for that.')]), talk('attendance/button.tsx', 9, [said('noor', 50 * MIN, 'Teachers look for the word **Save** first. <img src="https://example.com/track.png" alt="screenshot">')])], reviews: [{ kind: 'changes_asked', said: said('mira', 69 * MIN, 'Two small things, then it’s good.') }] }))
  pages.set(418, page({ text: 'Parents who cancel a lesson now get back **exactly** what is left to pay back.\n\n- A refund never goes out twice\n- The night job picks up what was missed\n\n<!-- Please describe your change -->\n<script>alert("no")</script>', files: [file('payments/refund.ts', refund, 'Changes how much money goes back'), file('jobs/night.ts', job, 'Runs by itself every night, for every cancelled order'), file('texts/refund.ts', copy), file('payments/refund.test.ts', spec), file('docs/refund.png', null, null, { binary: true, added: 0, removed: 0 })],
    talks: [talk('payments/refund.ts', 25, [said('noor', 3 * HOUR, 'What happens when the bank says no halfway?'), said('mira', 2.6 * HOUR, 'Then `refunded` stays as it was and the night job tries again.')]), talk('payments/refund.ts', null, [said('mira', 4 * HOUR, 'This was about the old name.')], { solved: true })], comments: [said('noor', 2 * HOUR, 'I tried it with three test orders and the amounts are right.')] }))
  pages.set(421, page({ text: 'Moves every calendar to the new date library.', files: [file('calendar/week.ts', job), file('calendar/month.ts', copy)] }))
  pages.set(409, page({ text: 'The first page waits for less.', files: [file('web/first.ts', copy), file('web/load.ts', job, 'Is loaded on every page')], reviews: [{ kind: 'approved', said: said('mira', 30 * MIN, '') }] }))
  const mk = (p: World['projects'][number]): GitHub => ({ project: p.id, repo: null, url: null, me: 'sam', can_write: true, ways: ['squash', 'merge', 'rebase'], pulls: [], merged: [], issues: [], more_issues: false, pulls_at: ago(2 * MIN), issues_at: ago(2 * MIN), problem: null, wait_until: null })
  const issue = (number: number, title: string, o: Partial<Issue> = {}): Issue => ({ number, title: long(title), url: `https://github.com/tide/tidepool/issues/${number}`, author: 'lena', labels: [], mine: false, people: [], comments: 0, opened: ago(3 * DAY), updated: ago(DAY), ...o })
  const issuePages = new Map<number, Partial<IssuePage>>([[389, { text: 'Since last week parents who get a refund see the amount **twice** in the mail: once as `4800` and once as `€48.00`.\n\nSteps:\n\n1. Cancel a paid lesson\n2. Look at the mail\n\n- [ ] The amount is there once, with the euro sign\n- [ ] A refund of a part shows only that part', comments: [said('mira', 2 * DAY, 'I think this came with the new mail texts. The number comes from `refund.ts`.'), said('lena', 30 * HOUR, 'Three parents called about it today.')], points: ['The amount is there once, with the euro sign', 'A refund of a part shows only that part'] }], [391, { text: 'Orders from before May have no key, so a retry of those can still charge twice.', points: [] }]])

  /// Called when the projects and the tasks are there.
  const fill = () => {
    for (const p of world.projects) {
      const g = mk(p); hubs.set(p.id, g)
      if (on('ghmissing')) { Object.assign(g, { pulls_at: null, issues_at: null, problem: { kind: 'github_missing', text: 'GitHub’s own program isn’t on this computer.', detail: null } }); continue }
      if (on('ghout')) { Object.assign(g, { pulls_at: null, issues_at: null, problem: { kind: 'github_signed_out', text: 'You’re signed out of GitHub.', detail: null } }); continue }
      if (on('ghnever')) { Object.assign(g, { pulls_at: null, issues_at: null, problem: { kind: 'offline', text: 'There is no internet.', detail: null } }); continue }
      if (on('ghnone') || p.name.startsWith('docs')) { Object.assign(g, { pulls_at: null, issues_at: null, problem: { kind: 'github_none', text: 'This project isn’t on GitHub.', detail: null } }); continue }
      const tide = p.name.startsWith('tidepool'); g.repo = tide ? 'tide/tidepool' : 'tide/coach-app'; g.url = 'https://github.com/' + g.repo
      if (on('ghoffline')) Object.assign(g, { pulls_at: ago(47 * MIN), issues_at: ago(47 * MIN), problem: { kind: 'offline', text: 'There is no internet.', detail: null } })
      if (on('ghwait')) Object.assign(g, { problem: { kind: 'github_wait', text: 'GitHub asks for a break.', detail: null }, wait_until: new Date(Date.now() + 12 * MIN).toISOString() })
      if (on('ghempty')) continue
      if (tide) {
        g.pulls = [
          pull(412, 'Add CSV export to attendance', { lines: { files: 3, added: 58, removed: 3 }, verdict: 'changes_asked', changes_by: ['mira'], open_talks: 2, ci: [ci('Refund mail', 'failed', 134_000, { id: '9002', says: 'One of 3 tests fails: the amount has a euro sign now.' }), ci('Types', 'passed', 41_000), ci('Unit tests', 'passed', 96_000), ci('Build', 'passed', 130_000), ci('Lint', 'passed', 22_000)], opened: ago(26 * HOUR), updated: ago(9 * MIN), comments: 2 }),
          pull(418, 'Give back what is left after a cancelled lesson', { author: 'mira', mine: false, asks_me: true, asked: ['sam'], verdict: 'needed', lines: { files: 5, added: 214, removed: 38 }, risk: 'high', risk_why: 'sends money back, and runs by itself every night', matter: pages.get(418)!.files.filter((f) => f.why).map((f) => f.change.path), updated: ago(38 * MIN), open_talks: 1 }),
          pull(409, 'Faster first page', { ...(on('ghfits') ? { fits: 'clash' as const } : {}), verdict: 'approved', approved_by: ['mira'], lines: { files: 2, added: 31, removed: 64 }, updated: ago(31 * MIN), risk: 'some', risk_why: 'is loaded on every page', matter: ['web/load.ts'] }),
          pull(421, 'Move the calendar to the new dates', { ci: [ci('Types', 'passed', 41_000), ci('Unit tests', 'running'), ci('Build', 'running'), ci('Lint', 'waiting')], updated: ago(4 * MIN), opened: ago(6 * MIN) }),
          pull(415, 'Teachers can swap a lesson', { verdict: 'needed', asked: ['noor'], lines: { files: 11, added: 402, removed: 87 }, risk: 'some', risk_why: 'changes who may see a lesson', updated: ago(3 * HOUR), opened: ago(2 * DAY) }),
          pull(420, 'Try another font in the app', { author: 'noor', mine: false, state: 'draft', fits: 'clash', updated: ago(DAY), opened: ago(3 * DAY), lines: { files: 6, added: 90, removed: 71 } }),
          pull(417, 'Bump eslint from 9.1 to 9.3', { author: 'dependabot[bot]', mine: false, updated: ago(8 * HOUR), opened: ago(9 * HOUR), lines: { files: 2, added: 40, removed: 38 } })]
        g.merged = [['Shorter names in the menu', 405, 1], ['Remember the last group', 403, 3], ['Photos stay sharp', 401, 5]].map(([t, n, h]) => pull(n as number, t as string, { state: 'merged', merged: new Date(Math.max(new Date().setHours(0, 0, 0, 0), Date.now() - (h as number) * 20 * MIN)).toISOString(), merged_by: h === 3 ? 'mira' : 'sam' }))
        g.issues = [issue(389, 'A refund shows the amount twice', { mine: true, people: ['sam'], labels: ['bug', 'payments'], comments: 2, opened: ago(2 * DAY) }), issue(394, 'Remember which group I looked at last', { mine: true, people: ['sam'], labels: ['idea'], opened: ago(9 * DAY) }), issue(391, 'Old orders have no key yet', { author: 'mira', labels: ['payments'], opened: ago(5 * DAY) }), issue(397, 'The calendar starts on Sunday for new schools', { labels: ['bug'], opened: ago(4 * HOUR), comments: 1 }), issue(396, 'Dark mode for the parent page', { labels: ['idea'], opened: ago(DAY), comments: 7 }), issue(380, 'Export to the school’s own system', { people: ['noor'], opened: ago(31 * DAY), comments: 12 })]
        const t = world.tasks.find((x) => x.title.startsWith('Keys for old')); if (t) t.github = { repo: g.repo, issue: 391, pull: null, url: null, branch: null, branch_repo: null, head: null, pushed: null, state: null, theirs: false, merged: false }
        const d = on('ghdone') && world.tasks.find((x) => x.title.startsWith('Fix double')); if (d) d.github = { repo: g.repo, issue: null, pull: 412, url: g.url + '/pull/412', branch: 'fix-double-charge-on-retry', branch_repo: g.repo, head: 'a'.repeat(40), pushed: ago(40 * MIN), state: 'older', theirs: false, merged: false }
      } else { g.pulls = [pull(88, 'Show the trainer’s phone number', { author: 'noor', mine: false, asks_me: true, asked: ['sam'], verdict: 'needed', updated: ago(2 * HOUR), url: g.url + '/pull/88' })]; g.issues = [issue(81, 'Cancelled lessons still send a reminder', { url: g.url + '/issues/81', author: 'noor', labels: ['bug'], opened: ago(6 * DAY) })] }
    }
  }
  const tell = (g: GitHub) => send({ is: 'github', github: structuredClone(g) }), hub = (p: Id) => { let g = hubs.get(p); if (!g) { const w = world.projects.find((x) => x.id === p) ?? no('other', 'This project is gone'); g = mk(w); g.problem = { kind: 'github_none', text: 'This project isn’t on GitHub.', detail: null }; g.pulls_at = g.issues_at = null; hubs.set(p, g) } return g }
  const one = (g: GitHub, n: number): Pull => g.pulls.find((p) => p.number === n) ?? g.merged.find((p) => p.number === n) ?? no('github_moved', 'This pull request isn’t there anymore.')
  const pageOf = (p: Pull): Body => { let b = pages.get(p.number); if (!b) pages.set(p.number, (b = page({ text: 'Makes this a little better.', files: [file('web/menu.ts', copy), file('web/names.ts', job)] }))); return b }
  const errors = { line: 'AssertionError: expected 4800 to be "€48.00"', after: ['  at refund-mail.test.ts:15:29', '  expected: "€48.00"', '  received: 4800'], at: 2871, of: 2914, place: 'attendance/refund-mail.test.ts:15' }
  const part = (g: GitHub, p: GitHubPart) => { const i = g.issues.find((x) => x.number === p.number), b = pages.get(p.number); return p.is === 'issue' ? `Issue #${p.number}: ${i?.title}\nby ${i?.author}\n\n${issuePages.get(p.number)?.text ?? 'No text.'}${p.picked.length ? `\n\nPicked by the user as what has to be true:\n${p.picked.map((x) => `- ${x}`).join('\n')}` : ''}` : p.is === 'check' ? `Check “Refund mail” of #${p.number} failed.\n\n${errors.place}\n${errors.line}\n${errors.after.join('\n')}` : p.is === 'talk' ? b?.talks.find((t) => t.said[0].id === p.id)?.said.map((s) => `${s.author}: ${s.text}`).join('\n\n') ?? '' : `Pull request #${p.number}: ${g.pulls.find((x) => x.number === p.number)?.title}\n\n${b?.text ?? ''}` }
  const timers = new Map<string, ReturnType<typeof setTimeout>>()
  let signing: ReturnType<typeof setTimeout>[] = []

  // Same project, pull number and thread IDs, different destination.
  if (on('ghreview')) window.addEventListener('demo-review', event => {
    const { repo, me } = (event as CustomEvent).detail
    for (const g of hubs.values()) if (g.pulls.some(p => p.number === 418)) {
      g.repo = repo; g.url = 'https://github.com/' + repo; g.me = me
      for (const p of g.pulls) { p.url = g.url + '/pull/' + p.number; p.mine = p.author === me }
      tell(g)
    }
  })

  /// Null: this call isn't about GitHub.
  async function answer(r: Request, t?: Task): Promise<Reply | null> {
    switch (r.cmd) {
      case 'github.read': { const g = hub(r.args.project); if (r.args.age !== 'kept') await wait(on('slow') ? 4000 : 60); if (!g.problem && r.args.age !== 'kept') g[r.args.what === 'pulls' ? 'pulls_at' : 'issues_at'] = new Date().toISOString(); return { is: 'github', github: structuredClone(g) } }
      case 'github.pull': { const g = hub(r.args.project), p = one(g, r.args.number); await wait(60); if (on('ghpush') && ++reads > 2) p.head = 'f'.repeat(40); return { is: 'pull', page: structuredClone({ pull: p, ...pageOf(p) }) } }
      case 'github.issue': { const i = hub(r.args.project).issues.find((x) => x.number === r.args.number) ?? no('github_moved', 'This issue isn’t there anymore.'); await wait(60); return { is: 'issue', page: structuredClone({ issue: i, open: true, text: '', comments: [], more: false, points: [], ...issuePages.get(i.number) }) } }
      case 'github.why': await wait(120); return { is: 'why', why: errors }
      case 'github.log': await wait(120); return { is: 'text', text: Array.from({ length: 2914 }, (_, i) => (i === 2870 ? errors.line : i > 2870 && i < 2874 ? errors.after[i - 2871] : `2026-05-12T14:41:${String(i % 60).padStart(2, '0')}Z  ${i % 9 ? `✓ passes test ${i}` : 'npm run test'}`)).join('\n') }
      case 'github.seen': { const g = hub(r.args.project), p = one(g, r.args.number); p.read = r.args.read ? [...new Set([...p.read, r.args.file])] : p.read.filter((f) => f !== r.args.file); tell(g); return { is: 'done' } }
      case 'github.quote': await wait(40); return { is: 'quote', path: `C:\\data\\files\\q\\github-${r.args.part.number}.md`, text: part(hub(r.args.project), r.args.part) }
      case 'github.task': { const n = start({ project: r.args.project, title: r.args.title, text: r.args.text }), g = hub(r.args.project), p = r.args.pull ? one(g, r.args.number) : null; n.github = { repo: g.repo!, issue: p ? null : r.args.number, pull: p ? p.number : null, url: p?.url ?? null, branch: p?.branch ?? null, branch_repo: g.repo, head: p?.head ?? null, pushed: null, state: null, theirs: !!p && !p.mine, merged: false }; send({ is: 'task', task: structuredClone(n) }); return { is: 'task', task: structuredClone(n) } }
      case 'github.post': {
        const g = hub(r.args.project), x = r.args.post; await wait(300); if (on('ghrefuse')) no('github_no_rights', 'GitHub didn’t allow this. You may only read in this repository.')
        if (x.is === 'issue') { const i = issue(430, x.title, { url: g.url + '/issues/430', author: 'sam', opened: new Date().toISOString() }); g.issues.unshift(i); issuePages.set(430, { text: x.text, points: [] }); tell(g); return { is: 'posted', url: i.url, number: 430 } }
        const p = one(g, x.number), b = pageOf(p), mine = (text: string) => ({ ...said('sam', 0, text), id: 'n' + Math.random() })
        if (x.is === 'comment') b.comments.push(mine(x.text)); else if (x.is === 'answer') b.talks.find((y) => y.said[0].id === x.to)?.said.push(mine(x.text)); else if (x.is === 'ready') p.state = 'open'
        else if (x.is === 'rerun') p.ci = p.ci.map((c) => (c.state === 'failed' ? { ...c, state: 'running', ended: null } : c))
        else if (x.is === 'review') { b.reviews.push({ kind: x.kind, said: mine(x.text) }); for (const l of x.lines) b.talks.push({ file: l.file, line: l.line, old: l.old, solved: false, outdated: false, said: [mine(l.text)] }); if (x.kind !== 'comment') Object.assign(p, { asks_me: false, asked: [], verdict: x.kind, ...(x.kind === 'approved' ? { approved_by: ['sam'] } : { changes_by: ['sam'] }) }) }
        tell(g); return { is: 'posted', url: p.url, number: null }
      }
      case 'github.merge': {
        const g = hub(r.args.project), p = one(g, r.args.number), k = `${g.project} ${p.number}`, now = !r.args.when_passed
        if (p.head !== r.args.head) no('github_moved', 'Someone pushed new commits. Look at them first.')
        p.merging = { head: p.head, way: r.args.way, until: now ? new Date(Date.now() + 10_000).toISOString() : null, started: false, says: now ? null : `“${p.ci.find((c) => c.state === 'running' || c.state === 'waiting')?.name ?? 'CI'}” isn’t done yet.` }; tell(g)
        if (now) timers.set(k, setTimeout(() => { p.merging = { ...p.merging!, started: true }; tell(g); setTimeout(() => { Object.assign(p, { state: 'merged', merging: null, merged: new Date().toISOString(), merged_by: 'sam' }); g.pulls = g.pulls.filter((x) => x !== p); g.merged.unshift(p); tell(g) }, 800) }, 10_000))
        return { is: 'done' }
      }
      case 'github.merge.undo': { const g = hub(r.args.project), p = one(g, r.args.number); if (!p.merging || p.merging.started) no('other', 'It’s too late to take this back.'); clearTimeout(timers.get(`${g.project} ${p.number}`)); p.merging = null; tell(g); return { is: 'done' } }
      case 'github.draft': {
        const g = hub(t!.project); await wait(80); if (g.problem && g.problem.kind !== 'github_wait') throw g.problem
        const l = files(t!)
        return { is: 'pull_draft', draft: { repo: g.repo!, branch_repo: t!.github?.branch_repo ?? g.repo!, branch: t!.github?.branch ?? t!.title.toLowerCase().replace(/[^a-z]+/g, '-'), into: 'main', title: t!.title, template: on('ghform') ? '<!-- Thanks for helping! -->\n## What changed\n<!-- In a few words -->\n\n## Checked\n- [ ] On a phone\n- [ ] With a slow connection\n' : null, people: ['mira', 'noor', 'lena'], has_ci: true,
          never: [{ path: '.env.local', why: 'has keys, stays here' }],
          text: [{ text: 'A parent was charged twice when their connection dropped during checkout. Fix that.', from: 'your first message' }, ...l.filter((f) => f.why).map((f) => ({ text: `- ${f.path}: ${f.why}`, from: 'what the agent said' })), { text: 'Passed on my computer: pnpm test payments.', from: 'the checks of this task' }] } }
      }
      case 'task.pull': case 'task.push': {
        const g = hub(t!.project), a = r.args; await wait(700)
        if (on('ghtheirs') && (r.cmd === 'task.pull' ? !a.branch.endsWith('-2') : !r.args.after)) return { is: 'theirs', theirs: { head: 'b'.repeat(40), clash: on('ghclash') ? ['payments/retry.ts'] : [], commits: [{ commit: 'b'.repeat(40), by: 'Mira', at: ago(16 * MIN), title: 'Call it orderKey everywhere', files: ['payments/keys.ts'] }] } }
        if (r.cmd === 'task.push') t!.github = { ...t!.github!, pushed: new Date().toISOString(), state: a.seen, head: 'c'.repeat(40) }
        else {
          const p = pull(431, r.args.title, { title: r.args.title, branch: a.branch, state: r.args.draft ? 'draft' : 'open', asked: r.args.reviewers, verdict: r.args.reviewers.length ? 'needed' : 'none', opened: new Date().toISOString(), updated: new Date().toISOString(), lines: { ...t!.lines }, ci: [ci('Types', 'running'), ci('Unit tests', 'waiting')] })
          pages.set(431, page({ text: r.args.text, files: files(t!).filter((f) => !a.leave.includes(f.path)).map(({ diff, ...change }) => ({ change, diff, why: null })) })); g.pulls.unshift(p); tell(g)
          t!.github = { repo: g.repo!, issue: t!.github?.issue ?? null, pull: 431, url: p.url, branch: a.branch, branch_repo: a.branch_repo, head: p.head, pushed: new Date().toISOString(), state: a.seen, theirs: false, merged: false }
        }
        send({ is: 'task', task: structuredClone(t!) }); return { is: 'task', task: structuredClone(t!) }
      }
      case 'github.signin': {
        if (on('ghmissing')) no('github_missing', 'GitHub’s own program isn’t on this computer.')
        signing = [setTimeout(() => send({ is: 'github_signin', code: '3F7A-91CD', url: 'https://github.com/login/device', done: false, problem: null }), 200), ...(on('still') ? [] : [setTimeout(() => { for (const g of hubs.values()) if (g.problem?.kind === 'github_signed_out') g.problem = null; send({ is: 'github_signin', code: null, url: null, done: true, problem: null }) }, 4000)])]
        return { is: 'done' }
      }
      case 'github.signin.stop': signing.forEach(clearTimeout); return { is: 'done' }
      default: return null
    }
  }
  return { answer, fill }
}
