// What a person does outside the page of Savrion on Windows. See newcomer.mjs.
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { basename, join } from 'node:path'
import { cdp, sleep } from '../ui/test/window/kit.mjs'

export const name = 'Windows'
const env = (name) => Object.entries(process.env).find(([k]) => k.toUpperCase() === name.toUpperCase())?.[1]
/// What a program gets that a person starts from the Start menu. Nothing of the runner: no CI, no GITHUB_, no tools in PATH.
const KEEP = /^(ALLUSERSPROFILE|APPDATA|CommonProgram.*|COMPUTERNAME|ComSpec|DriverData|HOMEDRIVE|HOMEPATH|LOCALAPPDATA|LOGONSERVER|NUMBER_OF_PROCESSORS|OS|PATHEXT|PROCESSOR_.*|Program(Data|Files.*|W6432)|PUBLIC|SESSIONNAME|SystemDrive|SystemRoot|TEMP|TMP|USERDOMAIN.*|USERNAME|USERPROFILE|windir)$/i
const base = Object.fromEntries(Object.entries(process.env).filter(([k]) => KEEP.test(k)))
export const home = env('USERPROFILE'), docs = join(home, 'Documents')
const local = env('LOCALAPPDATA'), tool = (n) => join(env('SystemRoot'), 'System32', n), power = tool('WindowsPowerShell/v1.0/powershell.exe'), bin = join(local, 'Programs/Savrion'), link = join(env('APPDATA'), 'Microsoft/Windows/Start Menu/Programs/Savrion.lnk')
export const data = join(local, 'Savrion'), programs = bin, exe = join(bin, 'savrion.exe')
/// Runs PowerShell without a window and gives what it says.
const ps = (script, more = {}, options = {}) => execFileSync(power, ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', `$ErrorActionPreference='Stop'; ${script}`], { encoding: 'utf8', windowsHide: true, env: { ...base, ...more }, maxBuffer: 1 << 26, ...options }).trim()
const MACHINE = 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment', USER = 'HKCU:\\Environment'
const kept = (key) => ps(`(Get-Item '${key}').GetValue('Path','','DoNotExpandEnvironmentNames')`), put = (key, v) => ps(`Set-ItemProperty -Path '${key}' -Name Path -Type ExpandString -Value $env:NEW`, { NEW: v })
/// The surroundings of the person now, with the debugging port that lets us read the page. Every variable that an installer set is there.
const person = () => {
  const own = JSON.parse(ps(`$o=@{}; foreach ($n in (Get-Item '${USER}').GetValueNames()) { if ($n) { $o[$n]=[string][Environment]::GetEnvironmentVariable($n,'User') } }; ConvertTo-Json $o -Compress`))
  const nvm = ps(`[Environment]::GetEnvironmentVariable('NVM_HOME','Machine') + '|' + [Environment]::GetEnvironmentVariable('NVM_SYMLINK','Machine')`).split('|')
  return { ...base, ...own, TEMP: base.TEMP, TMP: base.TMP, ...(nvm[0] && { NVM_HOME: nvm[0], NVM_SYMLINK: nvm[1] }), Path: ps(`[Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')`), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0' }
}
const python = execFileSync('python', ['-c', 'import sys; print(sys.executable)'], { encoding: 'utf8' }).trim()
const py = (...a) => execFileSync(python, ['-I', join(import.meta.dirname, 'newcomer.py'), ...a.map(String)], { encoding: 'utf8', windowsHide: true, maxBuffer: 1 << 26 }).trim()
const windows = () => JSON.parse(py('list')), ours = () => windows().filter((x) => x.exe === 'savrion.exe').sort((a, b) => b.at[2] * b.at[3] - a.at[2] * a.at[3])
const wait = async (f, what, ms = 20_000) => { for (const s = Date.now(); ; await sleep(250)) { const v = await f(); if (v) return v; if (Date.now() - s > ms) throw new Error('Waited too long for: ' + what) } }

const back = [], ofGit = []
/// Git as it was on the machine. Once: afterwards there is nothing to put back.
const gitBack = () => { for (const f of ofGit.splice(0)) f() }
/// Takes Git, Node and everything else of the runner out of sight, as on a new computer.
export function clean() {
  const was = [kept(MACHINE), kept(USER)]; back.push(() => { put(MACHINE, was[0]); put(USER, was[1]) })
  put(MACHINE, '%SystemRoot%\\system32;%SystemRoot%;%SystemRoot%\\System32\\Wbem;%SYSTEMROOT%\\System32\\WindowsPowerShell\\v1.0\\;%SYSTEMROOT%\\System32\\OpenSSH\\')
  put(USER, '%USERPROFILE%\\AppData\\Local\\Microsoft\\WindowsApps')
  const its = ps(`(Get-ItemProperty 'HKLM:\\SOFTWARE\\GitForWindows' -ErrorAction SilentlyContinue).InstallPath`)
  back.push(gitBack); if (its) { ps(`Remove-ItemProperty 'HKLM:\\SOFTWARE\\GitForWindows' -Name InstallPath`); ofGit.push(() => ps(`Set-ItemProperty 'HKLM:\\SOFTWARE\\GitForWindows' -Name InstallPath -Value $env:NEW`, { NEW: its })) }
  for (const f of ['cmd/git.exe', 'bin/git.exe', 'mingw64/bin/git.exe'].map((f) => join(env('ProgramFiles'), 'Git', f))) if (existsSync(f)) { ps(`Rename-Item -LiteralPath $env:F 'git.exe.away'`, { F: f }); ofGit.push(() => ps(`Rename-Item -LiteralPath ($env:F + '.away') 'git.exe'`, { F: f })) }
  const p = person(); return ['git', 'node', 'npm', 'claude', 'codex', 'python', 'winget'].filter((n) => spawnSync(tool('where.exe'), [n], { env: p, windowsHide: true }).status === 0)
}
export function restore() { for (const f of back.reverse()) try { f() } catch (e) { console.log(`Not put back: ${e.message.split('\n')[0]}`) } }

export const screen = (file) => py('screen', file)
export async function shot(file) { const w = ours().find((x) => x.class !== '#32770'); if (!w) throw new Error('there is no window of Savrion'); py('shot', w.w, file) }
const BROWSERS = ['msedge.exe', 'chrome.exe', 'firefox.exe']
export const browser = () => windows().filter((x) => BROWSERS.includes(x.exe)).map((x) => x.title)
export const noBrowser = () => { spawnSync(tool('taskkill.exe'), ['/F', ...BROWSERS.flatMap((b) => ['/IM', b])], { windowsHide: true }) }
export const front = () => { const w = ours()[0]; if (!w) throw new Error('there is no window of Savrion'); return py('front', w.w) === 'true' }

async function attach() {
  const file = join(data, 'webview/EBWebView/DevToolsActivePort')
  await wait(() => existsSync(file) && readFileSync(file, 'utf8').trim(), 'the page of Savrion', 60_000)
  return cdp(() => +readFileSync(file, 'utf8').split('\n')[0], (x) => !x.url.includes('?chat='))
}
export const running = () => ps(`(Get-Process savrion,savrion-engine -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', '`)
/// Starts Savrion from the Start menu. When it's there already the same page counts.
export async function start(main) {
  const there = main && running().split(', ').includes('savrion'); if (!there) rmSync(join(data, 'webview/EBWebView/DevToolsActivePort'), { force: true })
  ps(`Start-Process -FilePath $env:F`, { ...person(), F: link }); if (there) { await wait(() => ours()[0], 'the window', 20_000); return main } return attach()
}
export function stop() { ps(`Get-Process savrion,savrion-engine -ErrorAction SilentlyContinue | Stop-Process -Force`) }

/// Follows the pages of an ordinary setup window by its first button.
async function pages(w, find, name, most = 16) {
  let last = ''
  for (let i = 0; i < most; i++) {
    const it = await wait(find, 'the setup window', 30_000).catch(() => null); if (!it) return
    const all = JSON.parse(py('words', it.w)), text = all.map((x) => x.text).join('\n')
    if (text !== last) { last = text; w.screen(name); w.say('```\n' + all.map((x) => (x.class === 'Button' ? `[${x.text.replace('&', '')}]${x.on ? '' : ' (off)'}` : x.text)).join('\n') + '\n```') }
    try { w.say(`Pressed ${py('press', it.w, 1)}`) } catch { /* it works now */ }
    await sleep(2500); if (!find()) return
  }
}
const setupWindow = (x) => x.class === '#32770' && /savrion/i.test(x.title) && x.exe !== 'savrion.exe'

export async function install(w, setup) {
  const file = join(home, 'Downloads', basename(setup)); mkdirSync(join(home, 'Downloads'), { recursive: true }); cpSync(setup, file)
  // The mark that a browser puts on every download. With it Windows asks what it asks everybody.
  ps(`Set-Content -LiteralPath $env:F -Stream Zone.Identifier -Value "[ZoneTransfer]\`r\`nZoneId=3\`r\`nHostUrl=https://github.com/savrion-app/savrion/releases"`, { F: file })
  const open = () => spawn(power, ['-NoProfile', '-Command', `Start-Process -FilePath '${file}'`], { stdio: 'ignore', windowsHide: true, env: person() })
  const p = open(), there = await wait(() => windows().find(setupWindow), 'the setup window', 15_000).catch(() => null)
  w.screen('double-click-on-the-download')
  if (!there) {
    w.say(`Setup isn’t open. Windows shows: ${windows().filter((x) => x.front || /protect|security|smartscreen/i.test(x.title + x.exe)).map((x) => `${x.exe} “${x.title}”`).join(', ') || 'nothing'}. The person presses on; here the mark is taken off instead.`)
    p.kill(); spawnSync(tool('taskkill.exe'), ['/F', '/IM', 'smartscreen.exe'], { windowsHide: true }); ps(`Unblock-File -LiteralPath $env:F`, { F: file }); open()
  } else w.say('Windows didn’t warn on this machine. On a computer of somebody SmartScreen can.')
  await pages(w, () => windows().find(setupWindow), 'setup'); return attach()
}

export const commands = { claude: 'irm https://claude.ai/install.ps1 | iex', codex: 'irm https://chatgpt.com/codex/install.ps1 | iex' }
/// Types a command in PowerShell, in a window that is seen. Gives what it said.
export async function terminal(w, name, command, log) {
  const file = join(env('RUNNER_TEMP'), 'typed.ps1'); writeFileSync(file, `\ufeffStart-Transcript -Path '${log}' | Out-Null\r\n${command}\r\nStop-Transcript | Out-Null\r\nStart-Sleep 4\r\n`)
  // Through Start-Process, for a console of its own: `detached` gives none, and then PowerShell ends at once.
  const p = spawn(power, ['-NoProfile', '-Command', `Start-Process -Wait -FilePath '${power}' -ArgumentList '-ExecutionPolicy','Bypass','-File','"${file}"'`], { stdio: 'ignore', windowsHide: true, env: person() }); let over = false; p.once('exit', () => { over = true })
  await sleep(6000); if (!over) w.screen(`${name}-terminal`)
  // Codex asks at the end if it may start. Nobody answers, and it's installed by then.
  await wait(() => over || (existsSync(log) && /transcript end|installed successfully\.\s*$/i.test(readFileSync(log, 'utf8'))), `${name} in the terminal`, 9 * 60_000).catch((e) => { p.kill(); throw e })
  if (!over) w.screen(`${name}-terminal-done`); await sleep(4500)
  return readFileSync(log, 'utf8').split(/\r?\n/).filter((l) => l.trim() && !/^\*{5}|^(Windows PowerShell|Start time|End time|Username|RunAs|Configuration|Machine|Host App|Process ID|PS|Build|CLR|WSMan|Serial|Edition|PSCom|Transcript)/.test(l))
}
export async function pickFolder(w, dir, first) { const it = await wait(() => ours().find((x) => x.class === '#32770'), 'the window that chooses a folder', 15_000); await sleep(1500); if (first) w.screen('choose-a-folder'); py('folder', it.w, dir) }
export async function getGit(w) {
  const tag = (await fetch('https://github.com/git-for-windows/git/releases/latest')).url.split('/').at(-1), m = /^v(\d+\.\d+\.\d+)\.windows\.(\d+)$/.exec(tag), file = `Git-${m[1]}${m[2] === '1' ? '' : '.' + m[2]}-64-bit.exe`, to = join(home, 'Downloads', file)
  writeFileSync(to, Buffer.from(await (await fetch(`https://github.com/git-for-windows/git/releases/download/${tag}/${file}`)).arrayBuffer()))
  // The setup of Git refuses while a bash of Git runs, and this job runs in one. So it's only looked at, and what it would put
  // there comes from the machine's own copy: the files, its key and its folder in PATH.
  const p = spawn(power, ['-NoProfile', '-Command', `Start-Process -FilePath '${to}' -ArgumentList '/CURRENTUSER'`], { stdio: 'ignore', windowsHide: true, env: person() }); await sleep(12_000); w.screen('git-setup'); p.kill()
  spawnSync(tool('taskkill.exe'), ['/F', '/T', '/IM', file], { windowsHide: true }); spawnSync(tool('taskkill.exe'), ['/F', '/IM', file.replace(/exe$/, 'tmp')], { windowsHide: true })
  gitBack(); put(MACHINE, `${kept(MACHINE)};${join(env('ProgramFiles'), 'Git', 'cmd')}`); w.say(`${file} was opened. It can’t finish here, so the machine’s own Git was put back as that setup does it: ${spawnSync(join(env('ProgramFiles'), 'Git/cmd/git.exe'), ['--version'], { encoding: 'utf8', windowsHide: true }).stdout}`)
}
export const cross = () => py('close', ours()[0].w)
export async function remove(w) {
  spawn(join(bin, 'uninstall.exe'), [], { detached: true, stdio: 'ignore', env: person() }); const find = () => windows().find(setupWindow)
  await pages(w, find, 'remove', 3)
  // It waits for the window. The person reads that and quits Savrion in the tray; here its own engine and window are ended.
  if (find()) { w.screen('remove-waits'); w.gone(); stop(); await sleep(4000); await pages(w, find, 'remove-goes-on', 6) }
}
export const leftovers = () => [['Start menu', link], ['its entry with the installed programs', ps(`(Test-Path 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Savrion')`) === 'True' ? bin : ''], ['Claude Code', join(home, '.local/bin/claude.exe')], ['Codex', join(local, 'Programs/OpenAI/Codex/bin/codex.exe')]]

/// No internet for Savrion, its page, the browser and Claude Code, for so long. Not for the whole machine: without a line GitHub gives
/// the job up. Windows itself still says that it's online, as with a router that lost its line. curl is in it, to see if it works.
export function cut(seconds) {
  const all = `$all = @('${join(bin, 'savrion.exe')}','${join(bin, 'savrion-engine.exe')}','${join(home, '.local/bin/claude.exe')}','${tool('curl.exe')}') + @(Get-ChildItem "\${env:ProgramFiles(x86)}\\Microsoft\\Edge*\\Application" -Recurse -Include msedge.exe,msedgewebview2.exe | ForEach-Object FullName)`
  ps(`${all}; Set-NetFirewallProfile -All -Enabled True; foreach ($f in $all) { netsh advfirewall firewall add rule name=newcomer dir=out action=block program="$f" enable=yes | Out-Null }`)
  if (online()) throw new Error('the firewall of this machine stops nothing')
  setTimeout(() => ps('netsh advfirewall firewall delete rule name=newcomer | Out-Null'), seconds * 1000)
}
export const online = () => spawnSync(tool('curl.exe'), ['-s', '-o', 'NUL', '--max-time', '4', 'https://github.com'], { windowsHide: true }).status === 0

const NODE = join(env('ProgramFiles'), 'nodejs'), addPath = (key, folder) => put(key, `${kept(key)};${folder}`), noAgents = () => {
  for (const f of [join(home, '.local/bin/claude.exe'), join(home, '.local/share/claude'), join(local, 'Programs/OpenAI/Codex')]) rmSync(f, { recursive: true, force: true })
}
// A new terminal: what the setup of nvm wrote, for this person or for everybody.
const NEW = "foreach ($n in 'Machine','User') { foreach ($v in 'NVM_HOME','NVM_SYMLINK') { $x=[Environment]::GetEnvironmentVariable($v,$n); if ($x) { Set-Item env:$v $x } } }; $env:Path=(('Machine','User' | ForEach-Object { [Environment]::GetEnvironmentVariable('Path',$_) }) -join ';')"
/// Other ways in which people have the agents. Each: what it's called, what is typed, and what takes it away again.
export const places = () => {
  const was = kept(USER), all = kept(MACHINE), away = (typed) => ({ typed, undo: () => { put(USER, was); put(MACHINE, all) } })
  noAgents()
  return [
    ['npm with its usual folder', () => addPath(MACHINE, NODE), 'npm install -g @anthropic-ai/claude-code @openai/codex; npm prefix -g', away('npm uninstall -g @anthropic-ai/claude-code @openai/codex')],
    ['npm with a folder of its own, with a space', () => { addPath(MACHINE, NODE); addPath(USER, join(home, 'my tools')) }, `npm config set prefix "${join(home, 'my tools')}"; npm install -g @anthropic-ai/claude-code @openai/codex; npm prefix -g`, away('npm uninstall -g @anthropic-ai/claude-code @openai/codex; npm config delete prefix')],
    ['npm with a folder of its own that is not in PATH', () => addPath(MACHINE, NODE), `npm config set prefix "${join(home, 'elsewhere')}"; npm install -g @anthropic-ai/claude-code @openai/codex; npm prefix -g`, away('npm uninstall -g @anthropic-ai/claude-code @openai/codex; npm config delete prefix')],
    ['nvm for Windows', () => {}, `& "$env:ProgramData\\chocolatey\\bin\\choco.exe" install nvm -y --no-progress; ${NEW}; nvm install 24.11.1; nvm use 24.11.1; npm install -g @anthropic-ai/claude-code @openai/codex; Get-Command claude,codex | Format-Table Source`, away(NEW + '; npm uninstall -g @anthropic-ai/claude-code @openai/codex')],
    ['winget', () => {}, `if (-not (Get-Command winget -ErrorAction SilentlyContinue)) { Install-PackageProvider NuGet -Force | Out-Null; Install-Module Microsoft.WinGet.Client -Force -Scope CurrentUser; Repair-WinGetPackageManager -Latest -Force -AllUsers }; winget install --id Anthropic.ClaudeCode -e --accept-source-agreements --accept-package-agreements --disable-interactivity; winget install --id OpenAI.Codex -e --accept-source-agreements --accept-package-agreements --disable-interactivity; Get-ChildItem "$env:LOCALAPPDATA\\Microsoft\\WinGet\\Links","$env:LOCALAPPDATA\\Microsoft\\WinGet\\Packages\\*" -ErrorAction SilentlyContinue | Format-Table FullName`, away('winget uninstall --id Anthropic.ClaudeCode -e --disable-interactivity; winget uninstall --id OpenAI.Codex -e --disable-interactivity')],
    ['a Claude Code and a Codex of last year', () => addPath(MACHINE, NODE), 'npm install -g @anthropic-ai/claude-code@1.0.100 @openai/codex@0.50.0; claude --version; codex --version', away('npm uninstall -g @anthropic-ai/claude-code @openai/codex')],
  ]
}
