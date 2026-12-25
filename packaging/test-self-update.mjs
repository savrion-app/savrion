// A whole update of a released Savrion on Mac or Linux, as a user has it. Only on a machine of GitHub, see self-update.yml:
//   node packaging/test-self-update.mjs <app|folder|appimage|deb> <the released file> <the same file of this version>
// It installs the release, makes a chat and a draft with the pretend agent, and gives it a list of versions from a small server on
// this computer, signed with a key that is made here. Then it clicks “Restart now” in the page, and looks whether this version
// stands in its place, came back by itself and still has everything.
// The released program takes another address and key only as its own tests do (SAVRION_UPDATES in update/source.rs): with its own
// data, out of sight, and from 127.0.0.1. For a .deb that isn't enough, because the part that runs as root knows only the key inside
// the installed program. So first root must refuse it. Then root itself puts the key of this test in that one file, in the place of
// the real one, which nobody but root can do.
//   node packaging/test-self-update.mjs <app|folder|appimage|deb> <the released file> <the new file> by-hand
// The user puts the new version in the place of the old one, while the engine of the old one still works: a task waits for an answer
// and an automation is planned. The new window uses that engine as long as it works, then its own takes over, and the automation
// starts at its time.
//   node packaging/test-self-update.mjs app <the released file> <the new file> older-mac
// The new version finds a macOS that is too old for it (SAVRION_MACOS in older_mac.rs). It asks before it touches anything, and the
// released version still opens the data after Quit.
//   node packaging/test-self-update.mjs trust <folder>    makes a key in that folder, and lets this checkout trust only that one, with
//       the same tool as a release. Works before and after the real `release.mjs trust`. With that folder in SAVRION_TEST_KEYS, both files
//       are builds of this checkout after it: the first updates itself to the second, and root needs no other key. See self-update-next.yml.
//   node packaging/test-self-update.mjs number <the released versions>    gives this checkout a higher version than all of them when it hasn't one
import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { appendFileSync, chmodSync, copyFileSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, readlinkSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '..'), mac = process.platform === 'darwin'
const run = (program, ...a) => execFileSync(program, a, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }), numbers = (v) => v.split('.').map(Number)
const newer = (a, b) => { const [x, y] = [numbers(a), numbers(b)], i = x.findIndex((n, i) => n !== y[i]); return i >= 0 && x[i] > y[i] }
const tool = (...a) => execFileSync(process.execPath, [join(root, 'packaging/release.mjs'), ...a], { encoding: 'utf8', env: { ...process.env, SAVRION_KEY_PASSWORD: 'only for this test' } })
/// The key that this checkout trusts and how the names of its lists end. Copies up to 0.2.0 know the first key and read `.txt`.
const SOURCE = join(root, 'apps/desktop/src/update/source.rs'), trusts = () => /"([0-9a-f]{128})"/.exec(readFileSync(SOURCE, 'utf8'))[1], listHere = () => /const LIST: &str = "([.\w]+)";/.exec(readFileSync(SOURCE, 'utf8'))[1]
const FIRST_KEY = /const OLD = '([0-9a-f]{128})'/.exec(readFileSync(join(root, 'packaging/release.mjs'), 'utf8'))[1]
const versionHere = () => /^\[workspace\.package\]\n[^[]*?^version\s*=\s*"(\d+\.\d+\.\d+)"/m.exec(readFileSync(join(root, 'Cargo.toml'), 'utf8').replaceAll('\r', ''))[1]

if (process.argv[2] === 'number') {
  const before = process.argv.slice(3).map((v) => v.replace(/^v/, '')).reduce((a, b) => (newer(b, a) ? b : a)), mine = versionHere()
  if (newer(mine, before)) console.log(`This checkout has version ${mine}, which is newer than ${before}`)
  else {
    const [a, b, c] = numbers(before), next = `${a}.${b}.${c + 1}`, toml = join(root, 'Cargo.toml'), lock = join(root, 'Cargo.lock')
    writeFileSync(toml, readFileSync(toml, 'utf8').replace(`version = "${mine}"`, `version = "${next}"`))
    // Only the packages of this workspace: those have no source.
    writeFileSync(lock, readFileSync(lock, 'utf8').replaceAll('\r', '').split('\n\n').map((p) => (/^source = /m.test(p) ? p : p.replace(`version = "${mine}"`, `version = "${next}"`))).join('\n\n'))
    assert.equal(versionHere(), next); console.log(`Only for this test: version ${next} in the place of ${mine}`)
  }
  process.exit(0)
}

if (process.argv[2] === 'trust') {
  const keys = resolve(process.argv[3]); mkdirSync(keys, { recursive: true }); tool('key', join(keys, 'new.pem'))
  // Back to the first key, so that the real step works here also after it was done.
  writeFileSync(SOURCE, readFileSync(SOURCE, 'utf8').replace(trusts(), FIRST_KEY).replace(`LIST: &str = "${listHere()}"`, 'LIST: &str = ".txt"'))
  const half = readFileSync(join(keys, 'new-public.txt'), 'utf8').trim(); console.log(tool('trust', half).trim())
  assert.equal(trusts(), half); assert.equal(listHere(), '.2.txt'); process.exit(0)
}

const [kind, released, fresh, how] = process.argv.slice(2), KINDS = ['app', 'folder', 'appimage', 'deb']
assert.ok(KINDS.includes(kind) && existsSync(released) && existsSync(fresh), `use: test-self-update.mjs <${KINDS.join('|')}> <released file> <new file>`)
const { hosted, screen } = await import('../ui/test/window/kit.mjs'), { helpers, shop, sleep, str } = await import('../ui/test/e2e/lib.mjs'), { openWebkit } = await import('../ui/test/window/webkit.mjs'), { readPng } = await import('../ui/test/e2e/things.mjs')
assert.ok(hosted, 'This installs programs and opens windows, so it only runs on a machine of GitHub'); assert.equal(kind === 'app', mac, `${kind} isn't for this system`); assert.ok(how !== 'older-mac' || mac)

const VERSION = versionHere(), OUT = process.env.E2E_OUT ?? join(root, 'out'); mkdirSync(OUT, { recursive: true })
const top = mkdtempSync(join(tmpdir(), 'savrion-self-')), data = join(top, 'data'), web = join(top, 'web'), apps = join(top, 'My apps'), said = join(top, 'window.txt')
for (const d of [data, web, apps]) mkdirSync(d, { mode: 0o700 })
// Only on this test branch, `public`: no list of this test and no key of it. The released program asks the real release on GitHub.
const PUBLIC = how === 'public', NEWS = ['A test of the update.', 'Your chats are still there.'], PLATFORM = { app: `macos-${process.arch}`, folder: 'linux-x64', appimage: 'linux-x64-appimage', deb: 'linux-x64-deb' }[kind]
const FILE = { app: `Savrion-macos-${process.arch}.tar.gz`, folder: 'Savrion-linux-x64.tar.gz', appimage: 'Savrion-linux-x64.AppImage', deb: 'Savrion-linux-x64.deb' }[kind]
/// What the user starts, and what is replaced as a whole.
const program = { app: join(apps, 'Savrion.app/Contents/MacOS/savrion'), folder: join(apps, 'Savrion/savrion'), appimage: join(apps, FILE), deb: '/opt/savrion/savrion' }[kind], target = { app: join(apps, 'Savrion.app'), folder: join(apps, 'Savrion'), appimage: program, deb: '/opt/savrion' }[kind]
const sum = (f) => createHash('sha256').update(readFileSync(f)).digest('hex')
const until = async (f, what, ms = 60_000) => { for (const t = Date.now(); ; await sleep(200)) { const v = await f(); if (v) return v; if (Date.now() - t > ms) throw new Error('Waited too long for: ' + what) } }
const say = (line) => { console.log(line); if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `- ${kind}, ${process.arch}: ${line}\n`) }
const step = async (name, f) => { const t = Date.now(); await f(); say(`ok ${name} (${((Date.now() - t) / 1000).toFixed(1)} s)`) }

// ---------- the programs of this test, and nothing else

/// The ids of the windows or engines that use the data of this test. A helper of an update isn't one.
function ids(name) {
  if (mac) {
    const path = join(dirname(program), name).replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), found = spawnSync('pgrep', ['-f', `^${path}( |$)`], { encoding: 'utf8' }); if (found.error) throw found.error
    return found.stdout.split('\n').filter(Boolean).map(Number).filter((pid) => !/ --finish-update/.test(spawnSync('ps', ['-o', 'command=', '-p', String(pid)], { encoding: 'utf8' }).stdout))
  }
  return readdirSync('/proc').filter((p) => /^\d+$/.test(p)).map(Number).filter((pid) => {
    try { return basename(readlinkSync(`/proc/${pid}/exe`)).replace(/ \(deleted\)$/, '') === name && readFileSync(`/proc/${pid}/environ`, 'utf8').split('\0').includes(`SAVRION_DATA=${data}`) && !/\0--(finish-update|install-deb)/.test(readFileSync(`/proc/${pid}/cmdline`, 'utf8')) } catch { return false }
  })
}
let page = null, child = null, first = true
const kill = (pid) => { try { process.kill(pid, 'SIGKILL') } catch { /* gone */ } }
/// The window first, because it starts its engine again.
async function end() {
  page?.close(); page = null; child?.kill('SIGKILL'); child = null
  await until(() => { for (const name of ['savrion', 'savrion-engine']) ids(name).forEach(kill); return !ids('savrion').length && !ids('savrion-engine').length }, 'all of it is gone'); await sleep(1000)
}
let key, server; const more = {}
const env = () => ({ ...process.env, ...more, SAVRION_DATA: data, SAVRION_POS: mac ? '0,40' : '20,20', SAVRION_FAKE_SPEED: '20', ...(!PUBLIC && { SAVRION_UPDATES: `http://127.0.0.1:${server.address().port}/ ${key} 300` }), GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: join(top, 'none') })
async function open() {
  const got = await openWebkit({ program, top, said, env: env(), pids: () => ids('savrion') }); page = got.page; child = got.child
  await page.until(`document.querySelector('textarea')`, 'the start screen', 40_000); await page.until(() => !!window.__TAURI_INTERNALS__?.invoke, 'the way to the window')
  assert.equal(await page.run(() => window.__TAURI_INTERNALS__.invoke('data_folder')), data, 'other data than of this test')
  const t = helpers({ main: page, data, top, outside: () => '' }), { version } = await page.run(() => window.__TAURI_INTERNALS__.invoke('updates', { what: { do: 'state' } }))
  if (first) { first = false; await look(`0 ${version} as it starts`) }
  // Only the page of the old version is put right, or nothing of the update could be tried.
  if (newer(version, '0.1.2')) await t.sized(); else await t.fix()
  return t
}
const look = (name) => { const file = (end) => join(OUT, `${kind} ${process.arch} ${name}${end}`); return (async () => { try { await page?.shot(file('.png')); writeFileSync(file('.txt'), String(await page?.run('document.body.innerText'))) } catch { /* no page */ } try { screen(file('.screen.png')) } catch (e) { console.log(`     ${e.message}`) } })() }

// ---------- the server, with a list and a file for each way that it can go

// The tool names a list as this checkout does. A release has both, so a copy finds it under the name that it reads.
let mode = 'nothing'; const asked = [], LIST = listHere(), LISTS = new RegExp(`^${PLATFORM}(\\.2)?\\.txt$`)
server = createServer((q, a) => { asked.push(`${mode} ${q.url}`); const file = join(web, mode, basename(q.url).replace(LISTS, PLATFORM + LIST)); if (!existsSync(file)) return void a.writeHead(404).end('not found'); const bytes = readFileSync(file); a.writeHead(200, { 'content-length': bytes.length }).end(bytes) })
await new Promise((r) => server.listen(0, '127.0.0.1', r))
const makeKey = (name) => tool('key', join(top, name)).trim().split('\n').at(-1).trim()
/// Signs this file as the one of this version, with the same tool as a release.
function offer(name, file, pem, half) {
  const from = join(top, `from-${name}`); mkdirSync(from); copyFileSync(file, join(from, FILE)); writeFileSync(join(top, 'news.txt'), NEWS.join('\n'))
  tool('sign-all', from, join(top, pem), join(top, 'news.txt'), '--public', half, '--out', join(web, name)); assert.ok(existsSync(join(web, name, PLATFORM + LIST)))
}

const updates = (what) => page.run((what) => window.__TAURI_INTERNALS__.invoke('updates', { what }), what), state = () => updates({ do: 'state' })
const check = async () => { await until(async () => !(await state()).doing, 'it is free'); await updates({ do: 'look' }); await until(async () => !(await state()).doing, 'it looked', 120_000); return state() }
/// What the screen shows in the place of the window: nothing (the desktop is black there), a window, or a window with something in it.
function onScreen({ w, h, at }) {
  let all = 0, light = 0; const colours = new Set()
  for (let y = 90; y < Math.min(h, 600); y += 3) for (let x = 40; x < Math.min(w, 960); x += 3) { const p = at(x, y); all++; if (p[0] + p[1] + p[2] > 120) light++; colours.add(p.map((v) => v >> 2).join()) }
  return light < all / 2 ? 'nothing' : colours.size > 24 ? 'a page' : 'an empty window'
}
/// Looks at the screen again and again until the window has gone and another one has drawn its page. Gives how long there was nothing,
/// and how long until the page. Each is right up to the time between two looks, which is said with it.
function gap() {
  const file = join(top, 'gap.png'), saw = []; let on = true
  const done = (async () => {
    for (const from = Date.now(); on && Date.now() - from < 240_000; await sleep(30)) {
      const before = Date.now(); try { screen(file); saw.push({ from: before, to: Date.now(), is: onScreen(readPng(readFileSync(file))) }) } catch (e) { saw.push({ from: before, to: Date.now(), is: e.message }) }
      const gone = saw.findIndex((x) => x.is === 'nothing'); if (gone >= 0 && saw.slice(gone).some((x) => x.is === 'a page')) break
    }
    const gone = saw.findIndex((x) => x.is === 'nothing'), rest = gone < 0 ? [] : saw.slice(gone), first = rest.find((x) => /window|page/.test(x.is)), page = rest.find((x) => x.is === 'a page'), s = (ms) => (ms / 1000).toFixed(1)
    const each = Math.max(0, ...saw.slice(1).map((x, i) => x.to - saw[i].to))
    if (gone < 0 || !page) return `The time without a window isn't known. Seen: ${[...new Set(saw.map((x) => x.is))].join(', ')}`
    return `No window for about ${s(first.from - rest[0].from)} s, and a page after about ${s(page.from - rest[0].from)} s. At most ${s(each)} s between two looks`
  })()
  return { done, stop: () => { on = false } }
}
/// As a user: the line in the sidebar, and the button in what is new.
async function restart(t) {
  // What just opened takes no press for 0.6 seconds (`late` in ui/src/nav.tsx, from 0.2.0 on).
  if (!(await page.run(`!!document.querySelector('.upd-d')`))) { await t.click('.nav.upd'); await sleep(1000) }
  await t.click('.upd-d .acts .b.pri')
}

async function install(isNew) {
  // What an update from another version left. apt doesn't go back to an older one by itself.
  if (kind === 'deb' && spawnSync('dpkg', ['-s', 'savrion'], { stdio: 'ignore' }).status === 0) run('sudo', 'apt-get', 'purge', '--yes', 'savrion')
  if (kind === 'deb') run('sudo', 'apt-get', 'install', '--yes', '--no-install-recommends', resolve(released))
  else if (kind === 'appimage') { copyFileSync(released, program); chmodSync(program, 0o755) }
  else if (kind === 'folder') run('tar', '-xzf', released, '-C', apps)
  // The script for it, from files that are here already.
  else console.log(execFileSync('sh', [join(root, 'packaging/mac/install.sh')], { encoding: 'utf8', env: { ...process.env, SAVRION_FROM: dirname(resolve(released)), SAVRION_DIR: apps } }))
  assert.ok(!isNew(), 'the release is another version')
}
/// Which engine works on this data: its number, and the version that it wrote next to the data when it began.
const engine = () => { const all = ids('savrion-engine'); assert.equal(all.length, 1, 'one engine works'); return { pid: all[0], by: JSON.parse(readFileSync(join(data, 'format.json'), 'utf8')).by } }

async function byHand() {
  const isNew = () => false, file = join(top, 'clock.txt'), clock = (at) => { writeFileSync(file + '.new', `${at} 60\n`); renameSync(file + '.new', file) }
  // A Monday in the future: how soon an automation starts is held against the real clock.
  clock('2031-12-15T04:00:00Z'); more.SAVRION_FAKE_CLOCK = file; key = makeKey('key.pem')
  await step('the released version is installed', () => install(isNew))
  let t = await open(); const { version: OLD } = await state(), events = (type) => t.events().filter((e) => e.type === type), dir = shop(join(top, 'shop'))
  await step(`the engine of ${OLD} has a task that waits for an answer, and an automation for later`, async () => {
    await t.engine('project.add', { folder: dir }); const project = await t.wait(() => [...t.list().values()].find((x) => x.folder?.endsWith('/shop') && !x.agent)?.id, 'the project')
    const all = { agent: 'fake', model: null, effort: null }
    await t.engine('auto.set', { id: null, on: true, plan: { ...all, name: 'Every morning', project, text: 'fix the total', setting: 'on_its_own', starts: { on: 'time', every: { is: 'weekdays', at: 480 } }, first: null, catch_up: false, limit: { minutes: null, percent: null }, pause_after: null } })
    await t.wait(() => existsSync(join(data, 'auto/list.json')) && readFileSync(join(data, 'auto/list.json'), 'utf8').includes('Every morning'), 'the automation')
    await t.engine('task.start', { ...all, project, text: 'fix the total', files: [], setting: 'ask_me' }); await t.wait(() => events('question.asked').length, 'the question', 60_000)
    assert.equal(events('message.user').length, 1, 'the automation waits for its time')
  })
  const old = engine(), task = events('question.asked')[0].task; assert.equal(old.by, OLD); await look('hand 1 before')
  await step('the window is gone and the new version stands in the place of the old one', async () => {
    page?.close(); page = null; child.kill('SIGKILL'); child = null; await until(() => { ids('savrion').forEach(kill); return !ids('savrion').length }, 'the window is gone')
    if (kind === 'deb') run('sudo', 'apt-get', 'install', '--yes', '--no-install-recommends', resolve(fresh)); else { rmSync(target, { recursive: true }); if (kind === 'appimage') { copyFileSync(fresh, target); chmodSync(target, 0o755) } else run('tar', '-xzf', fresh, '-C', apps) }
    assert.deepEqual(engine(), old, 'the old engine works on')
  })
  t = await open(); const VERSIONS = [OLD, VERSION]
  await step(`the window of ${VERSION} works with the engine of ${OLD}, as long as that works`, async () => {
    assert.equal((await state()).version, VERSION); await t.click(`.nav.task[data-key=${str(task)}]`, '', 30_000); await page.until(`!!document.querySelector('section.card .acts button')`, 'the question', 30_000)
    // The pages that ask for what the old engine doesn't know, or doesn't say.
    for (const name of ['Plugins', 'Automations', 'Overview']) { await t.click('.nav', name); await sleep(1500); await look(`hand 2 ${name}`) }
    await t.click('.nav', 'Settings'); for (const [name, where] of [['Agents', '.side-l .nav'], ['Other computers', '[data-into]'], ['Privacy', '.side-l .nav']]) { await t.click(where, name); await sleep(1500); await look(`hand 2 ${name}`) }
    // Back is Overview, and there the sidebar folds the tasks of a project away.
    await t.key('Escape'); await t.click('.nav', 'New task'); assert.deepEqual(await page.wrong(), [], 'errors in the page')
    // It is asked again every minute, and says no.
    await sleep(70_000); assert.deepEqual(engine(), old, 'it is left alone while a task waits for an answer')
  })
  await step('once that is done, the engine of the new version takes over', async () => {
    await t.click(`.nav.task[data-key=${str(task)}]`, '', 30_000)
    for (const from = Date.now(); !events('turn.done').length; await sleep(300)) { if (Date.now() - from > 90_000) throw new Error('the task never ends'); if (await page.run(`!!document.querySelector('section.card .acts button')`)) { await sleep(800); await t.click('section.card .acts button', 'Decline', 5000).catch(() => {}) } }
    await until(() => { const all = ids('savrion-engine'); return all.length === 1 && all[0] !== old.pid && engine().by === VERSION }, 'another engine', 100_000); say(`The engine of ${VERSIONS.join(' made room for the one of ')}`)
    await page.until(`document.querySelector('.chat')?.innerText.includes('fix the total')`, 'the chat', 30_000); await look('hand 3 the new engine')
  })
  await step('the chat goes on, and the automation starts at its time', async () => {
    const n = events('turn.done').length; await t.say('fix the total'); await t.wait(async () => { if (await page.run(`!!document.querySelector('section.card .acts button')`)) { await sleep(800); await t.click('section.card .acts button', 'Decline', 5000).catch(() => {}) } return events('turn.done').length > n }, 'an answer', 90_000)
    const sent = events('message.user').length; clock('2031-12-15T07:00:01Z'); await t.wait(() => events('message.user').length > sent, 'the automation started a task', 60_000)
    const its = events('message.user').find((e) => e.task !== task); assert.equal(its?.data.text, 'fix the total'); await t.wait(() => events('turn.done').some((e) => e.task === its.task), 'its task is done', 60_000)
    await sleep(2000); assert.equal(events('message.user').filter((e) => e.task !== task).length, 1, 'once'); assert.deepEqual(await page.wrong(), [], 'errors in the page'); await look('hand 4 the automation')
  })
  await end(); say(`Installing ${VERSION} by hand over ${OLD}, whose engine still worked, went well`)
}

/// Settings, General: the button that a user presses. Savrion may have looked by itself already. Then it has the new version, or a time.
async function checkNow(t) {
  await until(async () => !(await state()).doing, 'it is free', 180_000); await t.click('.nav', 'Settings'); await t.click('.side-l .nav', 'General'); await page.until(`document.querySelector('.set-version')`, 'Settings, General')
  const by = !(await state()).ready; if (by) { await t.click('.set-version button', 'Check now'); await sleep(500) }
  const s = await until(async () => { const x = await state(); return !x.doing && x.looked && x }, 'the answer of GitHub', 180_000); await sleep(700)
  return { s, by, words: await page.run(`document.querySelector('.set-version').innerText`) }
}
async function publicly() {
  const unpacked = join(top, 'unpacked'); mkdirSync(unpacked)
  if (kind === 'deb') run('dpkg-deb', '-x', fresh, unpacked); else if (kind !== 'appimage') run('tar', '-xzf', fresh, '-C', unpacked)
  const inside = { app: 'Savrion.app/Contents/MacOS', folder: 'Savrion', deb: 'opt/savrion' }[kind], want = kind === 'appimage' ? sum(fresh) : sum(join(unpacked, inside, 'savrion'))
  const isNew = () => { try { return sum(program) === want && (kind === 'appimage' || ['savrion-engine', 'savrion-dictation'].every((f) => sum(join(dirname(program), f)) === sum(join(unpacked, inside, f)))) } catch { return false } }
  await step('the released version is installed', () => install(isNew))
  let t = await open(), one; const OLD = (await state()).version; assert.equal(OLD, '0.1.2')
  await step(`${OLD} makes a chat that changes a file, and a draft`, async () => {
    assert.equal((await state()).can, true); await t.folder(shop(join(top, 'shop')), 'shop'); await t.say('fix the total'); await t.wait(() => t.events().some((e) => e.type === 'turn.done'), 'the answer', 60_000)
    one = await t.task(); await t.say('An idea that I didn’t send yet', { send: false }); await sleep(1500)
  })
  const chats = () => new Map(readdirSync(join(data, 'chats')).map((c) => [c, readFileSync(join(data, 'chats', c, 'events.jsonl'), 'utf8')])), had = chats()
  await step(`${OLD} finds ${VERSION} on GitHub, signed with the real key`, async () => {
    const { s, by, words } = await checkNow(t); say(`${by ? 'Check now' : 'By itself'}: ${words.replace(/\s+/g, ' ')}`); await look('1 found')
    assert.equal(s.problem, null, str(s)); assert.equal(s.ready?.version, VERSION, str(s)); say(`It says what is new: ${s.ready.news.length} lines, the first is “${s.ready.news[0]}”`); await t.key('Escape')
  })
  await step(`${OLD} becomes ${VERSION} after a click, and opens again by itself`, async () => {
    const was = ids('savrion'), set = mac ? Object.entries(env()).filter(([k]) => /^(SAVRION|GIT)_/.test(k)) : []; assert.equal(was.length, 1); for (const [k, v] of set) run('launchctl', 'setenv', k, v)
    try {
      await restart(t); await until(() => !ids('savrion').includes(was[0]), 'the old window goes', 60_000); const [now] = await until(() => { const n = ids('savrion'); return n.length && n }, 'Savrion opens again by itself', 180_000)
      await until(() => { try { const k = JSON.parse(readFileSync(join(data, 'update/state.json'), 'utf8')); return k.done?.version === VERSION && !k.tried } catch { return false } }, 'the new one says that it came'); await sleep(8000); assert.deepEqual(ids('savrion'), [now], 'it stays open')
    } finally { for (const [k] of set) run('launchctl', 'unsetenv', k) }
    assert.ok(isNew(), 'the programs are the ones of the release'); assert.equal(engine().by, VERSION); await look('2 opened by itself')
    if (kind !== 'deb') assert.deepEqual(readdirSync(apps), [basename(target)], 'nothing is left over')
    if (kind === 'app') run('codesign', '--verify', '--deep', '--strict', target)
    if (kind === 'deb') { assert.equal(run('dpkg-query', '-W', '-f=${Version} ${Status}', 'savrion'), `${VERSION} install ok installed`); assert.equal(run('dpkg', '--verify', 'savrion').trim(), '') }
  })
  await end(); t = await open()
  await step('the chat, its file and the draft are there', async () => {
    const s = await state(); assert.equal(s.version, VERSION); assert.equal(s.problem, null); for (const [c, text] of had) assert.ok(readFileSync(join(data, 'chats', c, 'events.jsonl'), 'utf8').startsWith(text), c)
    await t.click(`.nav.task[data-key=${str(one)}]`, '', 30_000); await page.until(`[...document.querySelectorAll('.chat')].some((e) => e.innerText.includes('fix the total'))`, 'the old chat', 30_000); await page.until(`${t.find('textarea')}?.value === 'An idea that I didn’t send yet'`, 'the draft', 20_000); await look('3 after')
  })
  await end(); rmSync(data, { recursive: true }); mkdirSync(data, { mode: 0o700 }); t = await open()
  await step(`a fresh ${VERSION} finds nothing newer`, async () => {
    const { s, words } = await checkNow(t); say(`Fresh: ${words.replace(/\s+/g, ' ')}`); await look('4 fresh'); assert.equal(s.version, VERSION); assert.equal(s.ready, null); assert.equal(s.problem, null, str(s)); assert.match(words, /No newer version was found at the last check\./)
  })
  await end(); say(`The real update from ${OLD} to ${VERSION} went well`)
}
async function byItself() {
  const other = makeKey('other.pem'), keys = process.env.SAVRION_TEST_KEYS
  if (keys) { copyFileSync(join(keys, 'new.pem'), join(top, 'key.pem')); key = readFileSync(join(keys, 'new-public.txt'), 'utf8').trim(); assert.equal(trusts(), key, 'this checkout trusts another key') } else key = makeKey('key.pem')
  // The programs of this version, unpacked: what must stand in the place of the old ones.
  const unpacked = join(top, 'unpacked'); mkdirSync(unpacked)
  if (kind === 'deb') run('dpkg-deb', '-x', fresh, unpacked); else if (kind !== 'appimage') run('tar', '-xzf', fresh, '-C', unpacked)
  const inside = { app: 'Savrion.app/Contents/MacOS', folder: 'Savrion', deb: 'opt/savrion' }[kind], want = kind === 'appimage' ? sum(fresh) : sum(join(unpacked, inside, 'savrion'))
  const isNew = () => { try { return sum(program) === want && (kind === 'appimage' || ['savrion-engine', 'savrion-dictation'].every((f) => sum(join(dirname(program), f)) === sum(join(unpacked, inside, f)))) } catch { return false } }
  offer('good', fresh, 'key.pem', key); offer('stranger', fresh, 'other.pem', other)
  // Signed well, and changed on the server after that.
  offer('changed', fresh, 'key.pem', key); { const f = join(web, 'changed', FILE), b = readFileSync(f); b[b.length - 9] ^= 1; writeFileSync(f, b) }
  // Signed well, but not whole: an app with a broken signature, or a folder without all of its files.
  if (kind === 'app' || kind === 'folder') {
    const bad = join(top, 'bad'); mkdirSync(bad); run('tar', '-xzf', fresh, '-C', bad)
    if (kind === 'app') appendFileSync(join(bad, 'Savrion.app/Contents/Resources/LICENSE.txt'), 'x'); else rmSync(join(bad, 'Savrion/third-party.txt'))
    run('tar', '-czf', join(top, 'bad.tar.gz'), '-C', bad, basename(target)); offer('bad', join(top, 'bad.tar.gz'), 'key.pem', key)
  }

  await step('the released version is installed', () => install(isNew))
  const before = sum(program)

  let t = await open(), one
  const OLD = (await state()).version; assert.ok(newer(VERSION, OLD), `${VERSION} is newer than ${OLD}`); if (keys) assert.ok(newer(OLD, '0.1.2'), 'only a build of this checkout has that key')
  await step(`${OLD} makes a chat that changes a file, and a draft`, async () => {
    const s = await state(); assert.equal(s.can, true, str(s)); assert.equal(s.admin, kind === 'deb', str(s))
    await t.folder(shop(join(top, 'shop')), 'shop'); await t.say('fix the total'); await t.wait(() => t.events().some((e) => e.type === 'turn.done'), 'the answer', 60_000)
    one = await t.task(); assert.ok(one); await t.say('An idea that I didn’t send yet', { send: false }); await sleep(1500); await look('1 before')
  })
  const chats = () => new Map(readdirSync(join(data, 'chats')).map((c) => [c, readFileSync(join(data, 'chats', c, 'events.jsonl'), 'utf8')])), had = chats(), left = () => readdirSync(join(data, 'update')).sort()

  await step('a list of someone else, and a changed file, are thrown away', async () => {
    for (const m of ['stranger', 'changed']) { mode = m; const s = await check(); assert.match(s.problem ?? '', /wasn’t signed/, m); assert.equal(s.ready, null); assert.deepEqual(left(), ['state.json'], m) }
    assert.equal(sum(program), before)
    const read = PLATFORM + (newer(OLD, '0.1.2') ? LIST : '.txt'); assert.deepEqual([...new Set(asked.map((x) => basename(x)).filter((x) => LISTS.test(x)))], [read], 'the list that it reads'); say(`${OLD} reads ${read}`)
  })
  if (existsSync(join(web, 'bad'))) await step('a new version that isn’t whole changes nothing, and Savrion goes on', async () => {
    mode = 'bad'; const s = await check(); assert.equal(s.ready?.version, VERSION, str(s)); await restart(t)
    const no = await until(async () => { const x = await state(); return !x.doing && x.problem && x }, 'it says that it didn’t go', 120_000); assert.equal(no.kind, 'start', str(no)); assert.equal(sum(program), before); assert.deepEqual(readdirSync(apps), [basename(target)], 'nothing of it is left')
    await look('2 not whole'); await end(); rmSync(join(data, 'update'), { recursive: true }); mode = 'nothing'; t = await open()
  })

  /// Clicks, and waits until another window runs in the place of this one.
  const goes = async (measure = false, from = 'good') => {
    mode = from; const s = await check(); assert.equal(s.ready?.version, VERSION, str(s)); assert.deepEqual(s.ready.news, NEWS)
    const was = ids('savrion'), engines = ids('savrion-engine'); let looks = null; assert.equal(was.length, 1, 'one window')
    // What `open` starts on a Mac can get its surroundings from there too.
    const set = mac ? Object.entries(env()).filter(([k]) => /^(SAVRION|GIT)_/.test(k)) : []; for (const [k, v] of set) run('launchctl', 'setenv', k, v)
    try {
      await t.click('.nav.upd'); await sleep(500); await look('3 what is new'); if (measure) looks = gap(); await t.click('.upd-d .acts .b.pri')
      await until(() => !ids('savrion').includes(was[0]), 'the old window goes', 60_000)
      const [now] = await until(() => { const n = ids('savrion'); return n.length && n }, 'Savrion opens again by itself', 180_000); assert.notEqual(now, was[0])
      // Not a part of the test: a screen that can't be read doesn't make an update wrong.
      if (looks) { setTimeout(looks.stop, 60_000).unref(); say(await looks.done) }
      const kept = () => { try { return JSON.parse(readFileSync(join(data, 'update/state.json'), 'utf8')) } catch { return {} } }
      return { now, engines, kept, wait: (f, what) => until(() => f(kept()), what, 60_000) }
    } finally { looks?.stop(); for (const [k] of set) run('launchctl', 'unsetenv', k) }
  }

  if (kind === 'deb') {
    await step('root refuses a list that isn’t signed with the key inside the installed program', async () => {
      // A build of this checkout has the key of this test inside. So there the window gets another one, and only root refuses.
      const own = key; if (keys) { await end(); mode = 'nothing'; key = other; t = await open() }
      const { kept } = await goes(false, keys ? 'stranger' : 'good'); assert.equal(sum(program), before, 'nothing was installed'); await sleep(8000); assert.equal(kept().tried?.new.version, VERSION, 'it did try'); await end(); mode = 'nothing'; t = await open()
      const s = await state(); assert.equal(s.version, OLD); assert.match(s.problem ?? '', /couldn’t be installed/); assert.deepEqual(readdirSync('/var/cache').filter((f) => f.startsWith('savrion-')), []); await look('2 refused')
      await end(); key = own
    })
    const bytes = readFileSync(program), real = [trusts(), FIRST_KEY].find((k) => bytes.includes(k)); let n = 0; assert.ok(real, 'the key isn’t in the installed program')
    if (real === key) say(`root trusts the key that was built into ${OLD}. Nothing of it is changed`)
    else {
      for (let at = bytes.indexOf(real); at >= 0; at = bytes.indexOf(real, at + 1)) { bytes.write(key, at, 'latin1'); n++ }
      const file = join(top, 'with-the-test-key'); writeFileSync(file, bytes); run('sudo', 'install', '-o', 'root', '-g', 'root', '-m', '755', file, program)
      say(`root put the key of this test in the installed ${OLD}, in ${n} place${n > 1 ? 's' : ''}. Nothing else of it is changed`)
    }
    assert.equal(!!keys, real === key, 'only with SAVRION_TEST_KEYS the key is inside'); mode = 'nothing'; t = await open()
  }

  await step(`${OLD} becomes ${VERSION} after a click, and opens again by itself`, async () => {
    const { now, engines, wait } = await goes(true); assert.ok(isNew(), 'all programs are the new ones')
    await wait((k) => k.done?.version === VERSION && !k.tried, 'the new one says that it came'); await sleep(8000); assert.deepEqual(ids('savrion'), [now], 'it stays open')
    // One of the old version could work on: the one from before, or one that the old window started while it closed. That window had `--fake`, and the new one
    // opens without it, so an engine with `--fake` isn't its own. An engine also writes its version next to the data.
    const work = ids('savrion-engine').map((pid) => ({ old: engines.includes(pid) || / --fake/.test(run('ps', '-o', 'args=', '-p', String(pid))), was: engines.includes(pid) })), by = JSON.parse(readFileSync(join(data, 'format.json'), 'utf8')).by
    say(`The engine after the update: ${work.map((x) => (x.was ? 'the OLD one from before' : x.old ? 'an OLD one, started by the old window' : 'the new one')).join(' and ') || 'none'}. The data was last opened by ${by}`)
    assert.deepEqual([work.map((x) => x.old), by], [[false], VERSION], 'one engine works, and it is the one of the new version'); await look('4 opened by itself')
  })
  await step('nothing is left over, and the new one is whole', async () => {
    if (kind !== 'deb') assert.deepEqual(readdirSync(apps), [basename(target)])
    if (kind === 'app') { run('codesign', '--verify', '--deep', '--strict', target); assert.equal(run('/usr/libexec/PlistBuddy', '-c', 'Print :CFBundleShortVersionString', join(target, 'Contents/Info.plist')).trim(), VERSION) }
    if (kind === 'appimage') assert.equal(statSync(program).mode & 0o777, 0o755)
    if (kind === 'deb') { assert.equal(run('dpkg-query', '-W', '-f=${Version} ${Status}', 'savrion'), `${VERSION} install ok installed`); assert.deepEqual(readdirSync('/var/cache').filter((f) => f.startsWith('savrion-')), []); assert.equal(run('dpkg', '--verify', 'savrion').trim(), '', 'the files are those of the package') }
  })
  await end(); mode = 'nothing'; t = await open()
  await step('started once more, the chat, its file and the draft are there', async () => {
    const s = await state(); assert.equal(s.version, VERSION); assert.equal(s.done?.version, VERSION, str(s)); assert.deepEqual(s.done.news, NEWS); assert.equal(s.problem, null)
    for (const [c, text] of had) assert.ok(readFileSync(join(data, 'chats', c, 'events.jsonl'), 'utf8').startsWith(text), `chat ${c} has everything it had`)
    await t.click(`.nav.task[data-key=${str(one)}]`, '', 30_000); await page.until(`[...document.querySelectorAll('.chat')].some((e) => e.innerText.includes('fix the total'))`, 'the old chat', 30_000)
    await page.until(`${t.find('textarea')}?.value === 'An idea that I didn’t send yet'`, 'the draft', 20_000); assert.match(readFileSync(join(top, 'shop/src/cart.js'), 'utf8'), /item\.price \* item\.quantity/); await look('5 after')
  })
  await step('and the old chat goes on', async () => {
    const n = t.events().filter((e) => e.type === 'turn.done').length
    // The click on the chat left the keys with its row in the sidebar.
    await page.run(`${t.find('textarea')}.focus()`); await t.key('Enter'); await t.wait(() => t.events().filter((e) => e.type === 'turn.done').length > n, 'an answer', 60_000); assert.deepEqual(await page.wrong(), [], 'errors in the page'); await look('6 goes on')
  })
  await end(); say(`The whole update from ${OLD} to ${VERSION} went well`)
}

/// The reader of the screen drops a space now and then, and takes l, I and 1, or O and 0, for each other. So those count as the same.
const plain = (text) => text.toLowerCase().replace(/\s+/g, '').replace(/[il|!]/g, '1').replace(/o/g, '0').replace(/,/g, '.')
/// The message of the system, read from the screen as a person does: another program than Savrion shows it, and nothing else tells
/// about it. Gives its words and where its buttons are, as parts of the screen. Null: there is none.
function message() {
  const file = join(top, 'message.png'); screen(file)
  const r = spawnSync('osascript', ['-l', 'JavaScript', '-', file], { encoding: 'utf8', input: `ObjC.import('Vision'); ObjC.import('AppKit')
function run(argv) {
  const image = $.VNImageRequestHandler.alloc.initWithURLOptions($.NSURL.fileURLWithPath(argv[0]), $({})), ask = $.VNRecognizeTextRequest.alloc.init, all = []
  ask.usesLanguageCorrection = false; image.performRequestsError($([ask]), null)
  for (let i = 0; i < ask.results.count; i++) { const o = ask.results.objectAtIndex(i), b = o.boundingBox; all.push([ObjC.unwrap(o.topCandidates(1).objectAtIndex(0).string), b.origin.x + b.size.width / 2, 1 - b.origin.y - b.size.height / 2]) }
  return JSON.stringify(all)
}` })
  if (r.status !== 0) throw new Error(`The screen can’t be read: ${r.stderr.trim()}`)
  const all = JSON.parse(r.stdout), of = (text) => all.find((w) => plain(w[0]) === plain(text))?.slice(1), words = all.map((w) => w[0]).join(' ')
  return plain(words).includes(plain('needs macOS')) && of('Quit') && of('Open anyway') ? { words, 'Quit': of('Quit'), 'Open anyway': of('Open anyway') } : null
}
/// With the mouse of this computer.
const press = (at) => run('osascript', '-l', 'JavaScript', '-e', `ObjC.import('CoreGraphics'); const s = $.CGDisplayBounds($.CGMainDisplayID()).size; for (const what of [5, 1, 2]) { const e = $.CGEventCreateMouseEvent($(), what, { x: ${at[0]} * s.width, y: ${at[1]} * s.height }, 0); $.CGEventSetIntegerValueField(e, 1, 1); $.CGEventPost(0, e); delay(0.2) }`)
/// Every file and folder of the data, with when it was last changed.
function kept() {
  const all = {}
  for (const name of readdirSync(data, { recursive: true }).sort()) { const s = lstatSync(join(data, name)); all[name] = [s.mode, s.size, s.mtimeMs, s.isFile() ? sum(join(data, name)) : ''].join() }
  return all
}
/// What is always read from the picture. A short second line can be missed, and the test in older_mac.rs has the whole text.
const MESSAGE = ['Savrion needs macOS 13.3', 'This Mac has 12.7', 'It may not']

/// From a released version to this one, on a Mac that says that it has macOS 12.7. Quit leaves everything as it was, also for the
/// released version when somebody puts that back. Open anyway opens Savrion, and isn't asked again for this version.
async function olderMac() {
  key = makeKey('key.pem'); offer('good', fresh, 'key.pem', key); more.SAVRION_MACOS = '12.7'
  const isNew = () => run('/usr/libexec/PlistBuddy', '-c', 'Print :CFBundleShortVersionString', join(target, 'Contents/Info.plist')).trim() === VERSION, set = Object.entries(env()).filter(([k]) => /^(SAVRION|GIT)_/.test(k))
  const saved = () => JSON.parse(readFileSync(join(data, 'update/state.json'), 'utf8'))
  /// Clicks on the new version, and gives the window that then asks.
  const update = async (t) => {
    mode = 'good'; const s = await check(), was = ids('savrion'); assert.equal(s.ready?.version, VERSION, str(s))
    await restart(t); await until(() => !ids('savrion').includes(was[0]), 'the old window goes', 60_000); page?.close(); page = null; child = null
    return asking()
  }
  /// Savrion runs, the message is there with both buttons, and nothing else happened: no engine, and the data doesn't change.
  const asking = async () => {
    const said = await until(() => message(), 'the message', 90_000), [pid, ...others] = ids('savrion'); assert.ok(pid && !others.length, 'one Savrion asks')
    // The released window can start its engine once more while it closes. It has `--fake` then, which the new one never has. It goes on
    // with its own data until it has had nothing to do for a while. Here it ends now, so that every change after this is of the new one.
    const engines = ids('savrion-engine'); for (const id of engines) assert.match(run('ps', '-o', 'args=', '-p', String(id)), / --fake/, 'an engine of the new version')
    if (engines.length) { assert.equal(JSON.parse(readFileSync(join(data, 'format.json'), 'utf8')).by, OLD); say(`An engine of ${OLD} still works, started by its window while that closed`); engines.forEach(kill); await until(() => !ids('savrion-engine').length, 'that engine is gone', 10_000) }
    const had = kept()
    for (const text of MESSAGE) assert.ok(plain(said.words).includes(plain(text)), `“${text}” isn’t in: ${said.words}`)
    await sleep(6000); assert.deepEqual(ids('savrion-engine'), [], 'no engine starts'); assert.deepEqual(kept(), had, 'nothing in the data changed'); assert.ok(!existsSync(join(data, 'older-mac.txt')))
    return { pid, had, said }
  }
  const quit = async ({ pid, said }) => { press(said.Quit); await until(() => !ids('savrion').includes(pid), 'Savrion is gone', 20_000) }
  const same = async (t, what) => {
    await t.click(`.nav.task[data-key=${str(one)}]`, '', 30_000); await page.until(`[...document.querySelectorAll('.chat')].some((e) => e.innerText.includes('fix the total'))`, 'the chat', 30_000)
    await page.until(`${t.find('textarea')}?.value === 'An idea that I didn’t send yet'`, 'the draft', 20_000); await look(what)
  }
  for (const [k, v] of set) run('launchctl', 'setenv', k, v)
  let one, t, OLD
  try {
    await step('the released version is installed', () => install(isNew))
    t = await open(); OLD = (await state()).version
    await step(`${OLD} makes a chat and a draft`, async () => {
      await t.folder(shop(join(top, 'shop')), 'shop'); await t.say('fix the total'); await t.wait(() => t.events().some((e) => e.type === 'turn.done'), 'the answer', 60_000)
      one = await t.task(); await t.say('An idea that I didn’t send yet', { send: false }); await sleep(1500)
    })
    let before
    await step(`after the update from ${OLD}, ${VERSION} says what it needs before it touches anything`, async () => { before = await update(t); assert.ok(isNew()); await look('1 the message') })
    await step('Quit leaves everything as it was, and nothing comes back by itself', async () => {
      await quit(before); await sleep(10_000); assert.deepEqual([ids('savrion'), ids('savrion-engine')], [[], []]); assert.deepEqual(kept(), before.had)
    })
    await step('started again it asks again, and again nothing changes', async () => { run('open', target); const again = await asking(); await quit(again); await sleep(2000); assert.deepEqual(kept(), before.had) })
    const oldBack = async () => { rmSync(target, { recursive: true }); run('tar', '-xzf', resolve(released), '-C', apps); assert.ok(!isNew()); t = await open() }
    await step(`${OLD}, put back by hand, opens the same data, with the chat and the draft`, async () => {
      mode = 'nothing'; await oldBack(); await until(async () => (await state()).problem, 'what it says about the update', 20_000); const s = await state(); assert.equal(s.version, OLD); say(`${OLD} then says: ${s.problem} It has ${s.ready ? `${s.ready.version} ready` : 'nothing ready'}`)
      assert.match(s.problem, /couldn’t be installed/); await same(t, '2 the old version again')
    })
    await step(`with “Look for new versions” off, ${OLD} stays, also a day later`, async () => {
      await updates({ do: 'on', on: false }); await end(); const s = saved(); assert.equal(s.off, true); if (s.tried) { s.tried.at -= 2 * 86_400_000; writeFileSync(join(data, 'update/state.json'), JSON.stringify(s)) }
      t = await open(); await sleep(3000); const [pid] = ids('savrion'), r = spawnSync('osascript', ['-e', `tell application "System Events" to tell (first process whose unix id is ${pid}) to click menu item "Quit Savrion" of menu 1 of menu bar item 2 of menu bar 1`], { encoding: 'utf8' })
      if (r.status !== 0) say(`Quit in the menu can’t be clicked, so this is only the window that was closed: ${r.stderr.trim()}`); else await until(() => !ids('savrion').length, 'it quits', 30_000)
      await end(); await sleep(5000); assert.ok(!isNew(), 'the old version stays'); assert.deepEqual(ids('savrion'), [])
    })
    await step('Open anyway opens Savrion with everything in it', async () => {
      t = await open(); await updates({ do: 'on', on: true }); const { pid, said } = await update(t); assert.ok(isNew()); press(said['Open anyway'])
      await until(() => ids('savrion-engine').length === 1 && JSON.parse(readFileSync(join(data, 'format.json'), 'utf8')).by === VERSION, 'its engine', 60_000); await until(() => { const s = saved(); return s.done?.version === VERSION && !s.tried }, 'it knows that it came', 60_000)
      await sleep(5000); assert.deepEqual(ids('savrion'), [pid], 'it stays open'); assert.equal(readFileSync(join(data, 'older-mac.txt'), 'utf8'), VERSION); await look('3 opened anyway')
    })
    await step('the next start doesn’t ask, has everything, leaves the program for speech alone and finds nothing newer', async () => {
      await end(); t = await open(); assert.equal(message(), null); assert.equal((await state()).version, VERSION); await same(t, '4 the next start')
      assert.equal((await page.run(() => window.__TAURI_INTERNALS__.invoke('dictation', { what: { do: 'state' } }))).can, false)
      mode = 'good'; const s = await check(); assert.equal(s.ready, null); assert.equal(s.problem, null); assert.deepEqual(await page.wrong(), [], 'errors in the page')
    })
    await end(); say(`From ${OLD} to ${VERSION} on a Mac that says it has macOS 12.7 went well`)
  } finally { for (const [k] of set) run('launchctl', 'unsetenv', k) }
}

try {
  await (how === 'by-hand' ? byHand() : how === 'older-mac' ? olderMac() : PUBLIC ? publicly() : byItself())
} catch (e) {
  await look('failed'); say(`**failed**: ${e.message.split('\n')[0]}`); console.log(e.stack)
  const tell = (what, f) => { try { console.log(`---- ${what}\n${f()}`) } catch (x) { console.log(`---- ${what}: ${x.message}`) } }
  tell('asked of the server', () => asked.slice(-20).join('\n')); tell('state.json', () => readFileSync(join(data, 'update/state.json'), 'utf8')); tell('the window said', () => readFileSync(said, 'utf8').slice(-4000)); tell('engine.log', () => readFileSync(join(data, 'engine.log'), 'utf8').slice(-3000)); tell('outside.txt', () => readFileSync(join(data, 'outside.txt'), 'utf8').slice(-2000))
  tell('the folder', () => run('ls', '-laR', kind === 'deb' ? target : apps).slice(0, 4000)); tell('what runs', () => run('ps', 'axo', 'pid,ppid,stat,command').split('\n').filter((l) => /savrion|Savrion|pkexec|apt-get/.test(l)).join('\n'))
  process.exitCode = 1
} finally {
  try { await end() } catch (e) { console.log(e.message) }
  server.close(); server.closeAllConnections()
}
process.exit()
