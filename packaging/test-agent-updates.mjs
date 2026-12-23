// Real agents that Savrion's real engine updates by itself. ONLY on a clean machine of GitHub: it installs, breaks and removes
// Claude Code and Codex for the user it runs as. Nobody signs in, there is no key, and no message goes to a model.
//
//   cargo build --locked -p engine
//   node packaging/test-agent-updates.mjs target/debug/savrion-engine [npm|own|all]
//
// npm: both from npm. own: both from their own installers. The commands are those of
// https://code.claude.com/docs/en/setup (Install a specific version, Install with npm) and of the installers of
// https://learn.chatgpt.com/docs/codex/cli (CODEX_RELEASE and CODEX_NON_INTERACTIVE stand in the script itself).
import assert from 'node:assert/strict'
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { appendFileSync, chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, statSync, truncateSync, watch, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { connect } from 'node:net'
import { homedir, tmpdir } from 'node:os'
import { delimiter, dirname, join, resolve } from 'node:path'

if (process.env.GITHUB_ACTIONS !== 'true' || process.env.RUNNER_ENVIRONMENT !== 'github-hosted') {
  console.error('This installs and breaks real agents, so it only runs on a machine of GitHub.')
  process.exit(2)
}
// Older, but not older than what Savrion was tried with.
const OLD = { claude: process.env.CLAUDE_OLD ?? '2.1.340', codex: process.env.CODEX_OLD ?? '0.177.4' }
const PACKAGE = { claude: '@anthropic-ai/claude-code', codex: '@openai/codex' }, both = ['claude', 'codex']
const windows = process.platform === 'win32', home = homedir(), engineAt = resolve(process.argv[2] ?? ''), what = process.argv[3] ?? 'all'
assert(existsSync(engineAt) || existsSync(engineAt + '.exe'), 'Build the engine first'); assert(['npm', 'own', 'all'].includes(what))
const LARGE = 5 << 20, EVERY = '3000', top = mkdtempSync(join(realpathSync(tmpdir()), 'savrion-agents-'))
const sleep = (ms) => new Promise((r) => setTimeout(r, ms)), hash = (f) => createHash('sha256').update(readFileSync(f)).digest('hex')
const tidy = (p) => p.replaceAll('\\', '/').replaceAll(home.replaceAll('\\', '/'), '~')
const tell = (text) => { console.log(text); if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `- ${process.platform}: ${text}\n`) }

// Without anything that signs in or turns updates off. The folders of the own installers stand in PATH, as in a new terminal.
const env = { ...process.env }
for (const k of Object.keys(env)) if (/^(ANTHROPIC|OPENAI|CLAUDE|CODEX|DISABLE_)|TOKEN|SECRET|^PSModulePath$/i.test(k)) delete env[k]
const pathKey = Object.keys(env).find((k) => k.toUpperCase() === 'PATH'), ownBins = [join(home, '.local/bin'), ...(windows ? [join(env.LOCALAPPDATA, 'Programs/OpenAI/Codex/bin')] : [])]
// A job in Git Bash puts Git's tar first, which reads C: as another computer. A user's PATH starts with Windows' own.
env[pathKey] = [...ownBins, ...(windows ? [join(process.env.SystemRoot, 'System32')] : []), env[pathKey]].join(delimiter)

const run = (line, more = {}) => {
  const r = spawnSync(line, { shell: true, encoding: 'utf8', windowsHide: true, timeout: 300_000, env, cwd: top, stdio: ['ignore', 'pipe', 'pipe'], ...more })
  if (r.status !== 0) throw new Error(`${line}\n${r.error ?? ''}${r.stdout}${r.stderr}`)
  return r.stdout.trim()
}
const version = (a) => /\d+\.\d+\.\d+/.exec(run(`${a} --version`))[0]
const newer = (a, b) => { const [x, y] = [a, b].map((v) => v.split('.').map(Number)), i = x.findIndex((n, i) => n !== y[i]); return i >= 0 && x[i] > y[i] }
const until = async (f, name, ms) => { for (const s = Date.now(); ; await sleep(250)) { const v = await f(); if (v) return v; if (Date.now() - s > ms) throw new Error(`Waited too long for: ${name}`) } }
const read = (f) => { try { return JSON.parse(readFileSync(f, 'utf8')) } catch { return null } }

// ---------- how they are installed

const npmRoot = run('npm root -g'), npmCli = [join(dirname(process.execPath), 'node_modules/npm/bin/npm-cli.js'), join(dirname(process.execPath), '../lib/node_modules/npm/bin/npm-cli.js')].find(existsSync)
const install = {
  npm: () => { run(`npm install -g ${both.map((a) => `${PACKAGE[a]}@${OLD[a]}`).join(' ')} --no-audit --no-fund`) },
  own: () => {
    const codex = { ...env, CODEX_RELEASE: OLD.codex, CODEX_NON_INTERACTIVE: '1' }
    if (windows) {
      const ps = (script, e) => execFileSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', script], { windowsHide: true, timeout: 300_000, env: e, cwd: top, stdio: ['ignore', 'inherit', 'inherit'] })
      ps(`& ([scriptblock]::Create((irm https://claude.ai/install.ps1))) ${OLD.claude}`, env)
      ps('irm https://chatgpt.com/codex/install.ps1 | iex', codex)
    } else {
      run(`curl -fsSL https://claude.ai/install.sh | bash -s ${OLD.claude}`)
      run('curl -fsSL https://chatgpt.com/codex/install.sh | sh', { env: codex })
    }
    // A newer one that is still here from an earlier step would not be downloaded again.
    const versions = join(home, '.local/share/claude/versions')
    if (existsSync(versions)) for (const v of readdirSync(versions)) if (!v.startsWith(OLD.claude)) rmSync(join(versions, v), { recursive: true })
    rmSync(join(home, '.cache/claude'), { recursive: true, force: true })
  },
}
const exeOf = (a) => join(a === 'codex' && windows ? ownBins[1] : ownBins[0], windows ? `${a}.exe` : a)
const walk = (d) => readdirSync(d, { withFileTypes: true }).flatMap((f) => (f.isDirectory() ? walk(join(d, f.name)) : f.isFile() ? [join(d, f.name)] : []))
/// The programs of an agent themselves: the large files.
const programs = (how, a) => (how === 'npm' ? walk(join(npmRoot, PACKAGE[a])) : a === 'claude' ? [realpathSync(exeOf(a))] : walk(dirname(realpathSync(exeOf(a))))).filter((f) => statSync(f).size > LARGE)

// ---------- the engine and what is around it

const alive = new Set()
const end = async (p) => {
  if (!alive.delete(p)) return
  const gone = p.exitCode !== null || p.signalCode !== null ? null : new Promise((r) => p.once('exit', r))
  if (windows) spawnSync('taskkill', ['/PID', String(p.pid), '/T', '/F'], { windowsHide: true }); else try { process.kill(p.detached ? -p.pid : p.pid, 'SIGKILL') } catch { /* gone already */ }
  await gone
}
const begin = (file, args, o) => { const p = spawn(file, args, { windowsHide: true, cwd: top, ...o }); p.detached = o.detached; p.on('error', (e) => console.error(String(e))); alive.add(p); return p }

/// The real engine with its own data, a short clock and a window that is open.
async function start(name, more = {}) {
  const data = join(top, name)
  if (!existsSync(data)) mkdirSync(data, { mode: 0o700 })
  rmSync(join(data, 'engine.address'), { force: true })
  const p = begin(engineAt, ['--idle', '1200'], { env: { ...env, SAVRION_DATA: data, SAVRION_AGENTS_EVERY: EVERY, ...more }, stdio: ['ignore', 'inherit', 'inherit'] })
  const [address, secret] = (await until(() => { try { const t = readFileSync(join(data, 'engine.address'), 'utf8'); return t.split('\n').length > 2 && t } catch { return null } }, 'the engine', 60_000)).split('\n')
  const socket = connect(address); socket.on('error', () => {}); socket.on('data', () => {})
  const body = Buffer.from(JSON.stringify({ id: 1, cmd: 'hello', args: { v: 2, secret } })), size = Buffer.alloc(4); size.writeUInt32LE(body.length); socket.write(Buffer.concat([size, body]))
  const kept = () => read(join(data, 'agents-new.json')), one = (a) => kept()?.agents.find((x) => x.agent === a)
  return { p, data, one, copy: (a) => join(data, 'before-update', a), stop: async () => { socket.destroy(); await end(p) } }
}

/// What the agent of a user is while it waits for a message: it lives as long as its input is open. Nothing is sent.
function user(a) {
  const line = a === 'claude' ? 'claude -p --input-format=stream-json --output-format=stream-json --verbose' : 'codex app-server'
  return begin(line, [], { shell: true, detached: !windows, stdio: ['pipe', 'ignore', 'ignore'], env: { ...env, DISABLE_AUTOUPDATER: '1' } })
}

/// Everything over https goes through here. `after`: so many bytes come through, and then the line is cut, or with `hang` silent.
async function proxy(after, hang) {
  const seen = { cut: [], sockets: new Set() }
  const server = createServer((_, a) => a.writeHead(405).end()).on('connect', (q, from, head) => {
    const [host, port] = q.url.split(':'), to = connect(Number(port) || 443, host, () => { from.write('HTTP/1.1 200 OK\r\n\r\n'); to.write(head); from.pipe(to) })
    let came = 0, cut = false
    for (const s of [from, to]) { seen.sockets.add(s); s.on('error', () => { from.destroy(); to.destroy() }); s.on('close', () => { if (!cut || !hang) { from.destroy(); to.destroy() } }) }
    to.on('data', (d) => {
      if (cut) return
      came += d.length
      if (came > after) { cut = true; seen.cut.push(host); if (!hang) { from.destroy(); to.destroy() } else to.pause(); return }
      from.write(d)
    })
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  const at = `http://127.0.0.1:${server.address().port}`
  return { seen, env: { HTTPS_PROXY: at, https_proxy: at, HTTP_PROXY: at, http_proxy: at, NPM_CONFIG_FETCH_RETRIES: '0' }, close: () => { for (const s of seen.sockets) s.destroy(); server.close() } }
}

// ---------- what is proven

/// Busy waits, then both get newer, and the old one stands whole in the copy meanwhile.
async function good(how) {
  const was = Object.fromEntries(both.map((a) => [a, new Set(programs(how, a).map(hash))]))
  for (const a of both) { assert.equal(version(a), OLD[a]); assert(was[a].size, `${a} has no program`) }
  const users = both.map(user); await sleep(5000)
  for (const u of users) assert.equal(u.exitCode, null, 'the agent of the user ended by itself')
  const e = await start(`${how}-good`)
  await until(() => both.every((a) => e.one(a)?.newest), 'npm said the newest versions', 90_000)
  await sleep(20_000)
  for (const [i, a] of both.entries()) {
    assert.equal(users[i].exitCode, null, `the ${a} of the user ended by itself`); assert.equal(version(a), OLD[a])
    assert(!existsSync(e.copy(a)) && !e.one(a).tried, `${a} was touched while the user had it open`)
  }
  tell(`${how}: a newer version was known, and both waited while the user had them open`)
  const safe = {}
  for (const u of users) await end(u)
  await until(() => {
    for (const a of both) if (!safe[a] && existsSync(join(e.copy(a), 'whole.json'))) try {
      const parts = read(join(e.copy(a), 'whole.json')), large = new Set(walk(e.copy(a)).filter((f) => statSync(f).size > LARGE).map(hash))
      if (large.size) safe[a] = { parts, old: [...was[a]].every((h) => large.has(h)) }
    } catch { /* it is just being removed */ }
    for (const a of both) if (e.one(a)?.trouble) throw new Error(e.one(a).trouble)
    return both.every((a) => e.one(a)?.updated)
  }, 'both are updated', 240_000)
  for (const a of both) {
    const { from, to } = e.one(a).updated, now = version(a)
    assert.equal(from, OLD[a]); assert.equal(now, to); assert(newer(now, OLD[a]), `${a} is ${now}`)
    assert(safe[a]?.old, `the copy of the old ${a} wasn’t seen whole`); assert(!existsSync(e.copy(a)), 'the copy goes afterwards')
    tell(`${how}: ${a} ${from} → ${now}, it starts, and the old one was kept meanwhile`)
    for (const [l, t] of safe[a].parts.links) tell(`${how}: ${a} link ${tidy(l)} → ${tidy(t)}`)
    for (const w of safe[a].parts.whole) tell(`${how}: ${a} part ${tidy(w)}`)
  }
  await e.stop()
}

/// The old one is there and starts, the reason is told, and nothing of ours is left beside it.
async function stays(e, a, name, why) {
  const told = await until(() => { if (e.one(a)?.updated) throw new Error(`${a} was updated after all`); return e.one(a)?.trouble }, `${name}: ${a} says why`, 240_000)
  assert.equal(version(a), OLD[a]); assert.match(told, why); assert(!existsSync(e.copy(a)))
  tell(`${name}: ${a} is still ${OLD[a]} and starts. “${told}”`)
  return told
}
const ours = (d) => { try { return readdirSync(d).filter((f) => f.includes('.savrion-')) } catch { return [] } }

/// npm brings a new version that is no program. It says that all went well, so only starting it shows that.
async function broken() {
  const bin = join(top, 'bin'), wrap = join(bin, 'wrap.mjs'), log = join(bin, 'log'); mkdirSync(bin)
  writeFileSync(wrap, `import { spawnSync } from 'node:child_process'
import { appendFileSync, readdirSync, statSync, truncateSync } from 'node:fs'
import { join } from 'node:path'
const args = process.argv.slice(2); appendFileSync(${JSON.stringify(log)}, 'npm ' + args.join(' ') + '\\n')
const r = spawnSync(process.execPath, [${JSON.stringify(npmCli)}, ...args], { stdio: 'inherit', windowsHide: true })
const walk = (d) => readdirSync(d, { withFileTypes: true }).flatMap((f) => (f.isDirectory() ? walk(join(d, f.name)) : f.isFile() ? [join(d, f.name)] : []))
for (const p of ${JSON.stringify(Object.values(PACKAGE))}) if (r.status === 0 && args.some((a) => a === 'install' || a === 'i') && args.some((a) => a.startsWith(p))) {
  let n = 0; for (const f of walk(join(${JSON.stringify(npmRoot)}, p))) if (statSync(f).size > ${LARGE}) { truncateSync(f, 0); n++ }
  appendFileSync(${JSON.stringify(log)}, p + ' ' + n + '\\n')
}
process.exit(r.status ?? 1)
`)
  if (windows) writeFileSync(join(bin, 'npm.cmd'), `@"${process.execPath}" "${wrap}" %*\r\n`)
  else { writeFileSync(join(bin, 'npm'), `#!/bin/sh\nexec "${process.execPath}" "${wrap}" "$@"\n`); chmodSync(join(bin, 'npm'), 0o755) }
  // Savrion sets the broken one aside under a name with this word while it puts the old one back.
  const back = new Set(), look = (a) => { if (ours(join(npmRoot, dirname(PACKAGE[a]))).length) back.add(a) }
  const eyes = both.map((a) => watch(join(npmRoot, dirname(PACKAGE[a])), (_, name) => { if (name?.includes('.savrion-')) back.add(a) }).on('error', () => {})), clock = setInterval(() => both.forEach(look), 20)
  try {
    const e = await start('npm-broken', { [pathKey]: [bin, env[pathKey]].join(delimiter) }), was = {}
    // `claude update` ended with code 1 here on Windows and Linux, so its reason is another one than that of Codex.
    for (const a of both) was[a] = await stays(e, a, 'npm, a new version that doesn’t start', a === 'claude' ? /stays on/ : /didn’t start/)
    await e.stop()
    const did = readFileSync(log, 'utf8')
    for (const a of both) {
      assert.match(did, new RegExp(`${PACKAGE[a]} [1-9]`), `the new ${a} was really broken`)
      tell(`npm: the broken ${a} was replaced by the old one, ${back.has(a) || /didn’t start/.test(was[a]) ? 'by Savrion' : 'and Savrion wasn’t seen doing it'}`)
    }
    assert(back.has('claude'), 'who put the old claude back?')
  } finally { clearInterval(clock); for (const w of eyes) w.close(); console.log(existsSync(log) ? readFileSync(log, 'utf8') : 'npm was never asked') }
  for (const d of [npmRoot, dirname(npmRoot), join(npmRoot, '@openai'), join(npmRoot, '@anthropic-ai')]) assert.deepEqual(ours(d), [])
}

/// The connection breaks after 3 MB of the new version. npm gets an empty cache, or it takes the new version from there.
async function half(how, agents) {
  const p = await proxy(3 << 20, false), e = await start(`${how}-half`, { ...p.env, NPM_CONFIG_CACHE: join(top, 'empty-cache') })
  for (const a of agents) await stays(e, a, `${how}, a download cut halfway`, /stays on/)
  assert(p.seen.cut.length, 'nothing was cut'); tell(`${how}: cut the connection to ${[...new Set(p.seen.cut)].join(', ')}`)
  await e.stop(); p.close()
}

/// The computer goes off during an update, and what is there then doesn't start. The next start of the engine repairs it.
async function off() {
  const p = await proxy(1 << 20, true), e = await start('own-off', p.env)
  await until(() => existsSync(join(e.copy('claude'), 'whole.json')) && p.seen.cut.length, 'the update hangs halfway', 120_000)
  await e.stop(); p.close(); await sleep(3000)
  assert(existsSync(e.copy('claude')), 'the copy survives'); truncateSync(realpathSync(exeOf('claude')), 0)
  // On Windows this hung for five minutes. Is there a window of Windows about it then?
  const dead = begin('claude --version', [], { shell: true, detached: !windows, env, stdio: ['ignore', 'inherit', 'inherit'] }); await sleep(8000)
  if (dead.exitCode === null) {
    tell('an empty claude neither starts nor says so')
    if (windows) console.log(spawnSync('powershell.exe', ['-NoProfile', '-Command', 'Get-Process | Where-Object MainWindowTitle | ForEach-Object { $_.Name + " | " + $_.MainWindowTitle }; Get-CimInstance Win32_Process | Where-Object ParentProcessId -eq ' + dead.pid + ' | ForEach-Object { "child " + $_.Name }'], { encoding: 'utf8', windowsHide: true, timeout: 60_000 }).stdout)
  } else assert.throws(() => version('claude')) // A shell can take an empty file for a script that ends well.
  await end(dead)
  const again = await start('own-off')
  await stays(again, 'claude', 'own, the computer went off halfway', /cut off/); assert.deepEqual(ours(ownBins[0]), [])
  await again.stop()
}

/// One that fails doesn't hide what the next ones say: each starts with the older ones installed again.
const began = Date.now(), failed = [], step = async (name, f) => {
  const s = Date.now(), took = () => `(${Math.round((Date.now() - s) / 1000)} s)`; console.log(`\n== ${name}`)
  try { await f(); console.log(`ok   ${name} ${took()}`) } catch (e) {
    failed.push(name); console.log(`FAIL ${name} ${took()}\n${e.stack ?? e}`); for (const p of [...alive]) await end(p)
    for (const d of readdirSync(top)) if (existsSync(join(top, d, 'agents-new.json'))) console.log(`-- ${d}/agents-new.json\n${readFileSync(join(top, d, 'agents-new.json'), 'utf8')}`)
    for (const a of both) { const r = spawnSync(`${a} --version`, { shell: true, encoding: 'utf8', env, windowsHide: true, timeout: 30_000 }); console.log(`-- ${a} --version: ${r.status} ${r.stdout}${r.stderr}`) }
  }
}
const clock = setTimeout(() => { console.error('FAIL it took more than 16 minutes'); for (const p of alive) spawnSync(windows ? 'taskkill' : 'kill', windows ? ['/PID', String(p.pid), '/T', '/F'] : ['-9', String(p.pid)]); process.exit(1) }, 16 * 60_000)
try {
  for (const a of both) assert(!existsSync(exeOf(a)), `${a} is here already: this machine isn’t clean`)
  if (what !== 'own') {
    await step('npm: install the older ones', install.npm); tell(`npm keeps its packages in ${tidy(npmRoot)}`)
    await step('npm: busy, then updated', () => good('npm'))
    await step('npm: the older ones again', install.npm)
    await step('npm: a broken new version', broken)
    await step('npm: the older ones once more', install.npm)
    await step('npm: half a download', () => half('npm', both))
    await step('npm: remove', () => run(`npm uninstall -g ${Object.values(PACKAGE).join(' ')}`))
  }
  if (what !== 'npm') {
    await step('own: install the older ones', install.own)
    await step('own: busy, then updated', () => good('own'))
    await step('own: the older ones again', install.own)
    // Codex's installer doesn't have to use the proxy, so only Claude Code counts here.
    await step('own: half a download', () => half('own', ['claude']))
    await step('own: the older ones again', install.own)
    await step('own: off halfway', off)
  }
  tell(`${failed.length ? `FAILED: ${failed.join('; ')}, after` : 'all of it passed in'} ${Math.round((Date.now() - began) / 1000)} seconds`)
  if (failed.length) process.exitCode = 1
} catch (e) {
  console.error(`FAIL ${e.stack ?? e}`); process.exitCode = 1
} finally { clearTimeout(clock); for (const p of [...alive]) await end(p) }
process.exit(process.exitCode ?? 0)
