import type { Body, Change, ProjectSetup, Question, Reply, Request, SetupAsk, SetupEnd, SetupList, SetupNow, SetupWhat, Task } from './types'

type Tools = { on: (k: string) => boolean; id: (p: string) => string; wait: (ms: number) => Promise<void>; no: (kind: 'other', text: string) => never; set: (t: Task, c: Partial<Task>) => void; ev: (t: Task, b: Body) => void; send: (...c: Change[]) => void; outputs: Map<string, string> }
/// Getting new tasks ready, for the demo. ?ready: you said yes before. ?getready: the first task asks. ?badready: a step fails.
/// ?slowready: a step goes on until you stop it. ?newscript: a script changed since you said yes. ?theirs: code of somebody else.
export function setupDemo({ on, id, wait, no, set, ev, send, outputs }: Tools) {
  const long = on('long') ? ' --workspace=packages/donaudampfschifffahrtsgesellschaftskapitaensmuetzenabzeichen' : ''
  const script = { path: 'scripts/setup.sh', text: '#!/bin/sh\nset -e\npnpm db migrate --env test\nnode scripts/make-types.js\n' }
  const deep = on('long') ? 'packages/a-very-long-package-name-that-never-ends/source/' : 'packages/api/'
  const asks = on('newscript') || on('theirs') || on('getready')
  const all: SetupList = { files: ['.env', deep + '.env.local'], steps: ['npm ci' + long, 'cargo fetch'] }
  const s: ProjectSetup = {
    saved: on('ready') || on('badready') || on('slowready') || on('newscript') ? { files: all.files, steps: on('newscript') ? ['npm ci' + long, 'sh scripts/setup.sh'] : all.steps } : null,
    found: [{ command: 'npm ci' + long, what: 'packages', from: 'package-lock.json', suggest: true }, { command: 'cargo fetch', what: 'packages', from: 'Cargo.lock', suggest: true }, { command: 'sh scripts/setup.sh', what: 'own', from: 'scripts/setup.sh', suggest: false, script }, { command: 'uv sync', what: 'packages', from: 'tools/uv.lock', suggest: false, missing: 'uv' }],
    files: [{ path: '.env', keys: true, values: 7, suggest: true, size: 412 }, { path: deep + '.env.local', keys: true, values: 1, suggest: true, size: 60 }, { path: 'debug.log', keys: false, values: null, suggest: false, size: 48_211 }, { path: '.idea/workspace.xml', keys: false, values: null, suggest: false, size: 9102 }],
    changed: on('newscript') ? [{ command: 'sh scripts/setup.sh', scripts: [script] }] : [],
  }
  if (on('empty') || on('nosetup')) { s.found = []; s.files = [] }
  const stops = new Set<string>(), answers = new Map<string, (a: string) => void>()
  const part = (t: Task, c: Partial<SetupNow>) => set(t, { setup: { ...t.setup!, ...c } })
  const step = async (t: Task, what: SetupWhat, title: string, ms: number, end: SetupEnd, note: string | null, output: string | null) => {
    const st = { id: id('su'), kind: 'command' as const, title, why: null, file: null, diff: null, more: [] }, began = Date.now()
    ev(t, { type: 'setup.started', data: { step: st, what } })
    for (const l of output?.split(/(?<=\n)/) ?? []) { send({ is: 'delta', task: t.id, chat: t.chat, id: st.id, kind: 'output', add: l }); await wait(60) }
    const slow = on('slowready') && what === 'packages'
    for (let w = 0; (slow || w < ms) && !stops.has(t.id) && !stops.has(st.id); w += 100) await wait(100)
    const how = stops.delete(st.id) || stops.has(t.id) ? 'stopped' : end, more = how === 'failed'
    if (more) outputs.set(st.id, 'npm verbose cli node npm-cli.js ci\n' + output)
    ev(t, { type: 'setup.done', data: { step: st, what, end: how, ms: Date.now() - began, note, output, full: more ? st.id : null, code: how === 'done' ? 0 : how === 'failed' ? 1 : null } })
    if (how === 'done') part(t, { done: [...t.setup!.done, ...title.split(', ')] })
  }
  let tries = 0
  const go = async (t: Task, list: SetupList) => {
    stops.delete(t.id); part(t, { running: true, waits: false, list, ask: null }); const left = (x: string) => !t.setup!.done.includes(x), files = list.files.filter(left)
    if (files.length) await step(t, 'files', files.join(', '), 200, 'done', null, null)
    for (const c of list.steps.filter(left)) {
      if (stops.has(t.id)) break
      const own = !s.found.some((f) => f.command === c && f.what === 'packages'), bad = on('badready') && c.startsWith('npm') && !tries++
      await step(t, own ? 'own' : 'packages', c, 1600, bad ? 'failed' : 'done', own || bad ? null : c.startsWith('cargo') ? '48 crates' : '1,284 packages',
        bad ? 'npm error code ENOTFOUND\nnpm error network request to https://registry.npmjs.org/react failed\nnpm error network This is a problem related to network connectivity.\n' : c.startsWith('npm') ? 'added 1284 packages in 14s\n\n211 packages are looking for funding\n' : `> ${c}\n`)
    }
    part(t, { running: false, over: true })
  }
  return {
    /// Everything before the agent starts. `play` is the agent itself.
    async begins(t: Task, text: string, files: string[], play: () => void) {
      if (!(asks || s.saved) || (s.saved && !s.saved.files.length && !s.saved.steps.length) || t.works !== 'copy') return play()
      set(t, { queue: [{ id: id('u'), text, files, when: 'after_step' }], setup: { running: true, waits: false, over: false, done: [], list: { files: [], steps: [] }, told: false, ask: null } })
      const code = { id: id('su'), kind: 'command' as const, title: 'main', why: null, file: null, diff: null, more: [] }
      ev(t, { type: 'setup.started', data: { step: code, what: 'code' } }); await wait(500); ev(t, { type: 'setup.done', data: { step: code, what: 'code', end: 'done', ms: 2100, note: null, output: null, full: null, code: null } })
      let list = s.saved ?? all
      if (!s.saved || s.changed.length) {
        const q: Question = { id: id('q'), kind: 'choice', asked: new Date().toISOString(), step: null, steps: [], parts: [{ title: 'May Savrion get this copy ready to run?', line: 'It runs npm ci, then cargo fetch.', many: false, free: false, answers: ['run', 'once', 'skip', 'never'].map((x) => ({ id: x, label: x, line: null, main: false, preview: null, picture: null })) }] }
        const ask: SetupAsk = { question: q.id, list, changed: s.changed, pull: on('theirs') ? 218 : null }
        ev(t, { type: 'question.asked', data: { question: q } }); set(t, { state: 'question', question: q, setup: { ...t.setup!, running: false, ask } })
        const a = await new Promise<string>((r) => answers.set(t.id, r)); answers.delete(t.id)
        if (a === 'run' || a === 'saved') { if (a === 'run') s.saved = list; list = s.saved ?? list; s.changed = [] }
        if (a === 'never') s.saved = { files: [], steps: [] }
        ev(t, { type: 'question.answered', data: { question: q.id, given: [{ answers: [a], text: null }], by: 'you' } }); set(t, { state: 'starting', question: null, setup: { ...t.setup!, ask: null } })
        if (a === 'skip' || a === 'never') { part(t, { over: true }); set(t, { queue: [] }); return play() }
      }
      await go(t, list); set(t, { queue: [] }); play()
    },
    answer(r: Request, t: Task | undefined): Reply | null {
      switch (r.cmd) {
        case 'project.setup': if (on('refuse')) no('other', 'Savrion can’t read this project now.'); return { is: 'setup', setup: structuredClone(s) }
        case 'project.setup.set': s.saved = r.args.setup; s.changed = []; for (const [k, f] of answers) if (k) f('saved'); return { is: 'setup', setup: structuredClone(s) }
        case 'task.answer': { const f = t && t.setup?.ask?.question === r.args.question ? answers.get(t.id) : undefined; if (!f) return null; f(r.args.given[0].answers[0]); return { is: 'done' } as Reply }
        // As in the engine: also while the agent waits for an answer, its turn isn't over.
        case 'task.setup.run': if (['starting', 'working', 'question'].includes(t!.state)) part(t!, { waits: true }); else void go(t!, t!.setup!.list); return { is: 'task', task: structuredClone(t!) }
        case 'task.setup.stop': if (t!.setup?.waits && !r.args.step) part(t!, { waits: false }); else stops.add(r.args.step ?? t!.id); return { is: 'task', task: structuredClone(t!) }
        default: return null
      }
    },
  }
}
