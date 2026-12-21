// Windows only. Run after test-migration.mjs with the same two target subfolders.
// node packaging/test-window-migration.mjs --run <first-beta build name> <candidate build name>
// Both names refer to direct subfolders of the workspace target or CARGO_TARGET_DIR.
// This tests draft recovery across a forced close, upgrade and restart. No setup or real agents.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import { closeSync, existsSync, lstatSync, mkdirSync, mkdtempSync, openSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'
import { cdp, sleep } from '../ui/test/window/kit.mjs'

const target = resolve(process.env.CARGO_TARGET_DIR || join(import.meta.dirname, '../target'))
const look = resolve(import.meta.dirname, '../ui/test/window/look.py')
const files = ['savrion.exe', 'savrion-engine.exe']
const first = [
  'b769d592cd953de63bdf5db6dbb9b50f7a8b5c23d184a599e7a2cd2f5f854085',
  '2be3e964349a39c4b7008c4b56d0509d58d4552d988db0817a76e2b1a7df0e00',
]
function names(args) {
  assert(args.length === 3 && args[0] === '--run' && args.slice(1).every(n => /^[a-z0-9][a-z0-9_-]*$/i.test(n)) &&
    args[1].toLowerCase() !== args[2].toLowerCase(),
  'Use --self-test or --run <first-beta build name> <candidate build name>')
  return args.slice(1)
}
function plain(path) {
  assert(realpathSync.native(path).toLowerCase() === path.toLowerCase(), 'Refusing a redirected test path')
  const info = lstatSync(path)
  assert(!info.isSymbolicLink())
  return info
}
function pair(name, original) {
  return files.map((file, i) => {
    const path = join(target, name, file)
    assert(plain(path).isFile())
    const bytes = readFileSync(path)
    const sha = createHash('sha256').update(bytes).digest('hex')
    assert.equal(first[i] === sha, original, 'Expected the original Windows pair followed by a newer pair')
    const markers = i ? ['engine.lock', 'SAVRION_FAKE_SPEED'] : ['SAVRION_POS', 'SAVRION_UPDATES', 'WEBVIEW2_USER_DATA_FOLDER']
    assert(['SAVRION_DATA', ...markers].every(s => bytes.includes(s)), 'Missing test isolation support')
    return bytes
  })
}
function checkVersion({ format, by }, want) {
  assert.equal(format, want)
  if (want === 1) assert.equal(by, '0.1.0')
  else {
    assert(/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(by))
    const [major, minor, patch] = by.split('.').map(Number)
    assert(major > 0 || minor > 1 || (minor === 1 && patch > 0), 'Increase the candidate version first')
  }
  return by
}
function verify(env, data) {
  assert(env.SAVRION_DATA === data && env.WEBVIEW2_USER_DATA_FOLDER === join(data, 'webview'))
  assert(env.SAVRION_POS === '-30000,-30000')
  assert(/^http:\/\/127\.0\.0\.1:\d+\/ 0{128} 3600000$/.test(env.SAVRION_UPDATES))
  assert(env.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS === '--remote-debugging-port=0 --disable-background-networking')
  for (const key of ['USERPROFILE', 'HOME', 'APPDATA', 'LOCALAPPDATA', 'TMP', 'TEMP'])
    assert(env[key] === join(data, 'sandbox'))
}
function environment(data, port) {
  const home = join(data, 'sandbox'), root = process.env.SystemRoot
  return {
    SystemRoot: root, WINDIR: root, PATH: join(root, 'System32'),
    USERPROFILE: home, HOME: home, APPDATA: home, LOCALAPPDATA: home, TMP: home, TEMP: home,
    SAVRION_DATA: data, SAVRION_POS: '-30000,-30000', SAVRION_FAKE_SPEED: '50',
    SAVRION_UPDATES: 'http://127.0.0.1:' + port + '/ ' + '0'.repeat(128) + ' 3600000',
    WEBVIEW2_USER_DATA_FOLDER: join(data, 'webview'),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --disable-background-networking',
    GIT_CONFIG_GLOBAL: join(home, 'no-git-config'), GIT_CONFIG_NOSYSTEM: '1', GIT_TERMINAL_PROMPT: '0',
  }
}
const py = (...args) => execFileSync('python', ['-I', ...args], {
  windowsHide: true, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], timeout: 15000,
}).trim()
async function until(f, what) {
  for (const start = Date.now(); ; await sleep(80)) {
    const result = await f()
    if (result) return result
    assert(Date.now() - start < 40000, 'Timed out waiting for ' + what)
  }
}
// Only inspect descendants of the launch we just made. Check the effective profile,
// not only the requested one. Some WebView2 installations override the environment.
const profileCheck = String.raw`
import psutil, sys
from pathlib import Path
app, folder = psutil.Process(int(sys.argv[1])), Path(sys.argv[2]).resolve()
assert Path(app.exe()) == Path(sys.argv[3])
found = False
for p in app.children(recursive=True):
    try:
        if p.name().lower() != 'msedgewebview2.exe': continue
        for arg in p.cmdline():
            if arg.lower().startswith('--user-data-dir='):
                actual = Path(arg.split('=', 1)[1].strip('"')).resolve()
                assert actual in [folder, folder / 'EBWebView']
                found = True
    except psutil.NoSuchProcess: pass
assert found
print('ok')
`
async function visit(top, data, port, bytes, format, test) {
  const bin = join(top, 'bin'), exe = join(bin, files[0])
  const env = environment(data, port)
  verify(env, data)
  const profile = env.WEBVIEW2_USER_DATA_FOLDER
  const dev = join(profile, 'EBWebView', 'DevToolsActivePort')
  const address = join(data, 'engine.address')
  for (const path of [bin, data, profile, env.HOME]) assert(plain(path).isDirectory())
  for (const path of [dev, address]) {
    if (existsSync(path)) {
      assert(plain(path).isFile())
      rmSync(path)
    }
  }
  for (const [i, file] of files.entries()) {
    const path = join(bin, file)
    if (existsSync(path)) {
      assert(plain(path).isFile())
      rmSync(path)
    }
    writeFileSync(path, bytes[i], { flag: 'wx' })
  }
  let page, failed = false
  const child = spawn(exe, ['--fake', '--tray'], { cwd: bin, env, windowsHide: true, stdio: 'ignore' })
  child.once('error', () => { failed = true })
  try {
    const debug = await until(() => {
      assert(!failed && child.exitCode === null, 'Test window exited')
      if (!existsSync(dev) || !existsSync(address)) return false
      assert(plain(dev).isFile() && plain(address).isFile())
      const n = Number(readFileSync(dev, 'utf8').split('\n')[0])
      return Number.isInteger(n) && n > 1023 && n < 65536 && n
    }, 'a new local WebView port and test engine')
    const marker = () => checkVersion(JSON.parse(readFileSync(join(data, 'format.json'), 'utf8')), format)
    const version = marker()
    assert.equal(py('-c', profileCheck, String(child.pid), profile, exe), 'ok')
    page = await cdp(debug, t => /^https?:\/\/tauri\.localhost\/(index\.html)?$/.test(t.url) &&
      t.webSocketDebuggerUrl.startsWith('ws://127.0.0.1:' + debug + '/devtools/page/'))
    // A page that was just reached may not have its Tauri bridge yet.
    await page.until(() => !!window.__TAURI_INTERNALS__?.invoke, 'the Tauri bridge in the page', 30_000)
    assert(await page.run(async path => document.hidden &&
      await window.__TAURI_INTERNALS__.invoke('data_folder') === path, data), 'Window was visible or used a different profile')
    await page.send('Emulation.setFocusEmulationEnabled', { enabled: true })
    await page.until(() => document.querySelectorAll('.box textarea').length === 1 &&
      /Echo|Test agent/.test(document.body.textContent), 'a single pretend-agent composer')
    await test(page)
    assert.equal(page.errors.length, 0)
    assert.equal(marker(), version)
    return version
  } finally {
    page?.close()
    if (child.pid && child.exitCode === null) child.kill()
    await until(() => {
      // look.py only ends copies in this exact generated folder, by process id.
      py(look, 'end', data)
      try {
        for (const file of files) closeSync(openSync(join(bin, file), 'r+'))
        const lock = join(profile, 'EBWebView/Default/Local Storage/leveldb/LOCK')
        if (existsSync(lock)) closeSync(openSync(lock, 'r+'))
        return true
      } catch { return false }
    }, 'test copies to close')
    await sleep(1500)
  }
}
// A value restored by WebView is not authority to read an arbitrary file.
function attachmentPath(data, paths) {
  assert(Array.isArray(paths) && paths.length === 1 && typeof paths[0] === 'string')
  const id = basename(dirname(paths[0]))
  assert(/^[0-9A-HJKMNP-TV-Z]{26}$/.test(id))
  const expected = join(data, 'files', id, 'proof.txt')
  assert(paths[0] === expected, 'Unexpected attachment path')
  return expected
}
async function exercise(top, probe, port, beta, candidate) {
  const fresh = base => {
    const path = join(base, 'data')
    mkdirSync(join(base, 'bin'))
    for (const dir of [path, join(path, 'webview'), join(path, 'sandbox')]) mkdirSync(dir)
    return path
  }
  const blank = async p => assert(await p.run(() => !document.querySelector('.box textarea').value &&
    !document.querySelector('.box .chip') && localStorage.getItem('draft:new:files') === null &&
    localStorage.getItem('draft:new') === null), 'Fresh test profile already contains a draft')
  const version = await visit(probe, fresh(probe), port, candidate, 2, blank)
  const data = fresh(top), text = 'Unsent draft — café\n' + randomUUID()
  const contents = 'Résumé for the upgrade check\n' + randomUUID() + '\n'
  const inspect = async page => {
    await page.until(() => localStorage.getItem('draft:new:destination'), 'the saved destination')
    await page.until(() => {
      const chips = document.querySelectorAll('.box .chip')
      return chips.length === 1 && chips[0].querySelector('.chip-x')?.ariaLabel === 'Remove proof.txt' &&
        !/Reading|Can’t be read/.test(chips[0].textContent) && !!localStorage.getItem('draft:new:files')
    }, 'one saved proof.txt attachment')
    const file = attachmentPath(data, await page.run(() => JSON.parse(localStorage.getItem('draft:new:files'))))
    for (const dir of [data, join(data, 'files'), dirname(file)]) assert(plain(dir).isDirectory())
    const info = plain(file)
    assert(info.isFile() && info.nlink === 1 && info.size === Buffer.byteLength(contents))
    assert(readFileSync(file).equals(Buffer.from(contents)), 'Attachment bytes changed')
    const state = await page.run(expected => {
      const d = JSON.parse(localStorage.getItem('draft:new:destination'))
      if (document.querySelector('.box textarea').value !== expected ||
          JSON.parse(localStorage.getItem('draft:new')) !== expected ||
          !d.fake || d.agent !== 'fake' || d.account !== '' || d.project !== '') return null
      return [d.agent, d.model, d.effort, d.account, d.project]
    }, text)
    assert(state, 'Draft text or destination changed')
    return [...state, file]
  }
  let destination
  await visit(top, data, port, beta, 1, async page => {
    await blank(page)
    await page.run(() => document.querySelector('.box textarea').focus())
    await page.send('Input.insertText', { text })
    await page.until(() => localStorage.getItem('draft:new'), 'the unsent draft')
    // Exercise the beta's real paste handler and file.keep without using the
    // system clipboard, file picker or any file outside the disposable profile.
    assert(await page.run(bytes => {
      const clipboardData = new DataTransfer()
      clipboardData.items.add(new File([bytes], 'proof.txt', { type: 'text/plain' }))
      const paste = new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true })
      document.querySelector('.box textarea').dispatchEvent(paste)
      return paste.defaultPrevented
    }, contents), 'The composer did not accept the generated file')
    destination = await inspect(page)
    await sleep(1500)
  })
  for (const build of [beta, candidate, candidate]) {
    const v = await visit(top, data, port, build, build === beta ? 1 : 2,
      async page => assert.deepEqual(await inspect(page), destination))
    if (build === candidate) assert.equal(v, version)
  }
  console.log('Unsent draft, attachment and destination survived restart and upgrade to ' + version)
}
function localFolder(path) {
  const profile = resolve(process.env.LOCALAPPDATA, 'Savrion').toLowerCase()
  assert(/^[a-z]:\\/i.test(path) && path.toLowerCase() !== profile && !path.toLowerCase().startsWith(profile + '\\'))
  assert(plain(path).isDirectory())
}
async function run([old, next]) {
  assert(process.platform === 'win32' && typeof WebSocket === 'function')
  localFolder(target)
  const beta = pair(old, true), candidate = pair(next, false)
  const temp = resolve(tmpdir())
  localFolder(temp)
  assert(py('-c', 'import psutil,tempfile; print(tempfile.gettempdir())').toLowerCase() === temp.toLowerCase())
  const server = createServer((_, res) => res.writeHead(404).end())
  const top = mkdtempSync(join(temp, 'savrion-window-'))
  const probe = mkdtempSync(join(temp, 'savrion-window-'))
  try {
    await new Promise((ok, no) => server.once('error', no).listen(0, '127.0.0.1', ok))
    await exercise(top, probe, server.address().port, beta, candidate)
  } finally {
    server.close()
    server.closeAllConnections()
    for (const dir of [probe, top]) {
      assert(plain(dir).isDirectory())
      // A file that is still held must not hide why the test failed.
      try { rmSync(dir, { recursive: true, maxRetries: 10 }) } catch (e) { console.warn(`Could not remove ${dir}: ${e.code ?? e.message}`) }
    }
  }
}
const args = process.argv.slice(2)
if (args.length === 1 && args[0] === '--self-test') {
  const data = join('sample', 'data'), env = environment(data, 14000)
  verify(env, data)
  for (const key of Object.keys(env).filter(k => /^(SAVRION_|WEBVIEW2_|USERPROFILE|APPDATA|LOCALAPPDATA|HOME)/.test(k) && k !== 'SAVRION_FAKE_SPEED'))
    assert.throws(() => verify({ ...env, [key]: 'other' }, data))
  for (const name of ['first-beta', 'FIRST-BETA', '..', 'a/b', 'C:\\Users\\profile', 'savrion.exe'])
    assert.throws(() => names(['--run', 'first-beta', name]))
  assert.throws(() => checkVersion({ format: 1, by: '0.1.0' }, 2))
  assert.throws(() => checkVersion({ format: 2, by: '0.1.0' }, 2))
  const good = join(data, 'files', '0'.repeat(26), 'proof.txt')
  assert.equal(attachmentPath(data, [good]), good)
  for (const bad of [null, [], [good, good], [good + ':stream'], [good + '.exe'],
    [join('other', good)], [join(data, 'files', 'unexpected', 'proof.txt')], [good + '\\..\\proof.txt']])
    assert.throws(() => attachmentPath(data, bad))
  console.log('Window migration guard checks passed. No programs started.')
} else await run(names(args))
