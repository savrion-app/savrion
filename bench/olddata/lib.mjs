// What every part of the old-data test shares: the programs of a version, an engine of it with the pretend agent on a folder of
// its own, and a photo of everything that this engine tells and that is on the disk.
import { execFileSync, spawn } from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import { appendFileSync, chmodSync, closeSync, existsSync, lstatSync, mkdirSync, openSync, readdirSync, readFileSync, readlinkSync, writeFileSync } from 'node:fs'
import { createConnection } from 'node:net'
import { delimiter, dirname, join, resolve } from 'node:path'

export const windows = process.platform === 'win32', mac = process.platform === 'darwin', exe = windows ? '.exe' : ''
export const root = resolve(import.meta.dirname, '../..'), OUT = process.env.OLD_OUT ?? join(root, 'out')
export const PROGRAMS = process.env.OLD_PROGRAMS ?? join(root, 'out-programs')
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
export const sum = (bytes) => createHash('sha256').update(bytes).digest('hex')
export const id = () => randomUUID().replaceAll('-', '')
mkdirSync(OUT, { recursive: true })

/// Said on the screen and on the page of the run at GitHub.
export function say(text) {
  console.log(text)
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `- ${process.platform}: ${text}\n`)
}
export const until = async (f, what, ms = 60_000) => { for (const t = Date.now(); ; await sleep(20)) { const v = await f(); if (v) return v; if (Date.now() - t > ms) throw new Error('Waited too long for: ' + (typeof what === 'function' ? what() : what)) } }

/// Nothing of this computer's own: no Git settings, no agents, no home folder.
export function surroundings(top) {
  const home = join(top, 'home'); mkdirSync(home, { recursive: true })
  const system = windows
    ? [join(process.env.SystemRoot, 'System32'), process.env.SystemRoot, join(process.env.SystemRoot, 'System32/WindowsPowerShell/v1.0'), dirname(execFileSync('where.exe', ['git'], { encoding: 'utf8', windowsHide: true }).split(/\r?\n/).find((l) => /cmd\\git\.exe$/i.test(l)) ?? 'C:/Program Files/Git/cmd/git.exe')]
    : ['/usr/local/bin', '/opt/homebrew/bin', '/usr/bin', '/bin', '/usr/sbin', '/sbin']
  const env = {
    PATH: [...system, dirname(process.execPath)].join(delimiter), HOME: home, TMPDIR: top, SAVRION_FAKE_SPEED: '40', SAVRION_POS: '-6000,60',
    GIT_CONFIG_GLOBAL: join(top, 'no-git-settings'), GIT_CONFIG_NOSYSTEM: '1', GIT_TERMINAL_PROMPT: '0',
    // What the engine takes for the own skills and tool servers of the user, as its own tests do.
    SAVRION_PLUGS_CLAUDE: join(home, '.claude'), SAVRION_PLUGS_CODEX: join(home, '.codex'),
  }
  if (windows) for (const k of ['SystemRoot', 'windir', 'ComSpec', 'PATHEXT', 'SystemDrive', 'NUMBER_OF_PROCESSORS', 'PROCESSOR_ARCHITECTURE']) if (process.env[k]) env[k] = process.env[k]
  if (windows) Object.assign(env, { USERPROFILE: home, APPDATA: join(home, 'AppData/Roaming'), LOCALAPPDATA: join(home, 'AppData/Local'), TEMP: top, TMP: top })
  return env
}
export function git(dir, ...a) {
  return execFileSync('git', ['-c', 'core.longpaths=true', '-c', 'core.autocrlf=false', '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid', '-C', dir, ...a],
    { windowsHide: true, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: join(dir, '..', 'no-git-settings') } }).trim()
}

/// One engine of version `v` on the folder `data`, and a window of ours that talks to it. Frames as in crates/engine/src/frame.rs.
export class Engine {
  constructor(v, data, top, env = {}) { Object.assign(this, { v, data, top, env, exe: join(PROGRAMS, v, 'savrion-engine' + exe), n: 0, waits: new Map(), world: null, tasks: new Map(), projects: new Map(), autos: new Map(), changes: [], ended: null }) }
  /// Only starts the program. `code`: how it ended.
  run(...args) {
    this.log = join(process.env.OLD_MOUNT || process.env.OLD_TOP ? OUT : this.top, `engine-says-${this.v}.txt`); // Not on the disk that is full.
    const fd = openSync(this.log, 'a')
    this.ended = null
    this.child = spawn(this.exe, args.length ? args : ['--fake', '--idle', '600'], { cwd: this.top, windowsHide: true, stdio: ['ignore', fd, fd], env: { ...surroundings(this.top), SAVRION_DATA: this.data, ...this.env } }); closeSync(fd)
    this.over = new Promise((r) => { this.child.once('error', (e) => { this.ended = e.message; r(e.message) }); this.child.once('exit', (code, signal) => { this.ended = code ?? signal; r(this.ended) }) })
    return this
  }
  /// Until it lets us in. A left address of a killed engine doesn't answer.
  async enter(ms = 60_000) {
    for (const from = Date.now(); ; await sleep(15)) {
      if (this.ended !== null) throw new Error(`The engine of ${this.v} ended with ${this.ended}: ${this.says()}`)
      if (Date.now() - from > ms) throw new Error(`The engine of ${this.v} doesn't answer: ${this.says()}`)
      let name, secret
      try { [name, secret] = readFileSync(join(this.data, 'engine.address'), 'utf8').split('\n') } catch { continue }
      if (!secret) continue
      const socket = await new Promise((r) => { const s = createConnection(name); s.once('connect', () => r(s)); s.once('error', () => r(null)) })
      if (!socket) continue
      this.hear(socket)
      try { await this.ask('hello', { v: 2, secret }, 5000) } catch { socket.destroy(); continue }
      await until(() => this.world || this.ended !== null, 'the first list'); if (!this.world) continue
      this.took = Date.now() - from
      return this
    }
  }
  open(ms) { return this.run().enter(ms) }
  hear(socket) {
    this.socket = socket; this.world = null; this.tasks.clear(); this.projects.clear(); this.autos.clear(); let parts = [], have = 0
    socket.on('error', () => {}); socket.on('close', () => { for (const w of this.waits.values()) w.no(new Error('the engine closed the line')); this.waits.clear() })
    socket.on('data', (d) => {
      parts.push(d); have += d.length
      while (have >= 4) {
        let all = parts.length > 1 ? Buffer.concat(parts) : parts[0]; parts = [all]
        const size = all.readUInt32LE(0); if (have < 4 + size) break
        const json = all.subarray(4, 4 + size).toString(); parts = [all.subarray(4 + size)]; have -= 4 + size
        this.take(JSON.parse(json))
      }
    })
  }
  take(m) {
    if (m.t === 'reply') { const w = this.waits.get(m.id); this.waits.delete(m.id); if (w) m.result.ok !== undefined ? w.yes(m.result.ok) : w.no(Object.assign(new Error(`${w.cmd}: ${m.result.err.text} ${m.result.err.detail ?? ''}`), { problem: m.result.err })) }
    else if (m.t === 'snapshot') { const s = (this.world = m.snapshot); for (const t of s.tasks) this.tasks.set(t.id, t); for (const p of s.projects) this.projects.set(p.id, p); for (const a of s.autos) this.autos.set(a.id, a) }
    else if (m.t === 'changes') for (const c of m.changes) {
      this.heard = Date.now(); if (c.is === 'task') this.tasks.set(c.task.id, c.task); else if (c.is === 'task_gone') this.tasks.delete(c.id)
      else if (c.is === 'project') this.projects.set(c.project.id, c.project); else if (c.is === 'project_gone') this.projects.delete(c.id)
      else if (c.is === 'auto') this.autos.set(c.auto.id, c.auto); else if (c.is === 'auto_gone') this.autos.delete(c.id)
      else if (c.is === 'allowed') this.world.allowed = c.rules ?? c.allowed; else if (c.is === 'caps') this.world.caps = c.caps
      this.changes.push(c); if (this.changes.length > 5000) this.changes.splice(0, 2500)
    }
  }
  ask(cmd, args = {}, ms = 60_000) {
    const n = ++this.n, body = Buffer.from(JSON.stringify({ id: n, cmd, args })), size = Buffer.alloc(4); size.writeUInt32LE(body.length)
    return new Promise((yes, no) => {
      const clock = setTimeout(() => { this.waits.delete(n); no(new Error(`${cmd}: no answer in ${ms} ms`)) }, ms)
      this.waits.set(n, { cmd, yes: (v) => { clearTimeout(clock); yes(v) }, no: (e) => { clearTimeout(clock); no(e) } }); this.socket.write(Buffer.concat([size, body]))
    })
  }
  state(task, ...states) { return until(() => { const t = this.tasks.get(task); return t && states.includes(t.state) && t }, () => `${states.join(' or ')} for ${this.tasks.get(task)?.title} (it is ${this.tasks.get(task)?.state})`) }
  /// The whole chat, oldest first.
  async chat(chat) {
    let all = [], before = null
    for (;;) { const r = await this.ask('chat.read', { chat, before, limit: 200 }); all = [...r.events, ...all]; if (!r.more || !r.events.length) return all; before = r.events[0].seq }
  }
  kill() { try { this.child?.kill('SIGKILL') } catch { /* gone */ } this.socket?.destroy(); return this.over }
  /// As Quit does. What still works is waited for.
  async stop() {
    for (const from = Date.now(); ; await sleep(100)) {
      try { await this.ask('engine.stop'); break } catch (e) { if (this.ended !== null) break; if (Date.now() - from > 40_000) throw new Error(`The engine of ${this.v} doesn't stop: ${e.message}`) }
    }
    this.socket.destroy(); const code = await Promise.race([this.over, sleep(40_000).then(() => 'never')])
    if (code !== 0) { const why = this.says(); await this.kill(); throw new Error(`The engine of ${this.v} ended with ${code}: ${why}`) }
  }
  says() { let t = ''; for (const f of [this.log, join(this.data, 'engine.log')]) try { t += readFileSync(f, 'utf8').slice(-1500) } catch { /* nothing */ } return t }
}

/// The hash of every file below `dir`, and where links go. `skip(path)`: not this one.
export function files(dir, skip = () => false) {
  const all = {}
  const walk = (at, rel) => {
    let names; try { names = readdirSync(at) } catch (e) { all[rel + '/'] = `can't be read: ${e.code}`; return }
    for (const n of names) {
      const path = join(at, n), r = rel ? `${rel}/${n}` : n; if (skip(r)) continue
      try {
        const m = lstatSync(path)
        if (m.isSymbolicLink()) all[r] = 'link to ' + readlinkSync(path)
        else if (m.isDirectory()) { all[r + '/'] = 'folder'; walk(path, r) } else if (m.isFile()) all[r] = `${m.size} ${sum(readFileSync(path))}${!windows && m.mode & 0o100 ? ' program' : ''}`
      } catch (e) { all[r] = `can't be read: ${e.code}` }
    }
  }
  walk(dir, ''); return all
}

const quiet = async (f) => { try { return await f() } catch (e) { return { refused: e.problem ? { kind: e.problem.kind, text: e.problem.text } : e.message } } }
/// Everything of an engine that a user can see or that it keeps, asked piece by piece. `words`: for the search in all chats.
export async function photo(e, words = []) {
  // The check of the chats goes on beside the start.
  const p = { projects: {}, tasks: {}, chats: {}, outputs: {}, files: {}, autos: {}, runs: {}, more: {}, search: {} }
  for (const [k, v] of e.projects) {
    p.projects[k] = { ...v, checks: await quiet(() => e.ask('project.checks', { project: k })), setup: await quiet(() => e.ask('project.setup', { project: k })), plugins: await quiet(() => e.ask('plugins.read', { project: k })), brought: await quiet(() => e.ask('brought.read', { project: k })) }
  }
  for (const [k, t] of e.tasks) {
    p.tasks[k] = structuredClone(t)
    for (const chat of [t.chat, ...(t.kept ?? []).map((x) => x.id)]) {
      const events = await quiet(() => e.chat(chat)); p.chats[chat] = events
      if (Array.isArray(events)) for (const v of events) {
        if (v.data?.full) { const o = await quiet(() => e.ask('chat.output', { chat, full: v.data.full })); p.outputs[`${chat} ${v.data.full}`] = o.text === undefined ? o : `${o.text.length} ${sum(o.text)}` }
        for (const f of v.data?.files ?? []) if (typeof f === 'string' && f.startsWith(e.data)) p.outputs[f] = existsSync(f) ? sum(readFileSync(f)) : 'gone'
      }
    }
    for (const q of t.queue) for (const f of q.files) p.outputs[f] = existsSync(f) ? sum(readFileSync(f)) : 'gone'
    if (!t.deleted) {
      const changed = await quiet(() => e.ask('task.files', { task: k })); const diffs = {}
      for (const f of changed.files ?? []) diffs[f.path] = await quiet(() => e.ask('task.diff', { task: k, file: f.path }))
      p.files[k] = { changed: changed.files ?? changed, diffs, tree: await quiet(() => e.ask('task.tree', { task: k, folder: '' })) }
      if (changed.files) await quiet(() => e.ask('task.tree.close', { task: k, folder: '' }))
    }
    p.more[`subagents ${k}`] = await quiet(() => e.ask('subagents.read', { task: k }))
  }
  for (const [k, a] of e.autos) { p.autos[k] = a; p.runs[k] = await quiet(() => e.ask('auto.runs', { id: k, before: null, limit: 100 })) }
  p.allowed = e.world.allowed; p.caps = e.world.caps
  for (const [name, cmd, args] of [['rules', 'rules.read'], ['away', 'away.read'], ['awake', 'awake.read'], ['held', 'held.read'], ['usage', 'usage.read', { days: 30 }], ['plugins', 'plugins.read', { project: null }]]) p.more[name] = await quiet(() => e.ask(cmd, args ?? {}))
  // In an order of its own each time.
  if (p.more.usage?.rows) p.more.usage.rows = Object.fromEntries(p.more.usage.rows.map((r) => [`${r.task} ${r.agent} ${r.model} ${r.hour}`, r]).sort(([a], [b]) => (a < b ? -1 : 1)))
  p.more.agents = (await quiet(() => e.ask('agents.check'))).agents ?? e.world.agents
  for (const w of words) p.search[w] = await quiet(() => e.ask('said.find', { text: w, limit: 50 }))
  return p
}

/// Every place where two things differ: `{ at, was, is }`. Lists are compared by place, or by `id` when all of them have one.
export function differ(was, is, at = '', out = []) {
  if (was === is) return out
  const kind = (x) => (Array.isArray(x) ? 'list' : x === null ? 'null' : typeof x)
  if (kind(was) !== kind(is) || !['list', 'object'].includes(kind(was))) { out.push({ at, was, is }); return out }
  const named = (l) => Array.isArray(l) && l.length && l.every((x) => x && typeof x === 'object' && (x.id ?? x.seq) !== undefined)
  const map = (x) => (named(x) ? Object.fromEntries(x.map((v) => [v.id ?? v.seq, v])) : x)
  const [a, b] = named(was) && (named(is) || !is.length) || named(is) && !was.length ? [map(was), map(is)] : [was, is]
  for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) differ(a[k], b[k], at ? `${at} / ${k}` : k, out)
  return out
}

/// The program can only be read by who may run it.
export function runnable(dir) { for (const n of ['savrion', 'savrion-engine']) if (existsSync(join(dir, n + exe))) chmodSync(join(dir, n + exe), 0o755) }
/// Makes `to` the same as `from`. What is in both stays the same folder: a planned message looks at that. On Windows also with names and paths that Node itself can't copy on Windows.
/// `running`: without the files that an engine keeps locked.
export function mirror(from, to, running = false) {
  if (windows) { try { execFileSync('robocopy', [from, to, '/MIR', '/IS', '/IT', '/COPY:DAT', '/DCOPY:DAT', '/SL', '/R:3', '/W:1', '/NFL', '/NDL', '/NJH', '/NJS', '/NP', ...(running ? ['/XD', 'holds'] : [])], { stdio: 'pipe', windowsHide: true }) } catch (e) { if (!(e.status < 8)) throw new Error(`robocopy ${e.status}: ${e.stdout}`) } } else execFileSync('rsync', ['-rlptI', '--delete', from + '/', to + '/'])
}
export const keep = (name, what) => writeFileSync(join(OUT, name), typeof what === 'string' ? what : JSON.stringify(what, null, 1))
