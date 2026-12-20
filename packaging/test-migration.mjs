// Windows, local builds only. From the repository root:
// node packaging/test-migration.mjs --self-test
// node packaging/test-migration.mjs --run <first-beta build name> <candidate build name>
// Both names refer to direct subfolders of the workspace target or CARGO_TARGET_DIR.
// Exercises the real engine pipe. No desktop, installer, WebView drafts or provider accounts.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cpSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { createConnection } from 'node:net'
import { join, resolve } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'

const target = resolve(process.env.CARGO_TARGET_DIR || fileURLToPath(new URL('../target', import.meta.url)))
const engine = 'savrion-engine.exe'
// SHA-256 of savrion-engine.exe from the first Windows beta build.
const baseline = '2be3e964349a39c4b7008c4b56d0509d58d4552d988db0817a76e2b1a7df0e00'
const hash = bytes => createHash('sha256').update(bytes).digest('hex')
function builds(args) {
  assert(process.platform === 'win32' && args.length === 3 && args[0] === '--run',
    'Use --self-test or --run <first-beta build name> <candidate build name> on Windows')
  const names = args.slice(1)
  for (const name of names) assert(/^[a-z0-9][a-z0-9_-]*$/i.test(name), 'Use build names only')
  assert(names[0].toLowerCase() !== names[1].toLowerCase(), 'Use two different builds')
  return names
}
function plain(path) {
  assert.equal(realpathSync.native(path).toLowerCase(), path.toLowerCase(), 'Unexpected path redirection')
  const info = lstatSync(path)
  assert(!info.isSymbolicLink())
  return info
}
function checkEngine(bytes) {
  assert.equal(bytes.toString('ascii', 0, 2), 'MZ')
  const pe = bytes.readUInt32LE(60)
  assert.equal(bytes.readUInt32LE(pe), 0x4550)
  assert.equal(bytes.readUInt16LE(pe + 4), 0x8664)
  for (const flag of ['engine.lock', 'engine.address', 'SAVRION_FAKE_SPEED', 'SAVRION_FAKE_LIMITS'])
    assert(bytes.includes(flag), 'Expected a Windows Savrion engine')
}
function version({ format, by }, want) {
  assert.equal(format, want, 'Wrong data format or swapped builds')
  assert(typeof by === 'string' && /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(by))
  const [major, minor, patch] = by.split('.').map(Number)
  if (want === 1) assert.equal(by, '0.1.0')
  else assert(major > 0 || minor > 1 || (minor === 1 && patch > 0), 'Increase the candidate version first')
  return by
}
function checkAddress(address) {
  const [pipe, secret, end, ...extra] = address.split('\n')
  assert(/^\\\\\.\\pipe\\savrion-[a-f0-9]{32}$/.test(pipe) && /^[a-f0-9]{32}$/.test(secret) &&
    end === '' && !extra.length, 'Unexpected test pipe')
  return { pipe, secret }
}

// Frames are the same as crates/engine/src/frame.rs. One request at a time.
function client(socket) {
  let buffer = Buffer.alloc(0), id = 0
  const stream = socket[Symbol.asyncIterator]()
  async function take(n) {
    while (buffer.length < n) {
      const { done, value } = await stream.next()
      assert(!done, 'Engine disconnected')
      buffer = Buffer.concat([buffer, value])
    }
    const bytes = buffer.subarray(0, n)
    buffer = buffer.subarray(n)
    return bytes
  }
  async function next() {
    const n = (await take(4)).readUInt32LE()
    assert(n > 0 && n < 16 * 1024 * 1024)
    return JSON.parse((await take(n)).toString())
  }
  async function ask(cmd, args = {}) {
    const body = Buffer.from(JSON.stringify({ id: ++id, cmd, args }))
    const size = Buffer.alloc(4)
    size.writeUInt32LE(body.length)
    socket.write(Buffer.concat([size, body]))
    for (;;) {
      const msg = await next()
      if (msg.t === 'changes') continue
      assert(msg.t === 'reply' && msg.id === id && msg.result.ok, 'Failed request ' + cmd)
      return msg.result.ok
    }
  }
  return { ask, next }
}

function hashes(data) {
  const saved = {}
  function walk(dir) {
    for (const name of readdirSync(join(data, dir))) {
      const rel = join(dir, name), path = join(data, rel), info = plain(path)
      if (info.isDirectory()) walk(rel)
      else {
        assert(info.isFile() && info.nlink === 1)
        if (rel !== 'engine.log') saved[rel] = hash(readFileSync(path))
      }
    }
  }
  walk('')
  return saved
}
function clone(data, to) {
  const before = hashes(data)
  assert(!existsSync(to))
  cpSync(data, to, { recursive: true, errorOnExist: true, force: false })
  assert.deepEqual(hashes(to), before)
}

async function session({ binary, v }, data, visit, refusedBy) {
  const address = join(data, 'engine.address')
  assert(plain(data).isDirectory() && !existsSync(address))
  const home = join(data, 'sandbox')
  mkdirSync(home, { recursive: true })
  const root = process.env.SystemRoot
  const child = spawn(binary, ['--fake', '--idle', '30'], {
    cwd: home, windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'],
    env: {
      SystemRoot: root, WINDIR: root, PATH: join(root, 'System32'),
      HOME: home, USERPROFILE: home, APPDATA: home, LOCALAPPDATA: home, TEMP: home, TMP: home,
      SAVRION_DATA: data, SAVRION_POS: '-6000,60', SAVRION_FAKE_SPEED: '50',
      GIT_CONFIG_GLOBAL: join(home, 'no-git-config'), GIT_CONFIG_NOSYSTEM: '1', GIT_TERMINAL_PROMPT: '0',
    },
  })
  let socket, closed = false, stderr = ''
  child.stderr.setEncoding('utf8').on('data', chunk => { stderr = (stderr + chunk).slice(-4096) })
  const ended = new Promise(resolve => {
    child.once('error', () => resolve(-1))
    child.once('close', code => { closed = true; resolve(code) })
  })
  const stop = () => {
    socket?.destroy()
    if (!closed && child.pid && child.exitCode === null) child.kill()
  }
  const timer = setTimeout(stop, 30000)
  try {
    if (refusedBy) {
      assert.equal(await ended, 1)
      assert(stderr.includes('Your chats were last used by Savrion ' + refusedBy))
      return
    }
    while (!existsSync(address)) {
      assert(!closed, 'Engine exited before opening the test pipe')
      await sleep(30)
    }
    const mark = () => version(JSON.parse(readFileSync(join(data, 'format.json'), 'utf8')), v)
    const by = mark()
    assert(plain(address).isFile())
    const { pipe, secret } = checkAddress(readFileSync(address, 'utf8'))
    socket = createConnection(pipe)
    const { ask, next } = client(socket)
    assert.equal((await ask('hello', { v, secret })).is, 'done')
    const { snapshot } = await next()
    await visit(ask, snapshot.tasks)
    while ((await ask('engine.calm')).calm.works.length) await sleep(40)
    assert.equal((await ask('engine.stop')).is, 'done')
    assert.equal(await ended, 0)
    assert(!existsSync(address))
    assert.equal(mark(), by)
    return by
  } finally {
    clearTimeout(timer)
    stop()
    await ended
  }
}

const start = { project: '', agent: 'fake', files: [], setting: 'ask_me', works: 'alone', account: '' }
async function chat(ask, task, expected) {
  const until = Date.now() + 12000
  for (;;) {
    const { events, more } = await ask('chat.read', { chat: task.chat, limit: 100 })
    assert.equal(more, false)
    const messages = type => events.filter(e => e.type === type).map(e => e.data.text)
    if (expected && !events.some(e => e.type === 'turn.done')) {
      assert(Date.now() < until, 'Pretend agent did not finish')
      await sleep(40)
      continue
    }
    assert.deepEqual(messages('message.user'), expected ? ['say: ' + expected] : [])
    assert.deepEqual(messages('message.agent'), expected ? [expected] : [])
    return events
  }
}
function find(tasks, original) {
  const item = tasks.find(t => t.id === original.id)
  assert(item)
  for (const field of ['chat', 'project', 'agent', 'account', 'works', 'setting']) assert.equal(item[field], original[field])
  return item
}
async function exercise(top, beta, candidate) {
  const folder = name => { const path = join(top, name); mkdirSync(path); return path }
  const empty = async (_, tasks) => assert.equal(tasks.length, 0)
  await session(beta, folder('probe1'), empty)
  const by = await session(candidate, folder('probe2'), empty)
  const data = folder('upgrade'), before = join(top, 'before'), refusal = join(top, 'refusal')
  let original, events, scheduled, pending
  const later = Date.now() + 86400000
  await session(beta, data, async ask => {
    const { task } = await ask('task.start', { ...start, text: 'say: Saved reply' })
    events = await chat(ask, task, 'Saved reply')
    const held = { text: 'Wait for tomorrow', files: [], when: 'when_done', until: new Date(later).toISOString() }
    original = (await ask('task.send', { task: task.id, ...held })).task
    assert.equal(original.queue.length, 1)
    for (const key of Object.keys(held)) assert.deepEqual(original.queue[0][key], held[key])
  })
  clone(data, before)
  const prior = hashes(before)
  async function retained(ask, tasks) {
    const t = find(tasks, original)
    assert.deepEqual(t.queue, original.queue)
    assert.deepEqual(await chat(ask, t, 'Saved reply'), events)
  }
  await session(candidate, data, async (ask, tasks) => {
    await retained(ask, tasks)
    scheduled = (await ask('task.schedule', { ...start, at: later, text: 'say: First draft' })).task
    // Editing makes the fake agent's scheduled message require review.
    await ask('queue.edit', { task: scheduled.id, queued: scheduled.queue[0].id, text: 'say: Approved reply' })
  })
  async function review(ask, tasks) {
    await retained(ask, tasks)
    const t = find(tasks, scheduled)
    assert.equal(t.queue.length, 1)
    const q = t.queue[0]
    assert.equal(q.text, 'say: Approved reply')
    assert(q.schedule.review && q.schedule.at === later && q.schedule.revision)
    assert.notEqual(q.schedule.revision, scheduled.queue[0].schedule.revision)
    await chat(ask, t, null)
    if (pending) assert.deepEqual(q, pending)
    pending = q
  }
  await session(candidate, data, review)
  clone(data, refusal)
  const saved = hashes(refusal)
  await session(beta, refusal, null, by)
  assert.deepEqual(hashes(refusal), saved)
  await session(candidate, refusal, async (ask, tasks) => {
    await review(ask, tasks)
    await ask('queue.approve', { task: scheduled.id, queued: pending.id, revision: pending.schedule.revision })
    await chat(ask, scheduled, 'Approved reply')
  })
  await session(candidate, refusal, async (ask, tasks) => {
    await retained(ask, tasks)
    assert.deepEqual(find(tasks, scheduled).queue, [])
    await chat(ask, scheduled, 'Approved reply')
  })
  const rollback = join(top, 'rollback')
  clone(before, rollback)
  await session(beta, rollback, retained)
  assert.deepEqual(hashes(before), prior)
  assert.deepEqual(hashes(data), saved)
  // Release the actual 0.1.0 follow-up in its original sandbox, as the Send now
  // button does. The independent 0.1.1 reminder must still require review.
  const held = original.queue[0]
  async function released(ask) {
    const until = Date.now() + 12000
    for (;;) {
      const { events: history, more } = await ask('chat.read', { chat: original.chat, limit: 100 })
      assert.equal(more, false)
      const turns = history.filter(e => e.type === 'turn.done').length
      assert(turns <= 2, 'The saved follow-up ran twice')
      if (turns === 2) {
        assert.deepEqual(history.slice(0, events.length), events)
        const added = history.slice(events.length).filter(e => e.type === 'message.user')
        assert.deepEqual(added.map(e => e.data), [{ id: held.id, text: held.text, files: held.files }])
        return
      }
      assert(Date.now() < until, 'The migrated follow-up did not finish')
      await sleep(40)
    }
  }
  await session(candidate, data, async (ask, tasks) => {
    await review(ask, tasks)
    await ask('queue.hold', { task: original.id, queued: held.id, until: null, limit: null })
    await released(ask)
    await chat(ask, scheduled, null)
  })
  await session(candidate, data, async (ask, tasks) => {
    assert.deepEqual(find(tasks, original).queue, [])
    await released(ask)
    assert.deepEqual(find(tasks, scheduled).queue, [pending])
    await chat(ask, scheduled, null)
  })
  assert.deepEqual(hashes(before), prior)
  console.log('Engine migration and rollback checks passed with 0.1.0 and ' + by)
}

async function run(names) {
  assert(plain(target).isDirectory())
  const bytes = names.map(name => {
    const path = join(target, name, engine)
    assert(plain(path).isFile())
    const contents = readFileSync(path)
    checkEngine(contents)
    return contents
  })
  assert.equal(hash(bytes[0]), baseline, 'Expected the original first-beta Windows engine first')
  assert.notEqual(hash(bytes[1]), baseline, 'Identical builds')
  const top = mkdtempSync(join(target, 'migration-'))
  try {
    const copies = bytes.map((contents, i) => {
      const dir = join(top, 'bin' + i), binary = join(dir, engine)
      mkdirSync(dir)
      writeFileSync(binary, contents, { flag: 'wx' })
      return { binary, v: i + 1 }
    })
    await exercise(top, ...copies)
  } finally {
    assert(plain(top).isDirectory())
    rmSync(top, { recursive: true, maxRetries: 5 })
  }
}
function guards() {
  for (const bad of ['../first-beta', 'C:\\profile', 'savrion.exe', 'FIRST-BETA', '--profile'])
    assert.throws(() => builds(['--run', 'first-beta', bad]))
  assert.throws(() => builds(['--run', 'first-beta', 'next', '--data']))
  assert.throws(() => checkEngine(Buffer.alloc(100)))
  const old = { format: 1, by: '0.1.0' }, next = { format: 2, by: '0.1.1' }
  assert.equal(version(old, 1), old.by)
  assert.equal(version(next, 2), next.by)
  assert.throws(() => version(next, 1))
  assert.throws(() => version(old, 2))
  assert.throws(() => version({ ...next, by: old.by }, 2))
  const sample = 'a'.repeat(32)
  checkAddress('\\\\.\\pipe\\savrion-' + sample + '\n' + sample + '\n')
  assert.throws(() => checkAddress('\\\\other\\pipe\\savrion-' + sample + '\n' + sample + '\n'))
  console.log('Migration guard checks passed. No programs started.')
}
const args = process.argv.slice(2)
if (args.length === 1 && args[0] === '--self-test') guards()
else await run(builds(args))
