// A rich data folder, made by a released engine with the pretend agent, as somebody has it after weeks of work.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { deflateSync } from 'node:zlib'
import { git, id, root, sleep, until, windows } from './lib.mjs'

const b64 = (x) => Buffer.from(x).toString('base64')
/// A small real picture in one colour.
export function png(r, g, b, size = 24) {
  const table = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0 })
  const crc = (x) => { let c = 0xffffffff; for (const v of x) c = table[(c ^ v) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0 }
  const part = (name, data) => { const body = Buffer.concat([Buffer.from(name), data]), out = Buffer.alloc(body.length + 8); out.writeUInt32BE(data.length, 0); body.copy(out, 4); out.writeUInt32BE(crc(body), body.length + 4); return out }
  const head = Buffer.alloc(13); head.writeUInt32BE(size, 0); head.writeUInt32BE(size, 4); head[8] = 8; head[9] = 2
  const line = Buffer.concat([Buffer.from([0]), ...Array.from({ length: size }, () => Buffer.from([r, g, b]))])
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), part('IHDR', head), part('IDAT', deflateSync(Buffer.concat(Array(size).fill(line)))), part('IEND', Buffer.alloc(0))])
}

export function shop(dir, { withGit = true, more = {} } = {}) {
  // By hand: `cpSync` of Node on Windows spells a folder with accents wrong. And with the line ends that the pretend agent knows.
  for (const f of ['package.json', 'src/cart.js', 'test/cart.test.js']) { mkdirSync(join(dir, f, '..'), { recursive: true }); writeFileSync(join(dir, f), readFileSync(join(root, 'fixtures/shop', f), 'utf8').replaceAll('\r', '')) }
  writeFileSync(join(dir, '.gitattributes'), '* -text\n')
  for (const [name, text] of Object.entries(more)) { mkdirSync(join(dir, name, '..'), { recursive: true }); writeFileSync(join(dir, name), text) }
  if (withGit) { git(dir, 'init', '-q', '-b', 'main'); git(dir, 'config', 'user.name', 'Test'); git(dir, 'config', 'user.email', 'test@example.invalid'); if (windows) git(dir, 'config', 'core.longpaths', 'true'); git(dir, 'add', '-A'); git(dir, 'commit', '-q', '-m', 'The shop') }
  return dir
}

const LONG = 'a folder with a very long name so that the whole path is far too long for many programs', TOMORROW = () => new Date(Date.now() + 26 * 3600_000).toISOString()
export const WORDS = ['kaleidoscope', 'crème brûlée', '日本語']

/// Gives the names of what it made: `made.<what>` is an id. `told`: what couldn't be made, and why. `many`: so many small chats more.
export async function rich(e, top, { many = 12 } = {}) {
  const made = { tasks: {}, projects: {}, autos: {}, rules: {} }, told = [], at = join(top, 'Mijn projécten 🚀 & more')
  const step = async (name, f) => { const t = Date.now(); try { await f() } catch (x) { told.push(`${name}: ${x.message}`) } if (process.env.OLD_TIMES) console.log(`     ${Date.now() - t} ms ${name}`) }
  const keep = (name, bytes) => e.ask('file.keep', { name, data: b64(bytes) }).then((r) => r.text)
  const base = (project, over = {}) => ({ project, agent: 'fake', model: null, effort: null, setting: 'on_its_own', works: 'copy', files: [], account: '', ...over })
  const start = async (name, project, text, over) => { const { task } = await e.ask('task.start', { ...base(project, over), text }); made.tasks[name] = task.id; return task.id }
  const done = (t) => e.state(t, 'ready', 'answered', 'done', 'failed', 'stopped')
  const send = async (task, text, over = {}) => { const n = (await e.chat(e.tasks.get(task).chat)).filter((v) => /^turn\.(done|failed|stopped)$/.test(v.type)).length; await e.ask('task.send', { task, text, files: [], when: 'when_done', ...over }); await until(async () => (await e.chat(e.tasks.get(task).chat)).filter((v) => /^turn\.(done|failed|stopped)$/.test(v.type)).length > n, `an answer to ${text}`); await done(task) }

  // ---------- projects
  const add = async (name, folder) => { const { project } = await e.ask('project.add', { folder }); made.projects[name] = project.id; return project.id }
  const skill = (n, about) => `---\nname: ${n}\ndescription: ${about}\n---\n\n${about}\n`
  const home = join(top, 'home')
  for (const [f, text] of [['.claude/skills/mijn-skill/SKILL.md', skill('mijn-skill', 'Schrijft een korte café-tekst 🎈')], ['.agents/skills/mine/SKILL.md', skill('mine', 'One of my own')], ['.claude/CLAUDE.md', 'Mine.\n']]) { mkdirSync(join(home, f, '..'), { recursive: true }); writeFileSync(join(home, f), text) }
  const shopDir = shop(join(at, 'de winkel'), { more: { '.claude/skills/of-the-project/SKILL.md': skill('of-the-project', 'Comes with the project'), '.mcp.json': JSON.stringify({ mcpServers: { local: { command: 'node', args: ['-e', '0'] } } }), 'naïve café ☕.md': 'één twee drie\n', '.env.example': 'KEY=\n' } })
  const one = await add('shop', shopDir)
  let two, three, four, five
  await step('a project with accents and emoji', async () => { two = await add('emoji', shop(join(at, 'Ünïcødé 日本語 🎉'), { more: { 'src/mañana 🌞.js': 'export const x = 1\n' } })) })
  await step('a project without Git', async () => { three = await add('gitless', shop(join(at, 'zonder git'), { withGit: false })) })
  await step('a project with a very long path', async () => { four = await add('long', shop(join(at, LONG, 'and another one'), { more: { [`src/${LONG}/${'deep '.repeat(12).trim()}/file with a long name.txt`]: 'far away\n' } })) })
  await step('a project that was taken out', async () => { five = await add('removed', shop(join(at, 'taken out'))); const t = await start('of a removed project', five, 'say: This project goes away'); await done(t) })

  // ---------- the settings that the engine keeps
  await step('rules', () => e.ask('rules.set', { rules: [{ id: id(), text: 'Antwoord in het Nederlands, met “aanhalingstekens” en é.\nOok op regel twee.', on: true, projects: [] }, { id: id(), text: 'Only here', on: false, projects: [one] }] }))
  await step('stay awake', () => e.ask('awake.set', { on: true, battery: true }))
  await step('questions wait when nobody is there', () => e.ask('away.set', { waits: true }))
  await step('a limit', () => e.ask('cap.set', { cap: { id: '', agent: 'fake', unit: 'tokens', per: 'week', limit: null, amount: 987654321, used: null, more: 0 } }))
  await step('a key instead of the plan', () => e.ask('agent.key', { agent: 'claude', used: true }))
  await step('an agent of my own', () => e.ask('agent.add', { name: 'Mijn agent é', command: `"${process.execPath}" --version` }))
  await step('an agent switched off', async () => { const a = (await e.ask('agents.check')).agents ?? e.world.agents, own = a.find((x) => String(x.kind).startsWith('acp:')); await e.ask('agent.switch', { agent: own.kind, on: false }) })
  await step('checks of a project', () => e.ask('project.checks.set', { project: one, checks: { checks: [{ kind: 'test', command: `node -e "for(let i=0;i<6000;i++)console.log('line',i,'kaleidoscope')"` }, { kind: 'lint', command: 'echo é' }], seconds: 90 } }))
  await step('steps for a new copy', () => e.ask('project.setup.set', { project: one, setup: { files: [], steps: ['echo ready'] } }))
  await step('an account beside the usual one', () => e.ask('account.add', { agent: 'claude', name: 'Werk é', folder: null, same: false }))
  await step('a tool server that was added here', async () => { const { plan } = await e.ask('plugins.look', { text: 'npx -y a-tool-that-is-not-there', name: 'mijn-server' }); await e.ask('plugins.add', { text: 'npx -y a-tool-that-is-not-there', name: 'mijn-server', runs: plan.runs, agents: ['claude', 'codex'], write: false, project: null }) })
  await step('a skill switched off', async () => { const { page } = await e.ask('plugins.read', { project: one }); const p = page.plugs.find((x) => x.kind === 'skill' && x.name === 'mijn-skill'); if (!p) throw new Error('it isn\'t in the list: ' + page.plugs.map((x) => x.name).join()); await e.ask('plugins.switch', { id: p.id, project: null, on: false }); made.skill = p.id })
  await step('a yes to what a project brought', async () => { const { brought } = await e.ask('brought.read', { project: one }); if (!brought.items.length) throw new Error('nothing was brought'); await e.ask('brought.answer', { project: one, stamp: brought.stamp, yes: brought.items.filter((_, i) => i % 2 === 0).map((i) => i.id), no: brought.items.filter((_, i) => i % 2).map((i) => i.id) }) })

  // ---------- chats
  const photo1 = await keep('foto é 🎨.png', png(200, 30, 90)), text1 = await keep('aantekeningen ü.txt', 'Zeer belangrijk: crème brûlée\r\n'), big = await keep('large.bin', Buffer.alloc(900_000, 'savrion'))
  await step('a copy that is ready', async () => { const t = await start('ready', one, 'fix the total kaleidoscope', { files: [photo1, text1] }); await done(t); await send(t, 'append src/cart.js'); await e.ask('task.set', { task: t, title: 'Klaar: crème brûlée 🍮 “total”', setting: null, model: null, effort: null }) })
  await step('own checks with long output', async () => { const t = made.tasks.ready; await e.ask('task.checks.run', { task: t }); await until(async () => (await e.chat(e.tasks.get(t).chat)).filter((v) => v.type === 'check.done').length >= 2, 'the checks') })
  await step('a copy that is merged', async () => { const t = await start('merged', one, 'question: keep the cart'); const q = (await e.state(t, 'question')).question; await e.ask('task.answer', { task: t, question: q.id, given: q.parts.map(() => ({ answers: ['1'], text: null })) }); await e.state(t, 'ready'); const { state } = await e.ask('task.files', { task: t }); await e.ask('task.merge', { task: t, seen: state, message: 'Winkelwagen é' }); await e.ask('task.merge.now', { task: t }); await e.state(t, 'merged') })
  await step('changes in the folder itself', async () => { const t = await start('folder', two, 'fix the total', { works: 'folder' }); await done(t) })
  await step('changes in a folder without Git', async () => { const t = await start('gitless', three, 'fix the total', { works: 'folder' }); await done(t) })
  await step('changes in a folder with a very long path', async () => { const t = await start('long', four, 'fix the total', { works: 'copy' }); await done(t) })
  await step('a chat without a folder', async () => { const t = await start('alone', '', 'say: 日本語 | and a second line | \\u0000 <b>no html</b>', { works: 'alone', files: [big] }); await done(t); await send(t, 'append notities.txt') })
  await step('an Undo that can be taken back', async () => { const t = await start('undone', one, 'fix the total', { works: 'copy' }); await done(t); const { state } = await e.ask('task.files', { task: t }); const s = (await e.chat(e.tasks.get(t).chat)).find((v) => v.type === 'snapshot'); await e.ask('task.undo', { task: t, from: s.data.commit, files: null, look: false }); void state })
  await step('a chat that went back', async () => { const t = await start('went back', one, 'say: First'); await done(t); await send(t, 'append src/cart.js'); await send(t, 'And what more?'); const msg = (await e.chat(e.tasks.get(t).chat)).filter((v) => v.type === 'message.user')[1]; let seen = []; for (let n = 0; n < 3; n++) { const r = await e.ask('task.back', { task: t, message: msg.data.id, files: true, seen, leave: [] }); if (r.is === 'task') break; seen = [...(r.look.undo?.back ?? []), ...(r.look.undo?.part ?? [])] } await until(() => e.tasks.get(t).kept?.length === 1, 'the part that is kept') })
  await step('a branch of a chat', async () => { const { task } = await e.ask('task.branch', { task: made.tasks.ready, upto: null }); made.tasks.branch = task.id; await done(task.id) })
  await step('a chat that moved to another agent', async () => { const t = await start('moved', one, 'say: Eerst hier'); await done(t); await e.ask('task.move', { task: t, agent: 'claude', model: null, handover: 'Ga verder waar ik was, é.' }); await until(() => e.tasks.get(t).agent === 'claude' && !e.tasks.get(t).moving, 'the move'); await done(t) })
  await step('subagents', async () => { const t = await start('subagents', one, 'subagents please'); for (let n = 0; n < 9; n++) { const now = await e.state(t, 'question', 'ready', 'answered'); if (now.state !== 'question') break; const q = now.question; await e.ask('task.answer', { task: t, question: q.id, given: q.parts.map((p) => ({ answers: [(p.answers.find((a) => a.id === 'allow') ?? p.answers[0]).id], text: null })) }); await until(() => e.tasks.get(t).question?.id !== q.id, 'the answer') } })
  await step('a rule for what is allowed', async () => { const t = await start('allowed', one, 'fix the total', { setting: 'ask_me' }); for (let n = 0; n < 12; n++) { const now = await e.state(t, 'question', 'ready', 'answered', 'failed'); if (now.state !== 'question') break; const q = now.question, answers = q.parts[0].answers.map((a) => a.id), pick = answers.find((a) => (n ? /task/ : /project/).test(a) && !/^allow$/.test(a)) ?? answers.find((a) => /always|project|task/i.test(a)) ?? answers.find((a) => /yes|allow/i.test(a)) ?? answers[0]; (made.answers ??= []).push(answers.join('/') + '=' + pick); await e.ask('task.answer', { task: t, question: q.id, given: [{ answers: [pick], text: null }] }); await until(() => e.tasks.get(t).question?.id !== q.id, 'the answer') } if (!(e.world.allowed ?? []).length) throw new Error(`no rule came of it: ${made.answers}`) })
  await step('one that failed', async () => { const t = await start('crashed', one, 'crash now'); await e.state(t, 'failed') })
  await step('one that can\'t', async () => { const t = await start('failed', one, 'fail please'); await e.state(t, 'failed') })
  await step('one for later', async () => { const t = await start('later', one, 'say: For later'); await done(t); await e.ask('task.later', { task: t, later: { until: TOMORROW(), limit: null, ci: false } }) })
  await step('one that is pinned', async () => { const t = await start('pinned', two, 'say: On top'); await done(t); await e.ask('task.pin', { task: t, pinned: true }) })
  await step('one in the archive', async () => { const t = await start('archived', two, 'say: Away'); await done(t); await e.ask('task.archive', { task: t, archived: true }) })
  await step('one that is deleted', async () => { const t = await start('deleted', one, 'fix the total', { files: [await keep('weg.png', png(1, 2, 3))] }); await done(t); await e.ask('task.delete', { task: t }) })
  await step('many small chats', async () => { for (let i = 0; i < many; i++) { const t = await start(`small ${i}`, [one, two][i % 2], `say: Kort antwoord ${i} | crème brûlée`); await done(t) } })
  await step('a message that waits for tomorrow', async () => { const t = await start('waits', one, 'say: Eerste antwoord'); await done(t); await e.ask('task.send', { task: t, text: 'say: Dit gaat morgen, met é', files: [await keep('morgen.png', png(9, 99, 9))], when: 'when_done', until: TOMORROW() }) })

  // ---------- automations
  const plan = (over) => ({ name: 'Elke dag é', project: one, text: 'say: automatisch', agent: 'fake', model: null, effort: null, setting: 'on_its_own', starts: { on: 'hand' }, first: null, catch_up: true, limit: { minutes: 30, percent: null }, pause_after: 3, works: 'copy', after_plan: null, posts: false, ...over })
  const auto = async (name, over, on) => { const { auto } = await e.ask('auto.set', { id: null, plan: plan(over), on }); made.autos[name] = auto.id; return auto.id }
  await step('an automation at a time', () => auto('daily', { starts: { on: 'time', every: { is: 'weekdays', at: 9 * 60 } }, first: 'echo look' }, true))
  await step('an automation for files', () => auto('files', { name: 'Bij bestanden 📁', starts: { on: 'files', only: 'docs', quiet: 30 } }, true))
  await step('an automation that ran', async () => { const a = await auto('ran', { name: 'Met de hand' }, true); await e.ask('auto.run', { id: a }); await until(async () => (await e.ask('auto.runs', { id: a, before: null, limit: 9 })).runs.some((r) => r.ended), 'its run') })
  await step('an automation that is off', () => auto('off', { name: 'Uit' }, false))
  await step('an automation that is deleted', async () => { const a = await auto('deleted', { name: 'Weg' }, false); await e.ask('auto.delete', { id: a }) })

  await step('taking a project out', async () => { if (five) await e.ask('project.remove', { project: five }) })

  // ---------- what still goes on when it ends
  await step('one that asks', async () => { const t = await start('asks', two, 'question: keep the cart', { works: 'copy', files: [await keep('vraag.png', png(77, 7, 177))] }); await e.state(t, 'question') })
  await step('a plan that waits for a yes', async () => { const t = await start('plan', one, 'make a plan', { setting: 'plan_first', after_plan: 'automatic' }); await e.state(t, 'question') })
  await step('one that is stopped', async () => { const t = await start('stopped', one, 'fix the total'); await sleep(60); await e.ask('task.stop', { task: t }); await done(t) })
  // Last: these are bound to the rules, plugins and accounts of this moment.
  await step('a first message that is planned', async () => { const { task } = await e.ask('task.schedule', { ...base(one), files: [], text: 'say: Gepland 🗓', at: Date.now() + 27 * 3600_000 }); made.tasks.planned = task.id })
  await step('a first message that is planned, with a picture', async () => { const { task } = await e.ask('task.schedule', { ...base(one), files: [await keep('plan.png', png(50, 60, 70))], text: 'say: Gepland met plaatje', at: Date.now() + 27 * 3600_000 }); made.tasks['planned picture'] = task.id })
  await sleep(300)
  return { made, told, dirs: { at, shop: shopDir } }
}

/// The last thing: an agent is in the middle of its work, and the engine is gone at once.
export async function cutOff(e, made) {
  const { task } = await e.ask('task.start', { project: made.projects.shop, agent: 'fake', model: null, effort: null, setting: 'on_its_own', works: 'copy', files: [], account: '', text: 'fifty of them' })
  made.tasks['cut off'] = task.id; await until(() => ['working'].includes(e.tasks.get(task.id)?.state), 'it works')
  await e.ask('task.send', { task: task.id, text: 'And this waited in the queue', files: [], when: 'when_done' }); await sleep(250); await e.kill()
}
