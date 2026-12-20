import type { Body, Change, Event, Id, Problem, Question, Reply, Request, Step, Subagent, SubagentState, Task } from './types'

/// The subagents of the recording. Like demo.ts it's never part of the real app.
/// ?subagents (with ?full) has a task with ten of them, two of which have their own. ?fifty has fifty. ?background: the agent
/// already answered. ?subask: one of them asks. ?nostop: they can't be stopped. ?flood: all of them report all the time, for measuring.

type Needs = {
  on: (k: string) => boolean; long: (s: string) => string; ev: (t: Task, body: Body, helper?: Id | null) => void; set: (t: Task, c: Partial<Task>) => void; pass: (s: number) => void
  send: (...c: Change[]) => void; me: (t: Task, text: string) => void; says: (t: Task, text: string) => void; done: (t: Task, ms: number) => void; id: (p: string) => string; asks: () => Question
}
type Plan = { id: string; title: string; asked: string; role?: string; model?: string; parent?: string; min: number; steps: [Step['kind'], string, string | null][]; end?: 'done' | 'failed' | 'stopped'; said?: string; tokens?: number }
const bad = (text: string): Problem => ({ kind: 'other', text, detail: null })
const TEN: Plan[] = [
  { id: 'month', title: 'Month view', asked: 'Give the month view the colours from calendar/theme.ts. Change only files in calendar/month.', min: 9, steps: [['read', 'calendar/month/MonthGrid.tsx', null], ['read', 'calendar/theme.ts', null], ['edit', 'calendar/month/MonthGrid.tsx', null], ['edit', 'calendar/month/Day.tsx', null], ['command', 'pnpm test calendar/month', 'Run the tests of the month view']], end: 'done', said: 'The month view uses the colours from `theme.ts` now.\n\n- `MonthGrid.tsx` and `Day.tsx` changed\n- The 9 tests of the month view pass', tokens: 41_200 },
  { id: 'week', title: 'Week view', asked: 'Give the week view the colours from theme.ts. Change only files in calendar/week.\n\nThe lessons have a colour per kind. Keep those colours, but make them darker, so that white text on them stays easy to read. Don’t touch how wide the days are.\n\nRun the tests of the week view when you are done, and tell me which colours you chose for the lessons.', min: 8, steps: [['read', 'calendar/week/WeekGrid.tsx', null], ['read', 'calendar/week/Lesson.tsx', null], ['read', 'calendar/theme.ts', null], ['edit', 'calendar/week/WeekGrid.tsx', null], ['edit', 'calendar/week/Hours.tsx', null], ['edit', 'calendar/week/Lesson.tsx', null]], tokens: 38_400 },
  { id: 'print', title: 'Print and small screens', asked: 'Check that the calendar still prints in light colours, and that it works on a phone.', min: 6, steps: [['read', 'calendar/print.css', null], ['command', 'pnpm playwright test --project phone', 'Try it at phone width']], tokens: 22_900 },
  { id: 'other', title: 'Find other places with fixed colours', role: 'Explore', model: 'sonnet-5.5', asked: 'Look through the whole project for colours that are written in the code and not in theme.ts. Give me a list with the file and the line.', min: 7, steps: [['read', '"#[0-9a-f]{6}" in the whole project', null], ['read', 'emails/parent.ts', null]], tokens: 18_300 },
  { id: 'other-mail', title: 'Colours in the emails', parent: 'other', role: 'Explore', model: 'sonnet-5.5', asked: 'List the colours in emails/.', min: 4, steps: [['read', 'emails/parent.ts', null], ['read', 'emails/coach.ts', null]], tokens: 9100 },
  { id: 'other-pdf', title: 'Colours in the invoices', parent: 'other', role: 'Explore', model: 'sonnet-5.5', asked: 'List the colours in the PDF invoices.', min: 4, steps: [['read', 'payments/invoice/pdf.ts', null]], end: 'done', said: 'Two fixed colours, both in `payments/invoice/pdf.ts`.', tokens: 7300 },
  { id: 'contrast', title: 'Check that all text is easy to read', asked: 'Measure the contrast of all text in the dark calendar. Report everything under 4.5.', min: 5, steps: [['read', 'calendar/theme.ts', null], ['command', 'node scripts/contrast.mjs', 'Measure every colour']], tokens: 12_700 },
  { id: 'switch', title: 'Remember the choice', asked: 'Keep the choice between light and dark after a restart.', min: 9, steps: [['read', 'src/app/Settings.tsx', null], ['edit', 'src/app/Settings.tsx', null]], end: 'done', said: 'The choice is kept in the settings of the user, next to the language.', tokens: 15_800 },
  { id: 'shots', title: 'Pictures for the guide', asked: 'Make new pictures of the calendar for the guide.', min: 6, steps: [['command', 'pnpm shots calendar', 'Make the pictures']], end: 'failed', said: 'The browser for the pictures isn’t installed here, so there are no new pictures.', tokens: 4200 },
  { id: 'words', title: 'Words in the settings', asked: 'Suggest the words for the new setting.', min: 8, steps: [['read', 'src/app/Settings.tsx', null]], end: 'done', said: 'I suggest “Look of the calendar”, with “Light”, “Dark” and “Like my computer”.', tokens: 3900 },
]
const AREAS = ['sign-in', 'payments', 'planner', 'emails', 'invoices', 'coaches', 'waitlist', 'export', 'settings', 'search']
const FIFTY = (): Plan[] => Array.from({ length: 50 }, (_, i): Plan => ({
  id: `n${i}`, title: `${['Move', 'Check', 'Test', 'Clean up', 'Translate'][Math.floor(i / 10)]} ${AREAS[i % 10]}`, asked: `Take care of part ${i + 1}: ${AREAS[i % 10]}. Change nothing outside it.`, min: 12 - (i % 9), steps: [['read', `src/${AREAS[i % 10]}/index.ts`, null], ['edit', `src/${AREAS[i % 10]}/part${i}.ts`, null]], tokens: 4000 + i * 731,
  ...(i % 5 === 1 ? { end: 'done' as const, said: `Part ${i + 1} is done and its tests pass.` } : i === 17 || i === 34 ? { end: 'failed' as const, said: 'The tests of this part were already broken before it began.' } : {}),
}))

export function subagentsDemo(n: Needs) {
  const lists = new Map<Id, Map<Id, Subagent>>(), stopped = new Set<Id>()
  const of = (t: Task) => lists.get(t.id) ?? (lists.set(t.id, new Map()), lists.get(t.id)!)
  /// Works the list out from the events, like the engine.
  const heard = (t: Task, e: Event) => {
    const d = e.data as { id?: Id; question?: Id }, all = of(t), k = e.type.startsWith('helper.') ? d.id : e.type === 'question.answered' || e.type === 'question.expired' ? [...all.values()].find((s) => s.asks === d.question)?.id : e.helper
    if (!k) return
    const s: Subagent = { ...(all.get(k) ?? { id: k, title: '', parent: null, role: null, model: null, state: 'working', began: e.at, ended: null, steps: 0, files: 0, tokens: null, step: null, doing: false, asks: null, said: null, can_stop: false, seq: 0 }), seq: e.seq }
    if (e.type === 'helper.started') { const x = e.data; Object.assign(s, { title: x.title || s.title, parent: x.parent ?? s.parent, role: x.role ?? s.role, model: x.model ?? s.model, can_stop: x.stop ?? false, state: 'working' as SubagentState, ended: null }) }
    else if (e.type === 'helper.info') { s.tokens = e.data.tokens ?? s.tokens; s.model = e.data.model ?? s.model }
    else if (e.type === 'helper.done') { Object.assign(s, { state: e.data.end ?? (e.data.ok ? 'done' : 'stopped'), ended: e.at, doing: false, asks: null, said: e.data.why ?? s.said }) }
    else if (e.type === 'step.started') { s.steps++; s.step = { ...e.data.step, diff: null }; s.doing = true }
    else if (e.type === 'step.done') { s.doing = false; if (e.data.step.kind === 'edit') s.files = new Set([...(edited.get(k) ?? edited.set(k, new Set()).get(k)!).add(e.data.step.file ?? '')]).size }
    else if (e.type === 'question.asked') s.asks = e.data.question.id
    else if (e.type === 'question.answered' || e.type === 'question.expired') s.asks = null
    else if (e.type === 'message.agent') s.said = e.data.text.split('\n\n')[0].slice(0, 240)
    if (n.on('oneprovider') || n.on('mixedproviders')) {
      s.agent = k === 'other' ? null : k === 'contrast' ? 'fake' : k === 'week' || n.on('oneprovider') ? 'codex' : 'claude'
    }
    all.set(k, s); n.send({ is: 'subagent', task: t.id, subagent: s })
    const now = [...all.values()].filter((x) => x.state === 'working').length
    if (now !== t.subagents) n.set(t, { subagents: now })
  }
  const edited = new Map<Id, Set<string>>()
  const step = ([kind, title, why]: Plan['steps'][number]): Step => ({ id: n.id('s'), kind, title: n.long(title), why, more: [], file: kind === 'command' ? null : kind === 'edit' || /\.\w+$/.test(title) ? title : null, diff: kind === 'edit' ? `--- a/${title}\n+++ b/${title}\n@@ -1,3 +1,3 @@\n import { theme } from './theme'\n-const back = '#FFFFFF'\n+const back = theme.back\n` : null })
  const start = (t: Task, p: Plan) => n.ev(t, { type: 'helper.started', data: { id: p.id, title: n.long(p.title), parent: p.parent ?? null, asked: p.asked, role: p.role ?? null, model: p.model ?? t.model ?? null, stop: !n.on('nostop') } })
  const end = (t: Task, k: Id, e: 'done' | 'failed' | 'stopped', why: string | null = null) => n.ev(t, { type: 'helper.done', data: { id: k, ok: e === 'done', end: e, why } })
  function fill(make: (title: string) => Task) {
    if (!n.on('subagents') && !n.on('fifty')) return
    const many = n.on('fifty'), t = make(many ? 'Split the app into ten parts' : 'Dark mode for the calendar'), plans = many ? FIFTY() : TEN
    n.me(t, many ? 'Split the app into ten parts. Do as much as you can at the same time.' : 'Give the calendar a dark mode. Use the colours the rest of the app already has.')
    n.says(t, many ? 'The parts don’t share any files, so fifty subagents work on them at the same time.' : 'The colours come first. After that the parts don’t share any files, so **subagents work on them at the same time**.')
    for (const p of plans) { start(t, p); n.pass(2) }
    const last = new Map<Id, Step>(), most = Math.max(...plans.map((p) => p.steps.length))
    for (let i = 0; i < most; i++) for (const p of plans) {
      const s = p.steps[i]; if (!s) continue
      const x = step(s); n.ev(t, { type: 'step.started', data: { step: x } }, p.id); n.pass(2)
      if (p.end || i < p.steps.length - 1) n.ev(t, { type: 'step.done', data: { step: x, ok: !(p.end === 'failed' && i === p.steps.length - 1), ms: 1800, output: s[0] === 'command' ? 'ok' : null, full: null } }, p.id); else last.set(p.id, x)
    }
    for (const p of plans) {
      n.ev(t, { type: 'helper.info', data: { id: p.id, model: null, tokens: p.tokens ?? null, stop: null } })
      if (p.end === 'done' && p.said) n.ev(t, { type: 'message.agent', data: { id: n.id('m'), text: p.said } }, p.id)
      if (p.end) end(t, p.id, p.end, p.end === 'failed' ? p.said ?? null : null)
    }
    if (n.on('background')) { n.says(t, 'The month view is ready. The other parts go on in the background, and I put them together when they are done.'); n.done(t, 190_000); n.set(t, { state: 'working' }) }
    if (n.on('subask')) { const q = n.asks(); n.ev(t, { type: 'question.asked', data: { question: q } }, 'week'); n.set(t, { state: 'question', question: q, asked_by: { helper: 'week', title: n.long('Week view') } }) }
    // Same task after a rewind, with one helper kept and the others gone.
    if (n.on('rewindhelpers')) window.addEventListener('demo-rewind', () => {
      const kept = { ...of(t).get('week')!, title: 'After rewind', seq: 1 }
      lists.set(t.id, new Map([[kept.id, kept]]))
      n.set(t, { chat: n.id('c'), seq: 1, subagents: 1 })
    }, { once: true })
    if (n.on('still')) return
    // They go on working, one after the other, and end at some time.
    let turn = 0
    const go = () => {
      const all = [...of(t).values()].filter((s) => s.state === 'working' && !s.asks && !s.parent), each = n.on('flood') ? all : [all[turn++ % Math.max(1, all.length)]]
      for (const s of each) {
        if (!s || stopped.has(s.id)) continue
        const was = last.get(s.id); if (was) n.ev(t, { type: 'step.done', data: { step: was, ok: true, ms: 900, output: null, full: null } }, s.id)
        if (!n.on('flood') && s.steps > 14) { n.ev(t, { type: 'message.agent', data: { id: n.id('m'), text: 'My part is done, and its tests pass.' } }, s.id); end(t, s.id, 'done'); continue }
        const p = plans.find((x) => x.id === s.id)!, x = step(p.steps[s.steps % p.steps.length]); last.set(s.id, x); n.ev(t, { type: 'step.started', data: { step: x } }, s.id)
        if (s.steps % 3 === 0) n.ev(t, { type: 'helper.info', data: { id: s.id, model: null, tokens: (s.tokens ?? 0) + 2300, stop: null } })
      }
      if (of(t).size && t.subagents) setTimeout(go, n.on('flood') ? 100 : 1600)
    }
    setTimeout(go, 1600)
  }
  function answer(r: Request, t: Task | undefined): Reply | Promise<Reply> | null {
    if (r.cmd === 'subagents.read') {
      if (n.on('subsfail')) throw bad('The list of subagents couldn’t be read.')
      const reply: Reply = { is: 'subagents', subagents: t ? [...of(t).values()] : [] }
      if (n.on('helpercycle')) reply.subagents = reply.subagents.map(s =>
        s.id === 'week' ? { ...s, parent: 'print' } : s.id === 'print' ? { ...s, parent: 'week' } : s)
      if (n.on('latehelpers') && reply.subagents.length > 1) return new Promise(resolve => {
        if (n.on('childfirst') && t) {
          // A live update for a nested helper beats the initial list from disk.
          const child = of(t).get('other-mail')!, parent = of(t).get('other')!
          n.send({ is: 'subagent', task: t.id, subagent: { ...child, seq: t.seq + 1 } },
            { is: 'subagent', task: t.id, subagent: parent },
            { is: 'subagent', task: t.id, subagent: of(t).get('week')! })
        }
        window.addEventListener('demo-release', () => resolve(reply), { once: true })
      })
      return reply
    }
    if (r.cmd === 'subagent.stop') {
      const s = of(t!).get(r.args.helper); if (!s || s.state !== 'working') throw bad('This subagent already ended.')
      const down = (k: Id) => { for (const x of of(t!).values()) if (x.parent === k) down(x.id); if (of(t!).get(k)!.state === 'working') { stopped.add(k); end(t!, k, 'stopped') } }
      setTimeout(() => down(s.id), 250); return { is: 'done' }
    }
    return null
  }
  /// What a window reads of a chat: one subagent, or everything but what they did.
  const part = (l: Event[], helper: Id | null | undefined, main: boolean | undefined) => {
    if (!helper && !main) return l
    const mine = new Set(l.flatMap((e) => (e.type === 'question.asked' && e.helper === helper ? [e.data.question.id] : [])))
    return l.filter((e) => (helper ? e.helper === helper || (e.type.startsWith('helper.') && (e.data as { id: Id }).id === helper) || ((e.type === 'question.answered' || e.type === 'question.expired') && mine.has(e.data.question)) : !e.helper || e.type === 'question.asked'))
  }
  return { heard, fill, answer, part }
}
