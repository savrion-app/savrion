// The hard moments: the engine is ended in the middle of the start, two versions start at once, the disk is full, the folder can only
// be read, and on Linux the power goes: what the disk had at that moment is put back, without what the system still held in memory.
import { execFileSync } from 'node:child_process'
import { chmodSync, closeSync, copyFileSync, existsSync, mkdirSync, openSync, readFileSync, rmSync, statSync, truncateSync, writeFileSync, writeSync } from 'node:fs'
import { join } from 'node:path'
import { differ, git, mac, sleep, sum, until, windows } from './lib.mjs'
import { png } from './rich.mjs'
import { user } from './use.mjs'

const MANY = +(process.env.OLD_MANY ?? 22), b64 = (x) => Buffer.from(x).toString('base64')

/// What only the new version can do, for when the user goes back after it: see if it's still there when they come again.
export async function newThings(e, made, top) {
  const got = { told: [] }, step = async (name, f) => { try { await f() } catch (x) { got.told.push(`${name} wasn't made: ${x.message}`) } }
  await step('a chat that begins at another branch', async () => {
    const dir = join(made.at, 'de winkel'); try { git(dir, 'branch', 'zijtak-é') } catch { /* there already */ }
    const { text } = await e.ask('file.keep', { name: 'tak é.png', data: b64(png(3, 200, 3)) })
    const { task } = await e.ask('task.start', { project: made.projects.shop, agent: 'fake', model: null, effort: null, setting: 'on_its_own', works: 'copy', files: [text], account: '', text: 'fix the total', from: { name: 'zijtak-é' } })
    await e.state(task.id, 'ready', 'answered', 'failed'); if (!e.tasks.get(task.id).from) throw new Error('it has no branch of its own')
    got.task = task.id; got.chat = JSON.stringify(await e.chat(task.chat)); got.chatId = task.chat; const m = JSON.parse(got.chat).find((v) => v.type === 'message.user'); got.file = m.data.files[0]; got.hash = sum(readFileSync(got.file))
  })
  // In the user's own folder, and noted for Undo by this version. See `again` in use.mjs.
  await step('a change in the folder itself', async () => {
    const { task } = await e.ask('task.start', { project: made.projects.gitless, agent: 'fake', model: null, effort: null, setting: 'on_its_own', works: 'folder', files: [], account: '', text: 'say: Eerst' }), more = async (text) => { await e.ask('task.send', { task: task.id, text, files: [], when: 'when_done' }); await until(async () => (await e.chat(task.chat)).filter((v) => /^turn\.(done|failed|stopped)$/.test(v.type)).length > 1, 'the end of the change') }
    await e.state(task.id, 'ready', 'answered', 'failed'); await more('append src/later.js'); if (!existsSync(join(task.folder ?? join(made.at, 'zonder git'), 'src/later.js'))) throw new Error('there is no such file'); made.tasks.later = task.id
  })
  await step('a skill from a folder', async () => {
    const dir = join(top, 'a skill/nieuwe-skill'); mkdirSync(dir, { recursive: true }); writeFileSync(join(dir, 'SKILL.md'), '---\nname: nieuwe-skill\ndescription: Added in the new version\n---\n\nWords.\n')
    const { plan } = await e.ask('skills.look', { from: { is: 'folder', path: dir } }); await e.ask('skills.add', { stamp: plan.stamp, skills: ['nieuwe-skill'], agents: ['claude'], project: null }); got.skill = 'nieuwe-skill'
  })
  await step('going on after a restart', async () => { await e.ask('again.set', { on: true }); got.again = true })
  return got
}
export async function stillThere(e, made, got) {
  const lost = []
  if (got.task) {
    const t = e.tasks.get(got.task); if (!t?.from) lost.push('the chat that began at another branch is gone')
    else if (JSON.stringify(await e.chat(got.chatId)) !== got.chat) lost.push('the chat that began at another branch changed')
    if (!existsSync(got.file) || sum(readFileSync(got.file)) !== got.hash) lost.push('the picture of the chat that began at another branch is gone, after the older version was open')
  }
  if (got.skill && !(await e.ask('plugins.read', { project: null })).page.plugs.some((p) => p.name === got.skill)) lost.push('the skill that was added is gone')
  if (got.again && !(await e.ask('again.read')).on) lost.push('“go on after a restart” is off again')
  return lost
}

/// How the data looks when nothing goes wrong, and then after `f` did its thing with the same data.
async function same(c, name, f, first = 'new', more = []) {
  c.took1 = null
  c.back(); await f(); let e
  try { e = await c.settled(await c.engine(first).open(90_000)) } catch (x) { c.fault(`${c.old} ${name}: it doesn't open anymore: ${x.message.slice(0, 600)}`); return false }
  const open = c.tell(name, c.whole, await c.photo(e, c.cut), [...c.START, c.twins, ...more])
  if (c.took1) { const t = e.tasks.get(c.made.tasks['small 0']); if (![...(await e.chat(t.chat)), ...t.queue].some((v) => (v.data?.text ?? v.text) === c.took1)) c.fault(`${c.old} ${name}: it took a message, and that is gone`) }
  await e.kill()
  if (open.length) c.fault(`${c.old} ${name}: ${open.length} kinds of differences`); return !open.length
}
// The first start was putting a cut-off turn right when it ended, and the second goes on with that. What is said about it is a bit other.
const AGAIN = [[/^tasks \/ # \/ problem$/, (d) => d.was === null && d.is?.kind === 'engine_restarted', 'says once more that the engine stopped'], [/^chats \/ # \/ n \/ data \/ ms$/, (d) => d.is > d.was, 'a turn that was cut off ends at the later start']]
/// A start that couldn't write everything: nothing that was there may be another one, but it may say so, and what it did itself may be more or less.
const SAYS = 'this start could not write, or got a message'
const TRIED = [...AGAIN, [/^tasks \/ # \/ state$/, (d) => d.is === 'failed' || d.is === 'answered', SAYS], [/^tasks \/ # \/ (problem|context|seq|now)/, SAYS], [/^tasks \/ # \/ queue/, (d) => d.was === undefined, SAYS], [/^chats /, (d) => d.was === undefined || d.was?.at === 'now', SAYS], [/^(more \/ usage|caps)/, SAYS], [/^outputs /, (d) => d.was === undefined, SAYS],
  // Not good, but nothing is lost, and 0.1.2 has it too: load_tasks in crates/engine/src/engine.rs tries this once.
  [/^(tasks \/ # \/ subagents$|more \/ subagents)/, (d) => ['working', null, true].includes(d.is) || typeof d.is === 'number', 'subagents that were cut off count as working, because the chat could not be written at the first start']]
async function start(c, many = 3) { c.made = await c.make(many); c.cut = Date.now() - 1000; const e = await c.settled(await c.engine('new').open()); c.whole = await c.photo(e, c.cut); c.took = e.took
  // A chat and the branch of it have the same message. The search shows it once, and an index that was made again can choose the other.
  const both = ['ready', 'branch'].map((n) => e.tasks.get(c.made.tasks[n])).flatMap((t) => [t?.id, t?.chat]); c.twins = [/^search \/ .* \/ said \/ n \/ (task|chat)$/, (d) => both.includes(d.was) && both.includes(d.is), 'the same message, in the chat or in the branch of it']; await e.kill() }

async function kills(c) {
  await start(c); const last = Math.max(400, c.took * 1.6), moments = Array.from({ length: MANY }, (_, i) => Math.round(last * (i / (MANY - 1)) ** 1.5)); let good = 0
  for (const [i, ms] of moments.entries()) if (await same(c, `ended after ${ms} ms${i % 5 === 4 ? ', two times' : ''}`, async () => { for (let n = 0; n < (i % 5 === 4 ? 2 : 1); n++) { const e = c.engine('new').run(); await sleep(ms); await e.kill() } }, i % 7 === 6 ? 'old' : 'new', AGAIN)) good++
  c.say(`${c.old} kills: the engine was ended at ${moments.length} moments of its start, from 0 to ${moments.at(-1)} ms (it is there after ${c.took} ms). ${good} times everything was the same after it`)
  // While it works: what was said to the window as kept must be there.
  c.back(); let said = 0, lost = 0
  for (let i = 0; i < 10; i++) { const e = await c.engine('new').open(), t = c.made.tasks['small 0'], text = `kept ${i}`; await e.ask('task.send', { task: t, text, files: [], when: 'when_done' }); said++; await sleep(i * 40); await e.kill(); const f = await c.engine('new').open(), now = f.tasks.get(t), all = await f.chat(now.chat); if (![...all, ...now.queue].some((v) => (v.data?.text ?? v.text) === text)) { lost++; c.fault(`${c.old} kills: a message that was taken is gone: ${text}`) } await f.kill() }
  c.say(`${c.old} kills: ${said - lost} of ${said} messages were still there after the engine was ended up to 360 ms later`)
}

/// The new version is ended at once with a chat that only it knows. Then the user goes back, and comes again.
async function cutnew(c) {
  await start(c); c.back(); let e = await c.engine('new').open(); const got = await newThings(e, c.made, c.top); for (const t of got.told) c.say(t); await e.kill()
  e = await c.settled(await c.engine('old').open()); await sleep(4000); await e.kill(); e = await c.settled(await c.engine('new').open()); const lost = await stillThere(e, c.made, got); await e.kill()
  for (const t of lost) c.fault(`${c.old} cutnew: ${t}`); if (!lost.length) c.say(`${c.old} cutnew: what only the new version knows was still there after a crash, the older version and an update`)
}

async function two(c) {
  await start(c); let good = 0; const won = { old: 0, new: 0 }
  for (let i = 0; i < Math.min(12, MANY); i++) if (await same(c, `two versions at once, ${i + 1}`, async () => {
    const all = i % 2 ? ['new', 'old'] : ['old', 'new'], es = all.map((v) => c.engine(v)); es[0].run(); if (i > 5) await sleep((i - 5) * 25); es[1].run(); await sleep(3500)
    const lives = es.map((e) => e.ended === null); if (lives.filter(Boolean).length !== 1) c.fault(`${c.old} two at once: ${lives.filter(Boolean).length} engines live, ended: ${es.map((e) => e.ended)}`); else { won[all[lives.indexOf(true)]]++; const other = es[lives.indexOf(false)]; if (other.ended !== 0) c.fault(`${c.old} two at once: the other one ended with ${other.ended}`) }
    // The one that lives still answers and takes a message.
    const it = es[lives.indexOf(true)]; if (it) { await it.enter(); await it.ask('rules.read') } for (const e of es) await e.kill()
  })) good++
  c.say(`${c.old} two at once: ${good} of ${Math.min(12, MANY)} times everything was the same after it. The released one was first ${won.old} times, this one ${won.new} times`)
}

/// A file that takes all room but `rest` bytes.
function fill(file, rest) {
  const fd = openSync(file, 'w'), piece = Buffer.alloc(4 << 20, 7); let n = 0
  for (let size = piece.length; size >= 512;) try { n += writeSync(fd, piece, 0, size) } catch (e) { if (!/ENOSPC|EDQUOT|EIO/.test(e.code)) throw e; size >>= 1 }
  closeSync(fd); if (rest) truncateSync(file, Math.max(0, n - rest)); return n
}
async function full(c) {
  await start(c); const filler = join(c.top, '..', 'filler.bin'); let good = 0; const rests = [0, 4096, 65_536, 1 << 20]
  for (const v of ['new', 'old']) for (const rest of v === 'new' ? rests : [0]) if (await same(c, `${v === 'old' ? 'the released version on ' : ''}a full disk with ${rest} bytes left`, async () => {
    const was = c.files(c.data); fill(filler, rest); let e = c.engine(v)
    try {
      await e.open(40_000); let sent; try { await e.ask('task.send', { task: c.made.tasks['small 0'], text: 'say: on a full disk', files: [], when: 'when_done' }); c.took1 = 'say: on a full disk'; sent = 'took a message' } catch (x) { sent = `said: ${x.message.slice(0, 160)}` }
      let rule; try { await e.ask('rules.set', { rules: [] }); rule = 'kept other rules' } catch (x) { rule = `said: ${x.message.slice(0, 160)}` }
      await sleep(1500); c.say(`${c.old} ${v}, ${rest} bytes left: it opened, with ${e.tasks.size} chats; a message: ${sent}; other rules: ${rule}`)
    } catch (x) { c.say(`${c.old} ${v}, ${rest} bytes left: it doesn't open: ${x.message.replace(/\s+/g, ' ').slice(0, 400)}`) }
    await e.kill(); rmSync(filler, { force: true }); const is = c.files(c.data); c.disk(`a full disk with ${rest} bytes`, was, is, c.saved)
    // What was changed on purpose goes back, so that the rest can be compared.
    for (const f of ['rules.json']) copyFileSync(join(c.saved, 'data', f), join(c.data, f))
  }, 'new', TRIED)) good++
  c.say(`${c.old} full: ${good} of ${rests.length + 1} times nothing was gone or other once there was room again`)
}

async function readonly(c) {
  await start(c); let good = 0; const cases = ['.', 'list.jsonl', 'chats', 'files', 'format.json', 'rules.json']
  const me = windows ? execFileSync('whoami', { encoding: 'utf8', windowsHide: true }).trim() : ''
  const lock = (p) => (windows ? execFileSync('icacls', [p, '/deny', `${me}:${statSync(p).isDirectory() ? '(OI)(CI)' : ''}(WD,AD,WEA,WA,DE,DC)`, ...(statSync(p).isDirectory() ? ['/T'] : []), '/C', '/Q'], { stdio: 'ignore', windowsHide: true }) : execFileSync('chmod', ['-R', 'a-w', p]))
  const free = (p) => (windows ? execFileSync('icacls', [p, '/remove:d', me, ...(statSync(p).isDirectory() ? ['/T'] : []), '/C', '/Q'], { stdio: 'ignore', windowsHide: true }) : execFileSync('chmod', ['-R', 'u+w', p]))
  for (const what of cases) if (await same(c, `can only be read: ${what}`, async () => {
    const at = join(c.data, what), was = c.files(c.data); lock(at); const e = c.engine('new')
    try {
      await e.open(40_000); let sent; try { await e.ask('task.send', { task: c.made.tasks['small 0'], text: 'say: read only', files: [], when: 'when_done' }); c.took1 = 'say: read only'; sent = 'took a message' } catch (x) { sent = `said: ${x.message.slice(0, 200)}` } await sleep(1500); c.say(`${c.old} ${what} can only be read: it opened, with ${e.tasks.size} chats; a message: ${sent}`)
    } catch (x) { c.say(`${c.old} ${what} can only be read: it doesn't open: ${x.message.replace(/\s+/g, ' ').slice(0, 400)}`) }
    await e.kill(); free(at); if (!windows) chmodSync(c.data, 0o700); c.disk(`read only: ${what}`, was, c.files(c.data), c.saved)
  }, 'new', TRIED)) good++
  c.say(`${c.old} readonly: ${good} of ${cases.length} times nothing was gone or other once it could be written again`)
}

/// Needs OLD_TOP on a disk of its own in one file (OLD_IMAGE), mounted at OLD_MOUNT. Only on Linux.
async function powercut(c) {
  const image = process.env.OLD_IMAGE, at = process.env.OLD_MOUNT; if (!image || !at) throw new Error('only on a disk of its own, see olddata.sh')
  await start(c, 2); const sudo = (...a) => execFileSync('sudo', a, { stdio: ['ignore', 'pipe', 'pipe'] }); let good = 0, n = 0
  /// The disk as it was at this moment, and nothing of what the system still had to write.
  const cut = async (e) => { process.kill(e.child.pid, 'SIGSTOP'); execFileSync('cp', ['--sparse=always', image, `${image}.cut`]); await e.kill(); for (let n = 0; ; n++) { await sleep(200); try { sudo('umount', at); break } catch (x) { if (n > 20) throw x } } execFileSync('cp', ['--sparse=always', `${image}.cut`, image]); sudo('mount', '-o', 'loop', image, at) }
  const last = Math.max(500, c.took * 1.6)
  for (let i = 0; i < 16; i++) { const ms = Math.round(last * (i / 15) ** 1.5); n++; if (await same(c, `the power went after ${ms} ms`, async () => { execFileSync('sync'); const e = c.engine('new').run(); await sleep(ms); await cut(e) }, 'new', AGAIN)) good++ }
  c.say(`${c.old} powercut: ${good} of ${n} times everything was the same after the power went between 0 and ${Math.round(last)} ms of the start`)
  c.back(); execFileSync('sync'); let kept = 0, turns = 0; const t = c.made.tasks['small 0']
  for (let i = 0; i < 12; i++) {
    const e = await c.engine('new').open(), text = `say: antwoord ${i}`, all = () => e.chat(e.tasks.get(t).chat), at = (l) => l.findIndex((v) => v.type === 'message.user' && v.data.text === text), over = (l) => l.slice(at(l)).some((v) => /^turn\.(done|failed|stopped)$/.test(v.type))
    await e.ask('task.send', { task: t, text, files: [], when: 'when_done' }); await until(async () => at(await all()) >= 0, 'it is in the chat'); if (i % 2) { await until(async () => over(await all()), 'its answer'); turns++ }
    // With the answer: everything the window had shown. Without it: the message.
    const shown = await all(), has = i % 2 ? shown : shown.slice(0, at(shown) + 1); await cut(e)
    const f = await c.engine('new').open(), is = await f.chat(f.tasks.get(t).chat), gone = has.filter((v, n) => JSON.stringify(v) !== JSON.stringify(is[n])); if (!gone.length) kept++; else c.fault(`${c.old} powercut: ${gone.length} of ${has.length} lines of the chat are gone or other: ${text}${i % 2 ? ' and its answer' : ''}: ${gone.map((v) => v.type).join(', ').slice(0, 200)}`); await f.kill()
  }
  c.say(`${c.old} powercut: ${kept} of 12 messages (${turns} with their answer) were on the disk when the power went right after them`)
}
export const parts = { kills, cutnew, two, full, readonly, powercut }; void differ; void mac; void user
