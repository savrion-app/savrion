// The first start after the upgrade from 0.1.0, measured with real 0.1.0 data of a given size, on a disposable GitHub runner.
//   node packaging/rehearse-big-upgrade.mjs <chats> <folder with the 0.1.0 programs> <folder with the new programs> <out folder>
//   node packaging/rehearse-big-upgrade.mjs --self-test
// 0.1.0's own engine writes <chats> chats with its pretend agent (data format 1). Then the new window starts off screen, with
// the new engine, which backs the data up and changes its format. Every 250 ms it notes what the window shows, whether the
// engine says that it backs up, and what the window would tell the user; pictures go to <out folder>. Nothing is asserted
// about the time: it is measured and reported. It fails when the tasks never come, or when the window gives up on the engine.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { createConnection } from 'node:net'
import { join, resolve } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

const OLD_ENGINE = '2be3e964349a39c4b7008c4b56d0509d58d4552d988db0817a76e2b1a7df0e00'
const POS = '-30000,-30000'
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex')
function args(list) {
  const chats = Number(list[0])
  assert((list.length === 4 || list.length === 5) && Number.isInteger(chats) && chats > 0 && chats <= 20_000, 'Use --self-test, or <chats> <0.1.0 programs> <new programs> <out folder> [new setup.exe]')
  return { chats, old: resolve(list[1]), next: resolve(list[2]), out: resolve(list[3]), setup: list[4] ? resolve(list[4]) : null }
}
function disposable(env) {
  assert(env.GITHUB_ACTIONS === 'true' && env.RUNNER_ENVIRONMENT === 'github-hosted' && env.RUNNER_TEMP, 'This runs only on a disposable GitHub-hosted runner.')
}
function checkAddress(address) {
  const [pipe, secret, end, ...extra] = address.split('\n')
  assert(/^\\\\\.\\pipe\\savrion-[a-f0-9]{32}$/.test(pipe) && /^[a-f0-9]{32}$/.test(secret) && end === '' && !extra.length, 'Unexpected engine address')
  return { pipe, secret }
}
/// What a chat says: about a page of text, as a short real answer.
const words = (n) => `Chat ${String(n).padStart(5, '0')}: ` + Array.from({ length: 14 }, (_, i) => `line ${i + 1} of a made-up answer that is about as long as what an agent writes back`).join(' | ')

if (process.argv[2] === '--self-test') {
  assert.throws(() => args([])); assert.throws(() => args(['0', 'a', 'b', 'c'])); assert.equal(args(['150', 'a', 'b', 'c']).chats, 150)
  assert.throws(() => disposable({}))
  assert.match(words(7), /^Chat 00007: line 1 /); assert(words(7).length > 1000)
  console.log('Big upgrade guard checks passed. Nothing was started.')
  process.exit(0)
}
disposable(process.env)
assert.equal(process.platform, 'win32')
// `setup`: the new installer runs silently over the installed 0.1.0 (in `old`), and the new version starts from there. Then
// the backup screen must show, and a chat must open after it.
const { chats, old, next, out, setup } = args(process.argv.slice(2))
assert.equal(sha(readFileSync(join(old, 'savrion-engine.exe'))), OLD_ENGINE, 'not the 0.1.0 engine')
mkdirSync(out, { recursive: true })
const top = mkdtempSync(join(process.env.RUNNER_TEMP, `big-${chats}-`)), data = join(top, 'Savrion'), sandbox = join(top, 'sandbox'), bin = join(top, 'bin')
for (const d of [data, sandbox, bin]) mkdirSync(d)
for (const f of ['savrion.exe', 'savrion-engine.exe']) copyFileSync(join(next, f), join(bin, f))
const isolated = { HOME: sandbox, GIT_CONFIG_GLOBAL: join(sandbox, 'no-git-config'), GIT_CONFIG_NOSYSTEM: '1', GIT_TERMINAL_PROMPT: '0', SAVRION_FAKE_SPEED: '200' }
const until = async (f, what, ms = 60_000) => { for (const t = Date.now(); ; await sleep(100)) { const v = await f(); if (v) return v; if (Date.now() - t > ms) throw new Error('Waited too long for: ' + what) } }

// ---- 0.1.0 writes the chats, over its pipe
function client(socket) {
  let buffer = Buffer.alloc(0), id = 0
  const stream = socket[Symbol.asyncIterator]()
  async function take(n) {
    while (buffer.length < n) { const { done, value } = await stream.next(); assert(!done, 'Engine disconnected'); buffer = Buffer.concat([buffer, value]) }
    const bytes = buffer.subarray(0, n); buffer = buffer.subarray(n); return bytes
  }
  async function nextMessage() { const n = (await take(4)).readUInt32LE(); assert(n > 0 && n < 256 << 20); return JSON.parse((await take(n)).toString()) }
  async function ask(cmd, a = {}) {
    const body = Buffer.from(JSON.stringify({ id: ++id, cmd, args: a })), size = Buffer.alloc(4); size.writeUInt32LE(body.length)
    socket.write(Buffer.concat([size, body]))
    for (;;) {
      const msg = await nextMessage()
      // Pushes (changes, chat events of a chat that was read) come in between; only this reply counts.
      if (msg.t !== 'reply' || msg.id !== id) continue
      assert(msg.result.ok, `${cmd} failed: ${JSON.stringify(msg.result)}`)
      return msg.result.ok
    }
  }
  return { ask, next: nextMessage }
}
const write = Date.now()
{
  const child = spawn(join(old, 'savrion-engine.exe'), ['--fake', '--idle', '600'], { cwd: sandbox, windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, ...isolated, SAVRION_DATA: data, SAVRION_POS: POS } })
  let stderr = ''; child.stderr.setEncoding('utf8').on('data', (c) => { stderr = (stderr + c).slice(-4096) })
  const gone = new Promise((ok) => child.once('close', ok))
  await until(() => { assert(child.exitCode === null, 'the 0.1.0 engine ended: ' + stderr); return existsSync(join(data, 'engine.address')) }, 'the 0.1.0 engine')
  const { pipe, secret } = checkAddress(readFileSync(join(data, 'engine.address'), 'utf8'))
  const socket = createConnection(pipe), { ask, next: hear } = client(socket)
  assert.equal((await ask('hello', { v: 1, secret })).is, 'done'); await hear()
  const start = { project: '', agent: 'fake', files: [], setting: 'ask_me', works: 'alone', account: '' }
  for (let n = 1; n <= chats; n++) {
    const { task } = await ask('task.start', { ...start, text: 'say: ' + words(n) })
    // Every tenth chat goes on with a second message, as chats do.
    if (n % 10 === 0) await ask('task.send', { task: task.id, text: 'say: ' + words(-n), files: [], when: 'when_done' })
    if (n % 100 === 0 || n === chats) {
      while ((await ask('engine.calm')).calm.works.length) await sleep(100)
      if (n % 1000 === 0 || n === chats) console.log(`    ${n} chats after ${((Date.now() - write) / 1000).toFixed(0)} s`)
    }
  }
  while ((await ask('engine.calm')).calm.works.length) await sleep(100)
  assert.equal((await ask('engine.stop')).is, 'done'); assert.equal(await gone, 0); socket.destroy()
}
let files = 0, bytes = 0
const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const p = join(d, e.name); if (e.isDirectory()) walk(p); else if (e.isFile()) { files++; bytes += statSync(p).size } } }
walk(data)
assert.deepEqual(JSON.parse(readFileSync(join(data, 'format.json'), 'utf8')), { format: 1, by: '0.1.0' })
console.log(`ok  0.1.0 wrote ${chats} chats: ${files} files, ${(bytes / 2 ** 20).toFixed(1)} MB, in ${((Date.now() - write) / 1000).toFixed(0)} s`)

const { cdp } = await import('../ui/test/window/kit.mjs')
const portFile = join(data, 'webview', 'EBWebView', 'DevToolsActivePort')
const env = { ...process.env, ...isolated, SAVRION_DATA: data, SAVRION_POS: POS, SAVRION_UPDATES: `http://127.0.0.1:9/ ${'0'.repeat(128)} 3600000`,
  WEBVIEW2_USER_DATA_FOLDER: join(data, 'webview'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --disable-background-networking' }
const said = () => { try { return readFileSync(join(data, 'outside.txt'), 'utf8') } catch { return '' } }
const stopEngine = (engine) => new Promise((ok) => spawn(engine, ['--stop'], { windowsHide: true, stdio: 'ignore', env }).once('close', ok))

/// True when WebView2 gives no debugging port on this runner: then only the engine's side is measured, and the window's
/// own record of what it would tell the user (outside.txt).
let noPage = false
// ---- the 0.1.0 window once, as its users had it: its page keeps the last list it saw
{
  const t = Date.now(), oldBin = join(top, 'old'); mkdirSync(oldBin)
  for (const f of ['savrion.exe', 'savrion-engine.exe']) copyFileSync(join(old, f), join(oldBin, f))
  const ow = spawn(join(oldBin, 'savrion.exe'), ['--fake'], { cwd: sandbox, windowsHide: true, stdio: 'ignore', env })
  const page = await cdp(() => Number(readFileSync(portFile, 'utf8').split('\n')[0]), (x) => /^https?:\/\/tauri\.localhost\//.test(x.url)).catch((e) => {
    const list = (d) => { try { return readdirSync(d).join(' ') } catch { return '-' } }
    let views = '-'
    try { views = execFileSync('powershell.exe', ['-NoProfile', '-Command', "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Where-Object { $_.CommandLine -notmatch '--type=' } | ForEach-Object { $_.CommandLine.Substring(0, [Math]::Min(700, $_.CommandLine.Length)) }"], { encoding: 'utf8', windowsHide: true }).trim() } catch (x) { views = String(x.message) }
    console.log('  WebView2 browser processes:\n' + views)
    console.log(`NOTE the page can't be reached here (${e.message}); the window runs ${ow.exitCode === null ? 'on' : 'no more'}. data: ${list(data)}`)
    return null
  })
  if (page) { await page.until(`document.body.innerText.includes('Chat 0')`, 'the 0.1.0 window lists the chats', 300_000); await sleep(3000); page.close() }
  else { noPage = true; await sleep(30_000) }
  ow.kill(); await new Promise((ok) => ow.exitCode !== null ? ok() : ow.once('exit', ok))
  await stopEngine(join(oldBin, 'savrion-engine.exe'))
  await until(() => !existsSync(join(data, 'engine.address')), 'the 0.1.0 engine ends', 120_000)
  for (let i = 0; i < 50 && existsSync(portFile); i++) { try { rmSync(portFile) } catch { /* still held */ } await sleep(200) }
  console.log(`ok  the 0.1.0 window ${noPage ? 'ran 30 s (its page not reachable)' : 'listed them'} (${((Date.now() - t) / 1000).toFixed(0)} s)`)
}

// ---- the first start of the new version, watched
const t0 = Date.now(), at = () => (Date.now() - t0) / 1000
let run = bin
if (setup) {
  const t = Date.now()
  const code = await new Promise((ok) => spawn(setup, ['/S'], { windowsHide: true, stdio: 'ignore' }).once('close', ok))
  assert.equal(code, 0, 'the new setup ended with ' + code)
  for (const f of ['savrion.exe', 'savrion-engine.exe']) assert.equal(sha(readFileSync(join(old, f))), sha(readFileSync(join(next, f))), f + ' in the installed folder is the new one')
  run = old
  console.log(`ok  the new setup, silent, over the installed 0.1.0 (${((Date.now() - t) / 1000).toFixed(1)} s)`)
}
const w = spawn(join(run, 'savrion.exe'), ['--fake'], { cwd: sandbox, windowsHide: true, stdio: 'ignore', env })
const marks = {}, mark = (name) => { if (!(name in marks)) { marks[name] = at(); console.log(`    ${at().toFixed(1)} s  ${name}`) } }
let p, last = '', shots = 0
const shot = async (name) => { try { const r = await p.send('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(out, `${chats}-${String(++shots).padStart(2, '0')}-${name}.png`), Buffer.from(r.result.data, 'base64')) } catch { /* the page is busy */ } }
const timeline = []
try {
  for (let nextShot = 1; ; await sleep(250)) {
    assert(w.exitCode === null, 'the window ended')
    if (existsSync(join(data, 'backing-up.txt'))) mark('the engine says that it backs up (backing-up.txt)')
    else if (marks['the engine says that it backs up (backing-up.txt)'] !== undefined) mark('backing-up.txt is gone')
    if (existsSync(join(data, 'engine.address'))) mark('the engine listens')
    if (!p && existsSync(portFile)) {
      p = await Promise.race([cdp(() => Number(readFileSync(portFile, 'utf8').split('\n')[0]), (t) => /^https?:\/\/tauri\.localhost\//.test(t.url)).catch(() => null), sleep(15_000).then(() => null)])
      if (p) mark('the page is there')
    }
    if (p) {
      const s = await Promise.race([p.run(() => ({ text: document.body.innerText.replace(/\s+/g, ' ').trim().slice(0, 240), tasks: document.body.innerText.split('Chat 0').length - 1, blank: !!document.querySelector('.first-app'), box: !!document.querySelector('textarea'), backup: document.querySelector('[data-backup]')?.innerText.replace(/\s+/g, ' ').slice(-40) ?? null })), sleep(3000).then(() => null)]).catch(() => null)
      if (!s) { timeline.push(`${at().toFixed(1)} the page didn't answer in 3 s`); continue }
      if (s.backup) mark('the backup screen shows')
      const now = `${s.backup ? `backup screen (${s.backup})` : s.blank ? 'blank start screen' : 'app'}, ${s.tasks} chats listed, ${s.box ? 'a box to type in' : 'no box'}: "${s.text}"`
      if (now !== last) { timeline.push(`${at().toFixed(1)} s ${now}`); last = now }
      if (at() >= nextShot) { await shot(`${Math.round(at())}s`); nextShot = nextShot < 3 ? 3 : nextShot < 10 ? 10 : nextShot + 20 }
      // A list from before can show while the engine still backs up: it opens nothing yet. Done when the engine answers.
      const answers = existsSync(join(data, 'engine.address')) && !existsSync(join(data, 'backing-up.txt'))
      if (s.tasks > 0 && !answers) mark('the list kept from 0.1.0 shows, while the engine is busy')
      if (s.tasks > 0 && answers) {
        mark('the chats are listed'); await sleep(2000); await shot('listed')
        if (setup) {
          // Usable: a chat opens and shows its whole answer, which the list cuts short.
          const spot = await p.run(() => {
            const has = (e) => /Chat \d{5}:/.test(e.textContent ?? '')
            const el = [...document.querySelectorAll('body *')].find((e) => has(e) && ![...e.children].some(has))
            const r = (el?.closest('a, button, [role=button], [role=option], [role=treeitem], li, [tabindex]') ?? el)?.getBoundingClientRect()
            return r ? [r.x + r.width / 2, r.y + r.height / 2] : null
          })
          assert(spot, 'a chat in the list to click')
          await p.mouse(...spot)
          await p.until(`document.body.innerText.includes('line 14 of a made-up answer')`, 'a chat opens with its whole answer', 60_000)
          mark('a chat opens'); await shot('chat')
        }
        break
      }
    }
    // Without the page: done when the engine listens after its backup, with the window still there.
    if (noPage && marks['the engine listens'] !== undefined && !existsSync(join(data, 'backing-up.txt')) && at() - marks['the engine listens'] > 5) break
    if (!p && !noPage && at() > 90 && !existsSync(portFile)) { noPage = true; timeline.push(`${at().toFixed(1)} s no debugging port: only the engine side is measured`) }
    const text = said()
    assert(!/doesn't answer|can't be started/.test(text), `${at().toFixed(1)} s: the window gave up on the engine: ${text}`)
    assert(at() < 1800, 'no chats after 30 minutes')
  }
} finally {
  console.log('    what the window showed:\n' + timeline.map((l) => '      ' + l).join('\n'))
  const log = existsSync(join(data, 'engine.log')) ? readFileSync(join(data, 'engine.log'), 'utf8').trim() : ''
  console.log('    engine.log: ' + (log.split('\n').find((l) => l.includes('Backed up')) ?? log.slice(-600)))
  console.log('    told the user: ' + (said().trim() || 'nothing'))
  writeFileSync(join(out, `${chats}-timeline.txt`), [`${chats} chats, ${files} files, ${(bytes / 2 ** 20).toFixed(1)} MB`, ...Object.entries(marks).map(([k, v]) => `${v.toFixed(1)} s  ${k}`), '', ...timeline, '', log].join('\n'))
  try { p?.close() } catch { /* gone */ }
  w.kill()
  await stopEngine(join(run, 'savrion-engine.exe'))
}
if (setup) {
  assert(marks['the backup screen shows'] !== undefined, 'the backup screen never showed')
  assert(marks['a chat opens'] !== undefined, 'no chat opened')
  assert(timeline.some((l) => /backup screen \(.*\d+%/.test(l)), 'the backup screen showed no progress')
  assert(!timeline.some((l) => /can’t be shown/.test(l)), 'the page crashed')
}
const listed = marks['the chats are listed'] ?? null
console.log(`ok  first start of the new version with ${chats} chats: ${listed !== null ? `listed after ${listed.toFixed(1)} s` : `the engine listened after ${marks['the engine listens'].toFixed(1)} s (page not reachable)`}`)
