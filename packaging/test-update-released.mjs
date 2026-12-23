// A released Savrion on Windows updates itself to the real setup of this version, as a user has it. Only on a machine of GitHub:
//   node packaging/test-update-released.mjs <released setup> <new setup> <folder with the two new programs>
// It installs the release, makes a chat and a draft with the pretend agent, gives it a list from a small server on this computer that is
// signed with a key made here, clicks “Restart now”, and looks what stands there afterwards.
//   node packaging/test-update-released.mjs <released setup> <new setup> <folder with the two new programs> frozen
// The other way: the window of the release freezes for good as it does for a user (a message waits, and the wheel turns up). Only the process of
// that window is ended, as Task Manager does. Is everything there when it opens again, and does it then update? The engine isn't touched.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { basename, join, resolve } from 'node:path'
import { cdp, hosted, sleep } from '../ui/test/window/kit.mjs'

const frozen = process.argv[5] === 'frozen', [released, fresh, programs] = process.argv.slice(2, 5).map((f) => resolve(f)), root = resolve(import.meta.dirname, '..')
// It uses the ordinary data folder, because the real setup knows no other one.
assert.ok(hosted && process.platform === 'win32', 'This installs Savrion and changes its data, so it only runs on a machine of GitHub')
const data = join(process.env.LOCALAPPDATA, 'Savrion'), top = mkdtempSync(join(tmpdir(), 'savrion-rel-')), dir = join(top, 'program'), web = join(top, 'web'), out = join(root, 'out')
assert.ok(!existsSync(data), 'there is data already'); mkdirSync(web); mkdirSync(out, { recursive: true })
const OLD = /(\d+\.\d+\.\d+)-setup/.exec(basename(released))[1], NEW = /(\d+\.\d+\.\d+)-setup/.exec(basename(fresh))[1], NAMES = ['savrion.exe', 'savrion-engine.exe']
const sum = (f) => createHash('sha256').update(readFileSync(f)).digest('hex'), isNew = () => { try { return NAMES.every((f) => sum(join(dir, f)) === sum(join(programs, f))) } catch { return false } }
const until = async (f, what, ms = 60_000) => { for (const t = Date.now(); ; await sleep(200)) { const v = await f(); if (v) return v; if (Date.now() - t > ms) throw new Error('Waited too long for: ' + what) } }
const step = async (name, f) => { const t = Date.now(); await f(); console.log(`ok  ${name} (${((Date.now() - t) / 1000).toFixed(1)} s)`) }
const tool = (...a) => execFileSync(process.execPath, [join(root, 'packaging/release.mjs'), ...a], { encoding: 'utf8', windowsHide: true, env: { ...process.env, SAVRION_KEY_PASSWORD: 'only for this test' } })
const NEWS = ['A test of the update.', 'Your chats are still there.']; writeFileSync(join(top, 'news.txt'), NEWS.join('\n'))
const make = (name) => tool('key', join(top, name)).trim().split('\n').at(-1).trim(), key = make('key.pem'), other = make('other.pem')
tool('sign', fresh, join(top, 'key.pem'), join(top, 'news.txt'), '--public', key, '--out', join(web, 'good')); tool('sign', fresh, join(top, 'other.pem'), join(top, 'news.txt'), '--public', other, '--out', join(web, 'stranger'))
let mode = 'nothing'; const asked = []
const server = createServer((q, a) => { asked.push(`${mode} ${q.url}`); const f = join(web, mode, basename(q.url)); if (!existsSync(f)) return void a.writeHead(404).end(); const b = readFileSync(f); a.writeHead(200, { 'content-length': b.length }).end(b) })
await new Promise((r) => server.listen(0, '127.0.0.1', r))
const env = { ...process.env, SAVRION_DATA: data, SAVRION_POS: '-30000,-30000', SAVRION_FAKE_SPEED: '20', SAVRION_UPDATES: `http://127.0.0.1:${server.address().port}/ ${key} 300`, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --force-prefers-no-reduced-motion', GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: join(top, 'none') }
const portFile = join(data, 'webview/EBWebView/DevToolsActivePort')
/// Both programs by name: this machine is thrown away, and nothing else of Savrion runs on it. The window starts its engine again, so more than once.
const runs = () => /savrion/i.test(execFileSync('tasklist', ['/FO', 'CSV', '/NH'], { encoding: 'utf8', windowsHide: true }))
const end = () => { for (const f of NAMES) try { execFileSync('taskkill', ['/F', '/IM', f], { windowsHide: true, stdio: 'ignore' }) } catch { /* not there */ } }
let page, p
const see = async () => {
  page = await cdp(() => Number(readFileSync(portFile, 'utf8').split('\n')[0]), (t) => /tauri\.localhost/.test(t.url)); await page.send('Emulation.setFocusEmulationEnabled', { enabled: true })
  await page.until(`document.querySelector('textarea')`, 'the start screen', 60_000); await page.until(() => !!window.__TAURI_INTERNALS__?.invoke, 'the way to the window')
}
const open = async () => { rmSync(portFile, { force: true }); p = spawn(join(dir, 'savrion.exe'), ['--fake'], { stdio: 'ignore', windowsHide: true, env }); await see() }
const updates = (what) => page.run((what) => window.__TAURI_INTERNALS__.invoke('updates', { what }), what), state = () => updates({ do: 'state' })
const check = async () => { await until(async () => !(await state()).doing, 'it is free'); await updates({ do: 'look' }); await until(async () => !(await state()).doing, 'it looked', 120_000); return state() }
const click = async (s, t = '') => { const at = `[...document.querySelectorAll(${JSON.stringify(s)})].find((b) => b.innerText.includes(${JSON.stringify(t)}))`; await page.until(at, `${s} ${t}`); await page.run(at + '.click()') }
const chats = () => readdirSync(join(data, 'chats')).map((c) => readFileSync(join(data, 'chats', c, 'events.jsonl'), 'utf8')), shot = (n) => page.shot(join(out, `${OLD} ${n}.png`)).catch(() => {})
const say = async (text) => { await page.until(`document.querySelector('.box textarea')`, 'the box'); await page.run(`document.querySelector('.box textarea').focus()`); await page.type(text) }
const DRAFT = 'An idea that I didn’t send yet', turns = () => chats().join('').split('"turn.done"').length - 1
const pids = (name) => [...execFileSync('tasklist', ['/FO', 'CSV', '/NH', '/FI', `IMAGENAME eq ${name}`], { encoding: 'utf8', windowsHide: true }).matchAll(/^"[^"]+","(\d+)"/gm)].map((m) => +m[1])
const by = () => JSON.parse(readFileSync(join(data, 'format.json'), 'utf8')).by, LATER = 'One more thing for later'
/// Nothing of it runs, and then it opens again with an agent that is this fast.
const afresh = async (speed) => { await sleep(3000); page?.close(); await until(() => { end(); return !runs() }, 'all of it is gone'); await sleep(2000); env.SAVRION_FAKE_SPEED = speed; await open() }
/// Whether the page still answers. A frozen one never does.
const answers = (ms) => Promise.race([page.run('1 + 1').then((v) => v === 2, () => false), sleep(ms).then(() => false)])
const waiting = () => page.run((w) => [...document.querySelectorAll('.waits')].some((x) => x.innerText.includes(w)), LATER)
/// The agent works on one message and another one waits. Then the wheel turns up, as to read what was said before.
async function scrollsAway() {
  assert.equal(await page.run(`matchMedia('(prefers-reduced-motion: reduce)').matches`), false, 'motion is on')
  await say('go on'); await page.key('Enter'); await page.until(`document.querySelector('.box textarea').value === ''`, 'it is sent'); await sleep(1500); await say(LATER); await page.key('Enter')
  await until(waiting, 'it waits', 20_000); await sleep(1000); assert.ok(await waiting()); await shot(`${by()} a message waits`)
  const at = await page.run(() => { const b = document.querySelector('[data-chat]'), r = b.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, top: b.scrollTop } }); assert.ok(at.top > 1500, `a long chat: ${at.top}`)
  for (let i = 0; i < 40; i++) { page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: at.x, y: at.y, deltaX: 0, deltaY: -60 }).catch(() => {}); await sleep(50) }
  await sleep(1000)
}
async function freezes() {
  let engines
  await step(`${OLD} has a long chat, and its window freezes for good`, async () => {
    await say('say: ' + Array.from({ length: 160 }, (_, i) => `- Line ${i + 1} of a long answer`).join(' | ')); await page.key('Enter'); await until(turns, 'the answer')
    await afresh('0.03'); await click('.nav.task'); await page.until(`document.querySelector('[data-chat]')?.innerText.includes('Line 160')`, 'the end of the chat', 30_000)
    await scrollsAway(); for (let i = 0; i < 3; i++) assert.equal(await answers(10_000), false, 'the window still answers, so it did not freeze'); engines = pids('savrion-engine.exe'); assert.equal(engines.length, 1)
  })
  await step('only the process of the window is ended. The engine goes on, and the browser of the window goes away', async () => {
    const browsers = pids('msedgewebview2.exe').length; page.close(); execFileSync('taskkill', ['/F', '/PID', String(p.pid)], { windowsHide: true, stdio: 'ignore' }); await until(() => !pids('savrion.exe').length, 'the window is gone'); await sleep(5000)
    assert.deepEqual(pids('savrion-engine.exe'), engines, 'the same engine works on'); console.log(`    browser processes: ${browsers} before, ${pids('msedgewebview2.exe').length} five seconds after`)
  })
  await step('it opens again and works, with the chat and the message', async () => {
    await open(); assert.equal(await answers(10_000), true); assert.deepEqual(pids('savrion-engine.exe'), engines, 'with the same engine'); assert.equal((await state()).version, OLD)
    if (!(await page.run(`!!document.querySelector('[data-chat]')`))) await click('.nav.task'); await page.until(`document.querySelector('[data-chat]')?.innerText.includes(${JSON.stringify(LATER)})`, 'the message', 30_000)
    console.log(`    the message ${await waiting() ? 'still waits' : 'was sent meanwhile'}`); await sleep(1000); assert.equal(await answers(10_000), true); await shot('opened again')
  })
  await step(`and then it becomes ${NEW}`, async () => {
    mode = 'good'; const s = await check(); assert.equal(s.ready?.version, NEW, JSON.stringify(s)); await click('.nav.upd'); await page.until(`document.querySelector('.upd-d')`, 'what is new'); await click('.upd-d .b.pri'); await sleep(2500)
    const now = await state().catch(() => null); console.log(`    after the click: ${now ? now.doing : 'it goes at once'}`); await shot('after the click'); const from = Date.now()
    page.close(); await until(() => p.exitCode !== null, 'the agent is done and the window goes', 900_000); console.log(`    it went ${Math.round((Date.now() - from) / 1000)} s later`); await until(isNew, 'both programs are the new ones', 120_000); await see()
    const after = await state(); assert.equal(after.version, NEW); assert.equal(after.problem, null); await sleep(3000); const e = pids('savrion-engine.exe'); assert.equal(e.length, 1, 'one engine'); assert.ok(!engines.includes(e[0]), 'another engine than before'); assert.equal(by(), NEW, 'and it is the new one')
    assert.equal(chats().join('').split(LATER).length > 1, true, 'the message is in the chat')
  })
  await step(`the same in ${NEW}: a message waits, the wheel turns up, and the window goes on`, async () => {
    mode = 'nothing'; await afresh('0.03'); await click('.nav.task'); await page.until(`document.querySelector('[data-chat] .row')`, 'the chat', 30_000); await sleep(1500)
    await scrollsAway(); for (let i = 0; i < 3; i++) { assert.equal(await answers(10_000), true, 'it froze'); await sleep(500) }
    assert.equal(await waiting(), false, 'the row left the page'); await shot(`${NEW} scrolled up`); await page.run(() => { const b = document.querySelector('[data-chat]'); b.scrollTop = b.scrollHeight }); await sleep(1500)
    assert.equal(await answers(10_000), true); await shot(`${NEW} at the end again`); assert.deepEqual(page.errors, [])
  })
  console.log(`A frozen ${OLD} was ended, opened again and updated to ${NEW}`)
}
try {
  await step(`${OLD} is installed`, async () => {
    const s = spawn(released, ['/S', `/D=${dir}`], { windowsHide: true, windowsVerbatimArguments: true, argv0: `"${released}"`, stdio: 'ignore', env })
    assert.equal(await new Promise((r) => s.once('exit', r)), 0); assert.ok(NAMES.every((f) => existsSync(join(dir, f)))); assert.ok(!isNew())
  })
  if (frozen) env.SAVRION_FAKE_SPEED = '1000'
  await open()
  if (frozen) await freezes()
  else {
  await step(`${OLD} has a chat and a draft`, async () => {
    assert.equal((await state()).version, OLD); assert.equal(await page.run(() => window.__TAURI_INTERNALS__.invoke('data_folder')), data)
    await say('hello'); await page.key('Enter'); await page.until(`document.querySelector('.title h1')`, 'the chat', 40_000); await until(turns, 'the answer'); await say(DRAFT); await sleep(1500); await shot('1 before')
  })
  const before = chats()
  await step('a list of someone else is thrown away', async () => { mode = 'stranger'; const s = await check(); assert.match(s.problem ?? '', /wasn’t signed/); assert.equal(s.ready, null) })
  await step(`${OLD} becomes ${NEW} after a click, and opens again by itself`, async () => {
    mode = 'good'; const s = await check(); assert.equal(s.ready?.version, NEW, JSON.stringify(s)); assert.deepEqual(s.ready.news, NEWS)
    await click('.nav.upd'); await page.until(`document.querySelector('.upd-d')`, 'what is new'); await shot('2 what is new'); await click('.upd-d .b.pri')
    // A draft that was just typed can hold it up for a minute.
    page.close(); await until(() => p.exitCode !== null, 'the old window goes', 180_000); await until(isNew, 'both programs are the new ones', 120_000); await see()
    const now = await state(); assert.equal(now.version, NEW); assert.equal(now.done?.version, NEW, JSON.stringify(now)); assert.equal(now.problem, null); await shot('3 opened by itself')
    assert.deepEqual(readdirSync(dir).sort(), ['LICENSE.txt', 'savrion-engine.exe', 'savrion.exe', 'third-party.txt', 'uninstall.exe'])
  })
  await step('the chat and the draft are there, also after one more start', async () => {
    assert.deepEqual(chats(), before); await sleep(3000); page.close(); await until(() => { end(); if (runs()) return false; try { rmSync(portFile, { force: true }); return true } catch { return false } }, 'all of it is gone'); await sleep(2000)
    await open(); assert.equal((await state()).version, NEW); await click('.nav.task'); await page.until(`document.querySelector('.box textarea')?.value === ${JSON.stringify(DRAFT)}`, 'the draft', 30_000); assert.ok(before.every((t) => chats().some((c) => c.startsWith(t)))); await shot('4 after')
  })
  await step('and the chat goes on', async () => { const n = turns(); await page.run(`document.querySelector('.box textarea').focus()`); await page.key('Enter'); await until(() => turns() > n, 'an answer'); assert.deepEqual(page.errors, []) })
  console.log(`The whole update from ${OLD} to ${NEW} went well`)
  }
} catch (e) {
  console.log(e.stack); await shot('failed'); for (const f of ['update/state.json', 'outside.txt', 'engine.log']) try { console.log(`---- ${f}\n${readFileSync(join(data, f), 'utf8').slice(-3000)}`) } catch { /* not there */ }
  console.log(asked.slice(-20).join('\n')); process.exitCode = 1
} finally { try { page?.close() } catch { /* gone */ } end(); server.close(); server.closeAllConnections() }
// For the next one: this machine is thrown away.
for (let i = 0; i < 50 && existsSync(data); i++) try { rmSync(data, { recursive: true, force: true }) } catch { end(); await sleep(300) }
process.exit()
