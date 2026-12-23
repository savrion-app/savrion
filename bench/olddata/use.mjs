// What a user does with the old things, in whatever version is open: goes on with a chat, takes a change back, sends what waited.
// Each piece says by itself whether it went well: a list of `{ what, ok, why }`.
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { sleep, sum, until } from './lib.mjs'

const ENDS = /^turn\.(done|failed|stopped)$/
const check = (ok, why) => { if (!ok) throw new Error(why) }
export function user(e, made) {
  const all = [], id = (n) => { const t = made.tasks[n]; check(t && e.tasks.get(t), `${n} isn't in the list`); return t }
  const chat = (n) => e.chat(e.tasks.get(id(n)).chat), ends = async (n) => (await chat(n)).filter((v) => ENDS.test(v.type)).length
  const piece = async (what, f) => { const from = Date.now(); try { const why = await f(); all.push({ what, ok: true, why: why ?? '', ms: Date.now() - from }) } catch (x) { all.push({ what, ok: false, why: x.message, ms: Date.now() - from }) } }
  /// Does `f` in this chat and waits for one more end of a turn. What was in the chat is still in front of it.
  const more = async (n, f) => {
    const was = await chat(n), had = was.filter((v) => ENDS.test(v.type)).length; await f(id(n))
    await until(async () => { const t = e.tasks.get(id(n)); if (t.question) await e.ask('task.answer', { task: t.id, question: t.question.id, given: t.question.parts.map((p) => ({ answers: [(p.answers.find((a) => ['allow', 'start'].includes(a.id)) ?? p.answers[0]).id], text: null })) }).catch(() => {}); return (await ends(n)) > had && !['working', 'starting', 'question'].includes(t.state) }, () => `the end of the turn in ${n} (${e.tasks.get(id(n))?.state})`, 60_000)
    const is = await chat(n); check(JSON.stringify(is.slice(0, was.length)) === JSON.stringify(was), `what was in ${n} changed`); return is.slice(was.length)
  }
  const send = (text, over = {}) => (task) => e.ask('task.send', { task, text, files: [], when: 'when_done', ...over })
  const folder = (n) => { const t = e.tasks.get(id(n)); return t.folder ?? join(e.data, 'copies', t.id) }
  const cart = (n) => readFileSync(join(folder(n), 'src/cart.js'), 'utf8')
  return { e, made, all, id, chat, piece, more, send, folder, cart, ends }
}

/// The first time, in the version that opens the old data.
export async function first(u) {
  const { e, made, piece, more, send, id, chat, cart } = u
  const sentWith = async (n, f, bare = false) => { const q = structuredClone(e.tasks.get(id(n)).queue[0]); check(q, 'nothing waits'); const files = q.files.map((f) => sum(readFileSync(f))); const got = await more(n, (task) => f(task, q)), m = got.find((v) => v.type === 'message.user' && v.data.id === q.id); check(m, 'the message didn\'t go'); check(m.data.text === q.text, 'other words'); check(JSON.stringify(m.data.files.map((f) => sum(readFileSync(f)))) === JSON.stringify(files) && (bare || files.length), 'other files') }
  // First, while nothing that it is bound to changed since the older version.
  await piece('sends the planned first message', async () => { let no; await sentWith('planned', async (task, q) => { const yes = () => e.ask('queue.approve', { task, queued: q.id, revision: e.tasks.get(task).queue[0].schedule.revision }); if (q.schedule?.review) await yes().catch(async (x) => { no = x.message; await sleep(300); await yes() }); if (e.tasks.get(task).queue.length) await e.ask('queue.promote', { task, queued: q.id }).catch((x) => { if (e.tasks.get(task).queue.length) throw x }) }, true); check(!no, `only the second Send went. The first said: ${no}`) })
  for (const n of ['ready', 'folder', 'gitless', 'long', 'alone', 'moved', 'branch', 'subagents', 'small 0', 'small 1'].filter((n) => made.tasks[n])) await piece(`goes on with: ${n}`, async () => { const got = await more(n, send('And what more?')); check(got.some((v) => v.type === 'message.agent'), 'no answer'); check(!got.some((v) => v.type === 'turn.failed'), 'it failed: ' + JSON.stringify(got.find((v) => v.type === 'turn.failed')?.data)) })
  await piece('answers the question that was open, or sends it again', async () => { const t = e.tasks.get(id('asks')); await more('asks', async (task) => { if (!t.question) await (t.state === 'failed' || t.state === 'stopped' ? e.ask('task.continue', { task }) : send('Go on')(task)) }); return `it was ${t.state}` })
  await piece('goes on with a plan that waited', async () => { const t = e.tasks.get(id('plan')); await more('plan', async (task) => { if (!t.question) await (t.state === 'failed' || t.state === 'stopped' ? e.ask('task.continue', { task }) : send('Go on')(task)) }); return `it was ${t.state}` })
  for (const n of ['stopped', 'crashed', 'cut off'].filter((n) => made.tasks[n])) await piece(`Try again: ${n}`, async () => { const t = e.tasks.get(id(n)), was = `${t.state}, ${t.queue.length} in the queue`; await more(n, (task) => e.ask('task.continue', { task })); return `it was ${was}` })
  await piece('sends the message that waited for tomorrow, with its picture', () => sentWith('waits', (task, q) => e.ask('queue.hold', { task, queued: q.id, until: null, limit: null })))
  // The released ones refuse this too: with files it has to be sent by hand, from the words and the files that are still there.
  await piece('a planned first message with a picture: both are there, and it says to send it by hand', async () => { const q = e.tasks.get(id('planned picture')).queue[0]; check(q.files.length === 1 && existsSync(q.files[0]), 'its picture is gone'); const no = await e.ask('queue.approve', { task: id('planned picture'), queued: q.id, revision: q.schedule.revision }).then(() => null, (x) => x.message); check(/attach the files again/.test(no ?? ''), `it said: ${no}`); await more('small 1', send(q.text, { files: q.files })) })
  for (const n of ['folder', 'gitless']) await piece(`takes an old change back, and undoes that: ${n}`, async () => {
    const now = cart(n), s = (await chat(n)).find((v) => v.type === 'snapshot'); check(/quantity;/.test(now), 'the change isn\'t there'); await e.ask('task.undo', { task: id(n), from: s.data.commit, files: null, look: false }); check(!/item\.quantity;/.test(cart(n)), 'the change is still there')
    const back = (await chat(n)).findLast((v) => v.type === 'files.undone'); check(back, 'no line in the chat'); await e.ask('task.undo', { task: id(n), from: back.data.commit, files: null, look: false }); check(cart(n) === now, 'the change didn\'t come back')
  })
  await piece('takes an old Undo back', async () => { const back = (await chat('undone')).findLast((v) => v.type === 'files.undone'); check(!/item\.quantity;/.test(cart('undone')), 'the change is there already'); await e.ask('task.undo', { task: id('undone'), from: back.data.commit, files: null, look: false }); check(/item\.quantity;/.test(cart('undone')), 'the change didn\'t come back') })
  await piece('brings back the part of a chat that it went back from', async () => { const t = e.tasks.get(id('went back')), was = await chat('went back'), k = t.kept?.[0], part = readFileSync(join(e.data, 'chats', k.id, 'events.jsonl'), 'utf8').trim().split('\n').map((l) => JSON.parse(l)); await e.ask('task.back.undo', { task: t.id, kept: k.id }); await until(async () => (await chat('went back')).filter((v) => v.type === 'message.user').length === part.filter((v) => v.type === 'message.user').length, 'all of its messages'); return `${was.length} lines became ${(await chat('went back')).length}` })
  await piece('brings back the deleted chat, with its picture', async () => { await e.ask('task.bring_back', { task: id('deleted') }); await until(() => !e.tasks.get(id('deleted')).deleted, 'it is back'); const m = (await chat('deleted')).find((v) => v.type === 'message.user'); check(m.data.files.length === 1 && existsSync(m.data.files[0]), 'its picture is gone'); await more('deleted', send('And what more?')) })
  await piece('merges an old copy', async () => { const { state } = await e.ask('task.files', { task: id('subagents') }), { files } = await e.ask('task.files', { task: id('subagents') }); await e.ask('task.merge', { task: id('subagents'), seen: state, message: null }); await e.ask('task.merge.now', { task: id('subagents') }); await e.state(id('subagents'), 'merged'); return `${files.length} files` })
  await piece('an old rule still lets a command go', async () => { const got = await more('allowed', send('run: npm test')); check(got.some((v) => v.type === 'step.allowed'), 'it asked') })
  await piece('runs an old automation', async () => { const a = made.autos.ran, had = (await e.ask('auto.runs', { id: a, before: null, limit: 50 })).runs.length; await e.ask('auto.run', { id: a }); await until(async () => { const { runs } = await e.ask('auto.runs', { id: a, before: null, limit: 50 }); return runs.length > had && runs[0].ended }, 'its run') })
  await piece('brings back a deleted automation', () => e.ask('auto.bring_back', { id: made.autos.deleted }).then(() => {}))
  await piece('adds the folder of a removed project again, with its chats', async () => { await e.ask('project.add', { folder: join(made.at, 'taken out') }); await until(() => e.tasks.get(made.tasks['of a removed project']), 'its chat'); await more('of a removed project', send('And what more?')) })
  await piece('takes one out of the archive', () => e.ask('task.archive', { task: id('archived'), archived: false }).then(() => {}))
  return u.all
}

/// Later, back in the old version or once more in the new one.
export async function again(u) {
  const { e, made, piece, more, send, id, chat, cart } = u
  for (const n of ['ready', 'folder', 'gitless', 'long', 'alone', 'moved', 'asks', 'plan', 'stopped', 'cut off', 'waits', 'planned', 'went back', 'deleted', 'of a removed project', 'small 2'].filter((n) => made.tasks[n])) await piece(`goes on with: ${n}`, async () => { const got = await more(n, send('And what more?')); check(got.some((v) => v.type === 'message.agent'), 'no answer') })
  for (const n of ['folder', 'gitless', 'undone']) await piece(`takes a change back, and undoes that: ${n}`, async () => {
    const now = cart(n), s = (await chat(n)).find((v) => v.type === 'snapshot'); check(/item\.quantity;/.test(now), 'the change isn\'t there'); await e.ask('task.undo', { task: id(n), from: s.data.commit, files: null, look: false }); check(!/item\.quantity;/.test(cart(n)), 'the change is still there')
    const back = (await chat(n)).findLast((v) => v.type === 'files.undone'); await e.ask('task.undo', { task: id(n), from: back.data.commit, files: null, look: false }); check(cart(n) === now, 'the change didn\'t come back')
  })
  if (made.tasks.later) await piece('undoes a change that the newest version made, and undoes that', async () => {
    const at = join(made.at, 'zonder git', 'src/later.js'), now = readFileSync(at, 'utf8'), s = (await chat('later')).find((v) => v.type === 'snapshot'); await e.ask('task.undo', { task: id('later'), from: s.data.commit, files: null, look: false }); check(!existsSync(at), 'the new file is still there')
    const back = (await chat('later')).findLast((v) => v.type === 'files.undone'); await e.ask('task.undo', { task: id('later'), from: back.data.commit, files: null, look: false }); check(existsSync(at) && readFileSync(at, 'utf8') === now, 'the file didn\'t come back'); return `${now.length} letters`
  })
  await piece('an old rule still lets a command go', async () => { const got = await more('allowed', send('run: npm test')); check(got.some((v) => v.type === 'step.allowed'), 'it asked') })
  await piece('runs an automation', async () => { const a = made.autos.ran, had = (await e.ask('auto.runs', { id: a, before: null, limit: 50 })).runs.length; await e.ask('auto.run', { id: a }); await until(async () => { const { runs } = await e.ask('auto.runs', { id: a, before: null, limit: 50 }); return runs.length > had && runs[0].ended }, 'its run') })
  return u.all
}
