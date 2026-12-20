import type { Automation, AutoPlan, AutoRun, AutoState, Change, Id, Reply, Request, Starts, World } from './types'

/// The automations of the recording, with ?autos. They answer like the engine, but nothing starts at its time by itself.

const MIN = 60_000, DAY = 1440 * MIN
/// Looks at every minute. Slow, but there is nothing to get wrong, so it's also a second opinion next to the engine.
function times(s: Starts, from: number, to: number, most = Infinity) {
  if (s.on !== 'time') return []
  const e = s.every, all: string[] = []
  for (let t = Math.floor(from / MIN) * MIN + MIN; t <= to && all.length < most; t += MIN) {
    const d = new Date(t), at = d.getHours() * 60 + d.getMinutes(), day = (d.getDay() + 6) % 7, last = new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate()
    const hit = e.is === 'minutes' ? at % e.minutes === 0 && (!e.weekdays || day < 5) : at === e.at && (e.is === 'day' || (e.is === 'weekdays' && day < 5) || (e.is === 'week' && e.days.includes(day)) || (e.is === 'month' && d.getDate() === Math.min(e.day, last)))
    if (hit) all.push(new Date(t).toISOString())
  }
  return all
}

export function autosDemo({ on, world, long, send }: { on: (k: string) => boolean; world: World; long: (s: string) => string; send: (c: Change) => void }) {
  const past = new Map<Id, AutoRun[]>(), gone = new Map<Id, Automation>()
  let ids = 1, autosMade = 1, looking: (() => void) | null = null
  const no = (text: string) => { throw { kind: 'other', text, detail: null } }
  const tell = (a: Automation) => { a.next = a.on ? times(a.plan.starts, Date.now(), Date.now() + 40 * DAY, 1)[0] ?? null : null; a.runs = (past.get(a.id) ?? []).slice(0, 7).reverse(); send({ is: 'auto', auto: structuredClone(a) }) }
  const make = (plan: AutoPlan, isOn: boolean): Automation => { const a: Automation = { id: 'au' + autosMade++, plan, on: isOn, created: new Date().toISOString(), next: null, running: null, waiting: 0, fails: 0, paused: null, deleted: null, runs: [], github: null }; world.autos.push(a); past.set(a.id, []); return a }
  const run = (a: Automation, state: AutoState, text: string, ago: number, o: Partial<AutoRun> = {}): AutoRun => ({ id: 'r' + String(1e15 - ago).padStart(16, '0') + ids++, auto: a.id, task: null, began: new Date(Date.now() - ago - (o.ms ?? 2000)).toISOString(), ended: new Date(Date.now() - ago).toISOString(), why: a.plan.starts.on === 'time' ? { is: 'time' } : { is: 'hand' }, late: null, state, text, detail: null, lines: { files: 0, added: 0, removed: 0 }, ms: 0, used: null, used_of: null, tokens: 0, skipped: 0, left: [], decided: 0, comments: [], ...o })

  /// Called when the projects and the tasks are there.
  const fill = () => {
    if (!on('autos')) return
    const p = (name: string) => world.projects.find((x) => x.name.startsWith(name))!.id, t = (title: string) => world.tasks.find((x) => x.title.startsWith(title))
    const base: AutoPlan = { name: '', project: p('tidepool'), text: '', agent: 'claude', model: 'opus-5.5', effort: 'high', setting: 'ask_me', starts: { on: 'hand' }, first: null, catch_up: true, limit: { minutes: null, percent: null }, pause_after: null, posts: false }
    const add = (o: Partial<AutoPlan>, isOn: boolean, runs: (a: Automation) => AutoRun[], more: Partial<Automation> = {}) => { const a = Object.assign(make({ ...base, ...o, name: long(o.name!) }, isOn), more); past.set(a.id, runs(a)); a.next = isOn ? times(a.plan.starts, Date.now(), Date.now() + 40 * DAY, 1)[0] ?? null : null; a.runs = past.get(a.id)!.slice(0, 7).reverse(); return a }
    const spent = (ms: number, used: number, files = 0) => ({ ms, used, used_of: '5 hours', tokens: Math.round(ms * 0.9), lines: { files, added: files * 31, removed: files * 12 } })
    add({ name: 'Look for new errors', text: 'Put errors with the same cause together.\n\nRepair each cause in our own code. Leave out errors from browser extensions.', starts: { on: 'time', every: { is: 'minutes', minutes: 60, weekdays: true } }, first: 'node scripts/new-errors.mjs --since $LAST_RUN', model: 'sonnet-5.5' }, true, (a) => [
      run(a, 'failed', 'The command that looks first failed, with code 1', 14 * MIN, { detail: 'GET errors.example.com/api/projects/tidepool/issues\n401 Invalid token. It expired this morning.' }), run(a, 'failed', 'The command that looks first failed, with code 1', 74 * MIN, { detail: '401 Invalid token. It expired this morning.' }), run(a, 'nothing', 'Nothing to do', 134 * MIN), run(a, 'nothing', 'Nothing to do', 194 * MIN),
      run(a, 'done', 'Repaired the empty week in the calendar', 254 * MIN, spent(160_000, 2, 2)), run(a, 'nothing', 'Nothing to do', 314 * MIN), run(a, 'nothing', 'Nothing to do', 374 * MIN), run(a, 'nothing', 'Nothing to do', DAY + 20 * MIN)], { fails: 2 })
    add({ name: 'Update packages', text: 'Update the packages of tidepool.\n\nRead what changed in each one and run the tests. Leave out new major versions and list them.\n\nIf a test fails, put that package back and say why.', starts: { on: 'time', every: { is: 'week', days: [0], at: 420 } } }, true, (a) => [
      run(a, 'done', 'Updated 6 packages, and all tests pass', DAY - 30 * MIN, { ...spent(412_000, 4, 3), task: t('Faster')?.id ?? null, late: { planned: new Date(new Date().setHours(7, 0, 0, 0) - DAY).toISOString(), why: 'Savrion or this computer was off' } }),
      ...[4, 9, 3, 5, 2, 7, 4].map((n, i) => run(a, 'done', `Updated ${n} packages, and all tests pass`, (8 + i * 7) * DAY, spent(300_000 + n * 9000, n > 5 ? 5 : 3, 3)))])
    const w = add({ name: 'Look over every task that is done', text: 'Read the changes of this task as a careful reviewer. Only report what is really wrong, with the file and the line. Change nothing.', agent: 'codex', model: 'gpt-6.2-sol', starts: { on: 'task', merged: false }, setting: 'plan_first' }, true, (a) => [
      run(a, 'done', 'No problems found', 40 * MIN, { ...spent(110_000, 2), why: { is: 'task', task: 'x', title: 'Faster first page', merged: false } }), run(a, 'done', 'One problem: the total is wrong for orders without a price', 95 * MIN, { ...spent(160_000, 2), why: { is: 'task', task: 'x', title: 'Fix double charge on retry', merged: false } }), run(a, 'stopped', 'You stopped it', 3 * DAY, spent(20_000, 0.4))])
    const ask = t('Show canc') ?? world.tasks[0]
    w.running = { ...run(w, 'waiting', 'How should cancelled lessons look?', 0), ended: null, task: ask?.id ?? null, began: new Date(Date.now() - 6 * MIN).toISOString() }
    add({ name: 'Keep the documentation true', project: p('docs-site'), text: 'Compare the documentation with the code as it is now, and correct what is no longer true.', starts: { on: 'files', only: 'docs', quiet: 5 } }, true, (a) => [run(a, 'done', 'Corrected two pages about hosting', 5 * 60 * MIN, { ...spent(230_000, 3, 2), why: { is: 'files', files: ['docs/hosting.md', 'docs/start.md'], count: 2 } })])
    add({ name: 'Find flaky tests', agent: 'codex', model: 'gpt-6.2-sol', text: 'Run the tests ten times and list the ones that don’t always pass.', starts: { on: 'time', every: { is: 'day', at: 120 } }, pause_after: 3, setting: 'on_its_own' }, false, (a) => [run(a, 'done', 'Found 2 in payments', 12 * DAY, { ...spent(700_000, 6), decided: 1, left: ['Sign in to the test server once, with `npm run login`. Without it 3 tests can’t run.'] })])
    // With ?manyautos: a long list, for the pictures of a full screen. Every kind of start, agent, setting and result.
    if (on('manyautos')) {
      const kinds: [Partial<AutoPlan>, boolean, AutoState[]][] = [
        [{ name: 'Repair a check that fails', starts: { on: 'github', event: { is: 'check', branch: null }, anyone: false }, setting: 'automatic' }, true, ['done', 'failed', 'done', 'done']],
        [{ name: 'Look into every new issue', agent: 'codex', model: 'gpt-6.2-sol', starts: { on: 'github', event: { is: 'issue', label: 'bug' }, anyone: false }, setting: 'plan_first' }, true, ['nothing', 'done', 'nothing', 'done', 'done', 'nothing', 'done']],
        [{ name: 'Write down what changed this week', starts: { on: 'time', every: { is: 'week', days: [4], at: 960 } }, setting: 'automatic' }, true, ['done', 'done', 'done', 'done', 'done', 'done', 'done']],
        [{ name: 'Remove code that nobody uses', project: p('docs-site'), starts: { on: 'time', every: { is: 'month', day: 1, at: 540 } }, setting: 'ask_me' }, false, ['done', 'stopped']],
        [{ name: 'Check the links of the documentation', project: p('docs-site'), agent: 'codex', model: 'gpt-6.2-sol', starts: { on: 'files', only: '*.md', quiet: 5 }, setting: 'on_its_own' }, true, ['failed', 'failed', 'failed']],
        [{ name: 'Repair packages with a security problem', starts: { on: 'time', every: { is: 'weekdays', at: 480 } }, setting: 'automatic' }, true, ['nothing', 'nothing', 'nothing', 'done', 'nothing', 'nothing', 'nothing']],
        [{ name: 'Answer reviews on my pull requests', starts: { on: 'github', event: { is: 'talk' }, anyone: false }, setting: 'ask_me' }, true, []],
        [{ name: 'Look over every merged task', agent: 'codex', model: 'gpt-6.2-sol', starts: { on: 'task', merged: true }, setting: 'plan_first' }, true, ['done', 'nothing', 'done']],
        [{ name: 'Tidy the translations', project: p('coach'), starts: { on: 'hand' }, setting: 'automatic' }, false, ['done']],
      ]
      const said: Record<AutoState, string> = { done: 'Repaired it, and the tests pass', nothing: 'Nothing to do', failed: 'The tests didn’t start: npm couldn’t find the package lock', stopped: 'You stopped it', waiting: '', working: '', looking: '', starting: '' }
      for (const [o, isOn, l] of kinds) add({ ...o, text: o.name! }, isOn, (a) => l.map((st, i) => run(a, st, said[st], (i * 9 + 3) * 60 * MIN, st === 'done' ? spent(90_000 + i * 20_000, 1 + (i % 3), 1) : {})), l[0] === 'failed' ? { fails: l.filter((x, i) => x === 'failed' && l.slice(0, i).every((y) => y === 'failed')).length } : {})
      const live = [...world.autos].find((a) => a.plan.name.startsWith('Repair a check'))!
      live.running = { ...run(live, 'working', '', 0), ended: null, began: new Date(Date.now() - 3 * MIN).toISOString() }
    }
    // Only with ?hub: somebody else's screen tests count the five above.
    if (!on('hub')) return
    const REPO = 'tide-labs/tidepool', issue = (n: number, title: string, by: string) => ({ is: 'github' as const, what: 'issue' as const, number: n, title, by, url: `https://github.com/${REPO}/issues/${n}`, tried: false })
    const b = add({ name: 'Repair new bugs', text: 'Find the cause of this issue and repair it, with a test.\n\nWrite a short, friendly answer for the issue, with what you found.', starts: { on: 'github', event: { is: 'issue', label: 'bug' }, anyone: false } }, true, (a) => [
      run(a, 'done', 'The calendar skipped the last week of a month that ends on a Sunday. Repaired, with a test', 38 * MIN, { ...spent(380_000, 4, 2), why: issue(212, 'Last week of November is missing', 'mara-k'), comments: [{ repo: REPO, number: 212, text: 'Thanks for the clear report! The calendar left out the last week when a month ends on a Sunday.\n\nIt’s repaired and has a test now. It comes with the next release.', state: 'draft', url: null, problem: null }] }),
      run(a, 'done', 'The price was rounded twice. Repaired', DAY + 3 * 60 * MIN, { ...spent(260_000, 3, 1), why: issue(209, 'Total is one cent off', 'joris'), comments: [{ repo: REPO, number: 209, text: 'Found it: the price was rounded twice. Repaired.', state: 'posted', url: `https://github.com/${REPO}/issues/209#issuecomment-1`, problem: null }] })],
      { waiting: 3, github: { repo: REPO, every: 120, battery: false, looked: new Date(Date.now() - MIN).toISOString(), problem: null, strangers: 2 } })
    b.running = { ...run(b, 'working', '', 0), ended: null, began: new Date(Date.now() - 4 * MIN).toISOString(), why: issue(215, 'Export stops at 100 lessons', 'mara-k') }
  }

  const awake = { on: false, battery: false, now: false, cannot: false }
  const find = (id: Id | null) => world.autos.find((a) => a.id === id) ?? no('This automation is gone.') as never
  /// Null: this call isn't about automations.
  async function answer(r: Request): Promise<Reply | null> {
    const wait = (ms: number) => new Promise<void>((y) => setTimeout(y, ms))
    switch (r.cmd) {
      case 'auto.set': {
        const { id, plan, on: isOn } = r.args, was = id ? find(id) : null
        const a = was ?? make(plan, isOn); Object.assign(a, { plan, on: isOn, fails: 0, paused: null }); tell(a); return { is: 'auto', auto: structuredClone(a) }
      }
      case 'auto.on': { const a = find(r.args.id); Object.assign(a, { on: r.args.on, paused: null }, r.args.on && { fails: 0 }); tell(a); return { is: 'auto', auto: structuredClone(a) } }
      case 'auto.run': {
        const a = find(r.args.id); if (a.running) no('It already runs. Wait until this run is over, or stop it first.')
        a.running = { ...run(a, a.plan.first ? 'looking' : 'working', '', 0), ended: null, why: { is: 'hand' } }; tell(a)
        setTimeout(() => { if (!a.running) return; past.get(a.id)!.unshift({ ...a.running, state: a.plan.first ? 'nothing' : 'done', text: a.plan.first ? 'Nothing to do' : 'Everything was right already', ended: new Date().toISOString(), ms: a.plan.first ? 0 : 1500 }); a.running = null; a.fails = 0; tell(a) }, 1500)
        return { is: 'auto', auto: structuredClone(a) }
      }
      case 'auto.stop': { const a = find(r.args.id); if (a.running) past.get(a.id)!.unshift({ ...a.running, state: 'stopped', text: 'You stopped it', ended: new Date().toISOString() }); a.running = null; tell(a); return { is: 'done' } }
      case 'auto.copy': { const a = find(r.args.id), b = make({ ...structuredClone(a.plan), name: a.plan.name + ' copy' }, false); tell(b); return { is: 'auto', auto: structuredClone(b) } }
      case 'auto.delete': { const a = find(r.args.id); gone.set(a.id, a); world.autos = world.autos.filter((x) => x !== a); send({ is: 'auto_gone', id: a.id }); return { is: 'done' } }
      case 'auto.bring_back': { const a = gone.get(r.args.id) ?? no('This automation is gone.') as never; world.autos.push(a); tell(a); return { is: 'auto', auto: structuredClone(a) } }
      case 'auto.runs': { const all = world.autos.filter((a) => !r.args.id || a.id === r.args.id).flatMap((a) => past.get(a.id)!).filter((x) => !r.args.before || x.id < r.args.before).sort((a, b) => (b.ended ?? '').localeCompare(a.ended ?? '')); return { is: 'auto_runs', runs: structuredClone(all.slice(0, r.args.limit)), more: all.length > r.args.limit } }
      case 'auto.week': {
        const s = r.args.starts, t = Date.now(), week = s.on === 'task' ? world.tasks.filter((x) => x.project === r.args.project && (s.merged ? x.state === 'merged' : x.state === 'ready')).map((x) => ({ at: x.since, what: x.title })) : s.on === 'github' ? [{ at: new Date(t - 3 * DAY).toISOString(), what: '#209 Total is one cent off' }, { at: new Date(t - 38 * MIN).toISOString(), what: '#212 Last week of November is missing' }] : s.on === 'files' ? [{ at: new Date(t - 2 * DAY).toISOString(), what: 'docs/hosting.md and 1 more' }] : times(s, t - 7 * DAY, t).map((at) => ({ at, what: null }))
        return { is: 'auto_week', next: times(s, t, t + 40 * DAY, 1)[0] ?? null, week, note: s.on === 'files' ? 'Only the last change of each file is known, so it can have been more often.' : null }
      }
      case 'auto.post': case 'auto.post.drop': {
        const a = find(r.args.id), x = past.get(a.id)!.find((x) => x.id === r.args.run) ?? no('This run is gone.') as never, c = x.comments[r.args.at]
        if (r.cmd === 'auto.post') { await wait(200); Object.assign(c, { text: r.args.text, state: 'posted', url: `https://github.com/${c.repo}/issues/${c.number}#issuecomment-2`, problem: null }) } else c.state = r.args.back ? 'draft' : 'dropped'
        tell(a); return { is: 'auto', auto: structuredClone(a) }
      }
      case 'awake.set': Object.assign(awake, r.args, { now: r.args.on }); return { is: 'awake', awake: { ...awake } }
      case 'awake.read': return { is: 'awake', awake: { ...awake } }
      case 'auto.look': {
        let stopped = false; await Promise.race([wait(r.args.command.includes('slow') ? 60_000 : 400), new Promise<void>((y) => { looking = () => { stopped = true; y() } })]); looking = null
        const ok = !stopped && !r.args.command.includes('fail')
        return { is: 'auto_look', ok, output: stopped ? 'You stopped it.' : !ok ? 'Not found: new-errors.mjs' : r.args.command.includes('nothing') ? '' : 'TypeError: week is null, 14 times since 09:00\n  at days (src/calendar/week.ts:31)', ms: 400 }
      }
      case 'auto.look.stop': looking?.(); return { is: 'done' }
    }
    return null
  }
  return { fill, answer }
}
