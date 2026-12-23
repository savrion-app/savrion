// The first hour of somebody new, on a machine of GitHub that is thrown away: the real installer, the real window on the screen,
// and nothing of the developer's machine that Savrion can find. No pretend agent, no sign-in, no message that reaches a model.
//   node bench/newcomer.mjs <Savrion-setup.exe> <folder for the pictures> [chapter ...]     chapters: see CHAPTERS below
// It looks and writes down. A step that can't be done is written down too, with a picture, and the walk goes on.
// Only Windows so far. Never on a computer of somebody: it changes PATH, hides Git and removes Savrion's chats.
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { appendFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { helpers } from '../ui/test/e2e/lib.mjs'
import { cdp, hosted, sleep } from '../ui/test/window/kit.mjs'

if (!hosted) throw new Error('Only on a machine of GitHub: this changes PATH, hides Git and removes chats')
if (process.platform !== 'win32') throw new Error('Mac and Linux are not written yet')
const setup = resolve(process.argv[2]), out = resolve(process.argv[3]), wanted = process.argv.slice(4), str = JSON.stringify
mkdirSync(out, { recursive: true })

// ---------- the person's computer

/// What a program gets that a person starts from the Start menu. Nothing of the runner: no CI, no GITHUB_, no tools in PATH.
const KEEP = /^(ALLUSERSPROFILE|APPDATA|CommonProgram.*|COMPUTERNAME|ComSpec|DriverData|HOMEDRIVE|HOMEPATH|LOCALAPPDATA|LOGONSERVER|NUMBER_OF_PROCESSORS|OS|PATHEXT|PROCESSOR_.*|Program(Data|Files.*|W6432)|PUBLIC|SESSIONNAME|SystemDrive|SystemRoot|TEMP|TMP|USERDOMAIN.*|USERNAME|USERPROFILE|windir)$/i
const base = Object.fromEntries(Object.entries(process.env).filter(([k]) => KEEP.test(k)))
const env = (name) => Object.entries(process.env).find(([k]) => k.toUpperCase() === name.toUpperCase())?.[1]
const home = env('USERPROFILE'), local = env('LOCALAPPDATA'), data = join(local, 'Savrion'), system = env('SystemRoot'), power = join(system, 'System32/WindowsPowerShell/v1.0/powershell.exe')
/// Runs PowerShell without a window and gives what it says.
const ps = (script, more = {}) => execFileSync(power, ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', `$ErrorActionPreference='Stop'; ${script}`], { encoding: 'utf8', windowsHide: true, env: { ...base, ...more }, maxBuffer: 1 << 26 }).trim()
const MACHINE = 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment', USER = 'HKCU:\\Environment'
/// PATH as a new program gets it now: that of the computer and then that of the user.
const path = () => ps(`[Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')`)
/// The surroundings of the person now, with the debugging port that lets us read the page. Nothing else is added.
const person = () => ({ ...base, Path: path(), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0' })

const gits = ['cmd/git.exe', 'bin/git.exe', 'mingw64/bin/git.exe'].map((f) => join(env('ProgramFiles'), 'Git', f)), back = []
/// Takes Git, Node and everything else of the runner out of sight, as on a new computer. Gives what puts it back.
function clean() {
  const keep = (key) => ps(`(Get-Item '${key}').GetValue('Path','','DoNotExpandEnvironmentNames')`), was = [keep(MACHINE), keep(USER)]
  const set = (key, v) => ps(`Set-ItemProperty -Path '${key}' -Name Path -Type ExpandString -Value $env:NEW`, { NEW: v })
  back.push(() => { set(MACHINE, was[0]); set(USER, was[1]) })
  set(MACHINE, '%SystemRoot%\\system32;%SystemRoot%;%SystemRoot%\\System32\\Wbem;%SYSTEMROOT%\\System32\\WindowsPowerShell\\v1.0\\;%SYSTEMROOT%\\System32\\OpenSSH\\')
  set(USER, '%USERPROFILE%\\AppData\\Local\\Microsoft\\WindowsApps')
  const its = ps(`(Get-ItemProperty 'HKLM:\\SOFTWARE\\GitForWindows' -ErrorAction SilentlyContinue).InstallPath`)
  if (its) { ps(`Remove-ItemProperty 'HKLM:\\SOFTWARE\\GitForWindows' -Name InstallPath`); back.push(() => ps(`Set-ItemProperty 'HKLM:\\SOFTWARE\\GitForWindows' -Name InstallPath -Value $env:NEW`, { NEW: its })) }
  for (const f of gits) if (existsSync(f)) { ps(`Rename-Item -LiteralPath $env:F 'git.exe.away'`, { F: f }); back.push(() => ps(`Rename-Item -LiteralPath ($env:F + '.away') 'git.exe'`, { F: f })) }
  const left = ['git', 'node', 'npm', 'claude', 'codex', 'python'].filter((n) => spawnSync(join(system, 'System32/where.exe'), [n], { env: person(), windowsHide: true }).status === 0)
  for (const f of ['.claude', '.codex', '.claude.json', '.local/bin']) if (existsSync(join(home, f))) say(`There was already a ${f} in the home folder of the runner`)
  say(`The computer is clean. Still found by a new terminal: ${left.join(', ') || 'none of git, node, npm, claude, codex, python'}`)
}

// ---------- looking

const python = execFileSync('python', ['-c', 'import sys; print(sys.executable)'], { encoding: 'utf8' }).trim()
const py = (...a) => execFileSync(python, ['-I', join(import.meta.dirname, 'newcomer.py'), ...a.map(String)], { encoding: 'utf8', windowsHide: true, maxBuffer: 1 << 26 }).trim()
const windows = () => JSON.parse(py('list')), ours = () => windows().filter((x) => x.exe === 'savrion.exe').sort((a, b) => b.at[2] * b.at[3] - a.at[2] * a.at[3])
const notes = join(out, 'walk.md'); let at = 0
const say = (text) => { console.log(text); appendFileSync(notes, `${text}\n\n`) }
const named = (name, end) => join(out, `${String(++at).padStart(2, '0')}-${name.replace(/[^\w-]+/g, '-')}${end}`)
/// The whole screen, as the person sees it.
const screen = (name) => { const f = named(name, '.png'); try { py('screen', f); say(`Picture of the screen: ${basename(f)}`) } catch (e) { say(`No picture of the screen: ${e.message.split('\n')[0]}`) } return f }
const wait = async (f, what, ms = 20_000) => { for (const s = Date.now(); ; await sleep(250)) { const v = await f(); if (v) return v; if (Date.now() - s > ms) throw new Error('Waited too long for: ' + what) } }
let main, t
/// Savrion as Windows draws it, with its words beside it.
async function look(name) {
  await sleep(900)
  const f = named(name, '.png'); let words = ''
  try { const w = ours().find((x) => x.class !== '#32770'); if (!w) throw new Error('there is no window of Savrion'); py('shot', w.w, f) } catch (e) { say(`No picture of the window: ${e.message.split('\n')[0]}`) }
  try { words = await main.run('document.body.innerText'); writeFileSync(f.replace(/png$/, 'txt'), words) } catch (e) { say(`No words of the window: ${e.message.split('\n')[0]}`) }
  say(`Picture: ${basename(f)}`); return words
}
/// One thing the person does. When it can't be done that is what we came for: written down with a picture of the screen.
async function step(what, f) {
  try { await f(); console.log(`     did: ${what}`); return true } catch (e) { say(`**Not possible:** ${what}. ${e.message.split('\n').slice(0, 2).join(' ')}`); screen('stuck-' + what.slice(0, 40)); return false }
}
const BROWSERS = ['msedge.exe', 'chrome.exe', 'firefox.exe'], browser = () => windows().find((x) => BROWSERS.includes(x.exe))
const browsers = () => { const all = windows().filter((x) => BROWSERS.includes(x.exe)); say(`In the browser: ${all.map((x) => `“${x.title}”`).join(', ') || 'no window'}`); return all }
/// Closes the browser, as somebody does who is done there. This machine is ours alone.
const noBrowser = () => { spawnSync(join(system, 'System32/taskkill.exe'), ['/F', ...BROWSERS.flatMap((b) => ['/IM', b])], { windowsHide: true }) }

/// Finds the page of the window that is open now.
async function attach() {
  const file = join(data, 'webview/EBWebView/DevToolsActivePort')
  await wait(() => existsSync(file) && readFileSync(file, 'utf8').trim(), 'the page of Savrion', 60_000)
  main = await cdp(() => +readFileSync(file, 'utf8').split('\n')[0], (x) => !x.url.includes('?chat='))
  t = helpers({ main, data, top: out })
}
/// Back to Savrion with a click on its window, as from another program.
async function comeBack() {
  const w = ours()[0]; if (!w) throw new Error('there is no window of Savrion')
  const front = py('front', w.w), has = await main.run('document.hasFocus()')
  if (front !== 'true' || !has) { say(`Windows didn’t give Savrion the front (${front}, ${has}), so the page is told that it has it`); await main.run(`dispatchEvent(new Event('focus'))`) }
}
/// Where the agent of the line above the box stands: install, signin, silent, ready or nothing.
const stand = () => main.run(`[...document.querySelectorAll('.fr-a[data-stand]')].filter((e) => e.checkVisibility()).map((e) => e.dataset.agent + ' ' + e.dataset.stand + ': ' + e.innerText.replace(/\\s+/g, ' ')).join(' | ')`)
/// What a person does in PowerShell with a command from a guide, in a window they see. Gives what it said.
async function terminal(name, command) {
  const log = join(out, `${name}.log`), ps1 = join(env('RUNNER_TEMP') ?? out, 'typed.ps1'), t0 = Date.now()
  writeFileSync(ps1, `Start-Transcript -Path '${log}' | Out-Null\r\n${command}\r\nStop-Transcript | Out-Null\r\nStart-Sleep 5\r\n`)
  say(`In PowerShell: \`${command}\``)
  const p = spawn(power, ['-ExecutionPolicy', 'Bypass', '-File', ps1], { detached: true, stdio: 'ignore', env: person() }); let over = false
  p.once('exit', () => { over = true })
  await sleep(6000); screen(`${name}-terminal`)
  await wait(() => over || (existsSync(log) && /transcript end|Windows PowerShell transcript end/i.test(readFileSync(log, 'utf8'))), `${name} in the terminal`, 9 * 60_000).catch((e) => { p.kill(); throw e })
  screen(`${name}-terminal-done`); await sleep(5000)
  say(`It took ${Math.round((Date.now() - t0) / 1000)} s. It said:\n\n\`\`\`\n${readFileSync(log, 'utf8').split(/\r?\n/).filter((l) => !/^\*{5}|^(Windows PowerShell|Start time|End time|Username|RunAs|Configuration|Machine|Host App|Process ID|PS|Build|CLR|WSMan|Serial|Edition|PSCom|Transcript)/.test(l) && l.trim()).slice(-30).join('\n')}\n\`\`\``)
}

// ---------- the chapters, in the order of the hour

/// Follows the pages of an ordinary setup window by its first button. `id`: the window.
async function pages(find, name, most = 16) {
  let last = ''
  for (let i = 0; i < most; i++) {
    const w = await wait(find, 'the setup window', 30_000).catch(() => null); if (!w) return
    const all = JSON.parse(py('words', w.w)), text = all.map((x) => x.text).join('\n')
    if (text !== last) { last = text; screen(name); say('```\n' + all.map((x) => (x.class === 'Button' ? `[${x.text.replace('&', '')}]${x.on ? '' : ' (off)'}` : x.text)).join('\n') + '\n```') }
    try { say(`Pressed ${py('press', w.w, 1)}`) } catch { /* it works now */ }
    await sleep(2500)
    if (!find()) return
  }
}
const setupWindow = (x) => x.class === '#32770' && /savrion/i.test(x.title) && x.exe !== 'savrion.exe'

async function install() {
  const file = join(home, 'Downloads', basename(setup)); mkdirSync(join(home, 'Downloads'), { recursive: true }); cpSync(setup, file)
  // The mark that a browser puts on every download. With it Windows asks what it asks everybody.
  ps(`Set-Content -LiteralPath $env:F -Stream Zone.Identifier -Value "[ZoneTransfer]\`r\`nZoneId=3\`r\`nHostUrl=https://github.com/savrion-app/savrion/releases"`, { F: file })
  const start = () => spawn(power, ['-NoProfile', '-Command', `Start-Process -FilePath '${file}'`], { stdio: 'ignore', windowsHide: true, env: person() })
  const p = start(); const there = await wait(() => windows().find(setupWindow), 'the setup window', 15_000).catch(() => null)
  screen('double-click-on-the-download')
  if (!there) {
    say(`Setup isn’t open. Windows shows: ${windows().filter((x) => x.front || /protect|security|smartscreen/i.test(x.title + x.exe)).map((x) => `${x.exe} “${x.title}”`).join(', ') || 'nothing'}. The person presses on; here the mark is taken off instead.`)
    p.kill(); spawnSync(join(system, 'System32/taskkill.exe'), ['/F', '/IM', 'smartscreen.exe'], { windowsHide: true })
    ps(`Unblock-File -LiteralPath $env:F`, { F: file }); start()
  } else say('Windows didn’t warn on this machine. On a computer of somebody SmartScreen can.')
  await pages(() => windows().find(setupWindow), 'setup')
  const from = Date.now(); await attach(); await main.until(`document.querySelector('textarea')`, 'the start screen', 60_000)
  say(`The start screen was there ${((Date.now() - from) / 1000).toFixed(1)} s after setup closed.`)
  screen('first-seen'); await sleep(4000); await look('start-screen')
}
/// Opens Savrion again when a chapter runs on its own.
async function opened() { if (main) return; if (!existsSync(join(local, 'Programs/Savrion/savrion.exe'))) return install(); await start(); }
async function start() {
  rmSync(join(data, 'webview/EBWebView/DevToolsActivePort'), { force: true })
  spawn(power, ['-NoProfile', '-Command', `Start-Process -FilePath (Join-Path $env:APPDATA 'Microsoft\\Windows\\Start Menu\\Programs\\Savrion.lnk')`], { stdio: 'ignore', windowsHide: true, env: person() })
  await attach(); await main.until(`document.querySelector('textarea')`, 'a box to type in', 60_000)
}

async function nothing() {
  await opened(); say(`The line above the box: ${await stand()}`)
  await step('open Other agents', async () => { await t.click('.fr-x .fr-o', 'Other agents'); await main.until(`document.querySelector('.fr-d')`, 'the window'); await look('other-agents') })
  await step('read What each needs', async () => { await t.click('.fr-d .acts button', 'What each needs'); await main.until(`document.querySelector('.cmp-d')`, 'the table'); await look('what-each-needs'); await t.key('Escape'); await sleep(400) })
  await step('close Other agents', async () => { await t.key('Escape'); await main.until(`!document.querySelector('.fr-d')`, 'it closes') })
  await step('open the model menu', async () => { await t.click('[aria-label^="Model:"]'); await look('model-menu'); await t.key('Escape') })
  await step('look at Settings, Agents and models', async () => { await t.click('button.nav', 'Settings'); await sleep(800); await look('settings'); await t.click('button', 'Agents and models'); await sleep(1500); await look('settings-agents') })
  await step('go back to a new task', async () => { await t.click('button.nav', 'New task').catch(async () => { await t.key('Escape'); await sleep(500); await t.click('button.nav', 'New task') }); await main.until(`document.querySelector('.start textarea')`, 'the start screen') })
  await step('choose an example', async () => { await t.click('.fr-ex button', 'Make a to-do list'); await look('example-in-the-box') })
  await step('send it with no agent', async () => { await main.run(`document.querySelector('.start textarea').focus()`); await t.key('Enter'); await main.until(`document.querySelector('.dock .fr-a, .dock .fr')`, 'the waiting chat'); await look('sent-without-an-agent'); say(`The waiting chat says: ${await stand()}`) })
}

/// Get it, for one of the two: the page that opens, coming back too early, the maker's own installer, and coming back.
async function get(kind, label, name, command) {
  await opened(); const mine = () => stand().then((s) => s.split(' | ').find((x) => x.startsWith(kind + ' ')) ?? '')
  if (kind === 'codex') await step('open Other agents for Codex', async () => { if (!(await main.run(`!!document.querySelector('.fr-d')`))) await t.click('.fr-o', 'Other agents'); await main.until(`document.querySelector('.fr-d')`, 'the window') })
  say(`Before: ${await mine()}`)
  await step(`press ${label}`, async () => { await t.click('.fr-a button', label); await wait(browser, 'the browser', 30_000); await sleep(12_000); screen(`${kind}-guide`); browsers() })
  await step('come back too early', async () => { await comeBack(); await sleep(6000); await look(`${kind}-back-too-early`); say(`Then: ${await mine()}`) })
  noBrowser(); await step(`install ${name} as its guide says`, () => terminal(`${kind}-install`, command))
  await step('come back after the install', async () => {
    const from = Date.now(); await comeBack()
    // Nobody waits longer than this without pressing something.
    const now = await wait(async () => { const s = await mine(); return s && !s.startsWith(kind + ' install') && s }, `${name} is found`, 60_000).catch(async () => { await look(`${kind}-not-found`); await t.click('button', 'Check again').catch(() => {}); return `still ${await mine()}` })
    say(`${((Date.now() - from) / 1000).toFixed(1)} s after coming back: ${now}`); await sleep(2500); await look(`${kind}-found-not-signed-in`)
  })
  if (kind === 'codex') await step('close Other agents', async () => { await t.key('Escape'); await main.until(`!document.querySelector('.fr-d')`, 'it closes') })
  // Here the person signs in. This walk doesn't: no button that starts a sign-in is pressed.
}
const claude = () => get('claude', 'Get Claude Code', 'Claude Code', 'irm https://claude.ai/install.ps1 | iex')
const codex = () => get('codex', 'Get Codex', 'Codex', 'irm https://chatgpt.com/codex/install.ps1 | iex')

/// Folders as people have them. Each is chosen in the window of Windows itself.
async function folders() {
  await opened()
  const docs = join(home, 'Documents'), put = (dir, files) => { mkdirSync(dir, { recursive: true }); for (const [f, text] of Object.entries(files)) writeFileSync(join(dir, f), text); return dir }
  const page = { 'index.html': '<!doctype html><h1>My shop</h1>\n', 'notes.txt': 'Milk\nBread\n' }
  const list = [['plain', put(join(docs, 'My website'), page)], ['empty', put(join(docs, 'Empty'), {})], ['accents', put(join(docs, 'Projet été à Zoë & co'), page)], ['onedrive', put(join(home, 'OneDrive - Privé', 'Documents', 'Tuin plan'), page)]]
  const huge = put(join(docs, 'Photos and more'), page); for (let d = 0; d < 150; d++) { const f = join(huge, `album ${d}`); mkdirSync(f, { recursive: true }); for (let n = 0; n < 200; n++) writeFileSync(join(f, `photo ${n}.jpg`), 'x'.repeat(2000)) }
  list.push(['huge', huge])
  const fresh = async () => { if (await main.run(`!document.querySelector('.start textarea')`)) await t.click('button.nav', 'New task'); await main.until(`document.querySelector('.start textarea')`, 'the start screen') }
  const choose = async (dir, name) => {
    await t.click('button[data-folder]'); if (name === 'plain') await look('folder-menu')
    await t.click('.menu .mi', 'Choose a folder'); const w = await wait(() => ours().find((x) => x.class === '#32770'), 'the window that chooses a folder', 15_000); await sleep(1500)
    if (name === 'plain') screen('choose-a-folder'); py('folder', w.w, dir)
  }
  const done = (dir) => `document.querySelector('button[data-folder]')?.ariaLabel === ${str('Folder: ' + basename(dir))} && !document.querySelector('.dialog')`
  await step('go to a new task', fresh)
  await step('choose a normal folder while there is no Git', async () => { await choose(list[0][1], 'plain'); await sleep(4000); await look('folder-without-git') })
  if (await main.run(`[...document.querySelectorAll('.dialog button')].some((b) => b.innerText.includes('Get Git'))`).catch(() => false)) {
    await step('press Get Git', async () => { await t.click('.dialog button', 'Get Git'); await wait(browser, 'the browser', 30_000); await sleep(12_000); screen('git-page'); browsers(); noBrowser() })
    await step('install Git', async () => {
      const tag = (await fetch('https://github.com/git-for-windows/git/releases/latest')).url.split('/').at(-1), m = /^v(\d+\.\d+\.\d+)\.windows\.(\d+)$/.exec(tag), file = `Git-${m[1]}${m[2] === '1' ? '' : '.' + m[2]}-64-bit.exe`, to = join(home, 'Downloads', file)
      writeFileSync(to, Buffer.from(await (await fetch(`https://github.com/git-for-windows/git/releases/download/${tag}/${file}`)).arrayBuffer()))
      // Its usual answers. For one user, because the Git of the runner is in use in the usual place.
      const r = spawnSync(to, ['/VERYSILENT', '/NORESTART', '/CURRENTUSER'], { env: person(), windowsHide: true, timeout: 300_000 }); say(`${file} was installed with its usual answers (${r.status})`)
    })
    await step('come back and go on', async () => { await comeBack(); await main.until(`[...document.querySelectorAll('.dialog button')].some((b) => b.innerText.includes('Go on')) || !document.querySelector('.dialog')`, 'Savrion sees Git', 30_000); await look('git-is-here'); await t.click('.dialog button', 'Go on'); await sleep(3000); await look('folder-after-git') })
  }
  for (const [name, dir] of list) await step(`open the folder “${basename(dir)}”`, async () => {
    await t.key('Escape'); await fresh(); const from = Date.now(); if (!(await main.run(done(dir)))) await choose(dir, name === 'plain' ? 'again' : name)
    const ok = await main.until(done(dir), 'the folder is chosen', 60_000).then(() => true, () => false)
    say(`${name}: ${ok ? 'chosen' : 'NOT chosen'} after ${((Date.now() - from) / 1000).toFixed(1)} s`); await sleep(2000); await look(`folder-${name}`)
    if (name === 'plain' || name === 'empty') say(`In the folder now: ${readdirSync(dir).join(', ') || 'nothing'}`)
  })
  await step('see the ways to add a project', async () => { await fresh(); await t.click('button[data-folder]'); await look('folder-menu-full'); await t.click('.menu .mi', 'Clone from GitHub'); await main.until(`document.querySelector('.add-p')`, 'the window'); await look('add-a-project'); await t.click('.add-p button', 'New folder'); await look('start-from-nothing'); await t.key('Escape'); await sleep(300); await t.key('Escape') })
}

const tree = (dir) => { let n = 0, b = 0; const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const f = join(d, e.name); if (e.isDirectory()) walk(f); else { n++; try { b += statSync(f).size } catch { /* gone */ } } } }; try { walk(dir) } catch { /* gone */ } return `${n} files, ${(b / 1e6).toFixed(1)} MB` }
/// The cross, opening again, and removing Savrion with the usual answers.
async function close() {
  await opened()
  await step('type something and close the window with the cross', async () => { if (await main.run(`!document.querySelector('.start textarea')`)) await t.click('button.nav', 'New task'); await t.say('Half a thought that I want to keep', { send: false }); await sleep(1200); await look('before-closing'); py('close', ours()[0].w); await sleep(3500); screen('after-the-cross'); say(`Still running: ${ps(`(Get-Process savrion,savrion-engine -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', '`)}`) })
  await step('open it again from the Start menu', async () => { const from = Date.now(); ps(`Start-Process -FilePath (Join-Path $env:APPDATA 'Microsoft\\Windows\\Start Menu\\Programs\\Savrion.lnk')`, person()); await wait(() => ours()[0], 'the window', 20_000); say(`Back after ${((Date.now() - from) / 1000).toFixed(1)} s`); await look('opened-again'); say(`In the box: ${await main.run(`document.querySelector('textarea')?.value`)}`) })
  await step('remove it while it is open', async () => {
    const bin = join(local, 'Programs/Savrion'); say(`Before: ${tree(data)} of data, ${tree(bin)} of program`)
    spawn(join(bin, 'uninstall.exe'), [], { detached: true, stdio: 'ignore', env: person() })
    const find = () => windows().find((x) => x.class === '#32770' && /savrion/i.test(x.title) && x.exe !== 'savrion.exe')
    await pages(find, 'remove', 3)
    // It waits for the window. The person reads that and quits Savrion in the tray; here its own engine and window are ended.
    if (find()) { screen('remove-waits'); main?.close(); main = undefined; ps(`Get-Process savrion,savrion-engine -ErrorAction SilentlyContinue | Stop-Process -Force`); await sleep(4000); await pages(find, 'remove-goes-on', 5) }
    await sleep(3000); screen('removed')
    say(`After: ${existsSync(bin) ? tree(bin) + ' of program left' : 'no program left'}, ${existsSync(data) ? `${tree(data)} of data left: ${readdirSync(data).join(', ')}` : 'no data left'}. Start menu: ${existsSync(join(env('APPDATA'), 'Microsoft/Windows/Start Menu/Programs/Savrion.lnk'))}. Agents: ${['.local/bin/claude.exe', 'AppData/Local/Programs/OpenAI/Codex/bin/codex.exe'].filter((f) => existsSync(join(home, f))).join(', ') || 'none'}`)
  })
}

const CHAPTERS = { install, nothing, claude, codex, folders, close }
writeFileSync(notes, `# The first hour of somebody new, on Windows\n\n`)
try {
  clean()
  for (const name of wanted.length ? wanted : Object.keys(CHAPTERS)) {
    if (!CHAPTERS[name]) throw new Error('No chapter ' + name)
    appendFileSync(notes, `## ${name}\n\n`); const from = Date.now()
    await step(`the chapter ${name}`, CHAPTERS[name]); say(`(${name}: ${Math.round((Date.now() - from) / 1000)} s)`)
    for (const e of (await main?.wrong().catch(() => [])) ?? []) say(`Error in the page: ${e.split('\n')[0]}`)
  }
} finally {
  try { for (const f of readdirSync(data)) if (/\.(log|txt)$/.test(f)) cpSync(join(data, f), join(out, f)) } catch { /* it wrote nothing */ }
  // What the last steps of the run need.
  for (const f of back.reverse()) try { f() } catch (e) { console.log(`Not put back: ${e.message.split('\n')[0]}`) }
}
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, readFileSync(notes, 'utf8'))
process.exit(0)
