// What a person does outside the page of Savrion on Linux and on a Mac. See newcomer.mjs.
// Linux: Ubuntu with the .deb of the readme, on a screen in memory. Mac: the disk image, and the refusal of macOS that comes with it.
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { basename, join } from 'node:path'
import { sleep } from '../ui/test/window/kit.mjs'
import { openWebkit, screen as whole } from '../ui/test/window/webkit.mjs'

const mac = process.platform === 'darwin'
export const name = mac ? 'a Mac' : 'Linux', home = homedir(), docs = join(home, 'Documents'), data = join(home, '.savrion')
export const programs = mac ? '/Applications/Savrion.app' : '/opt/savrion', exe = mac ? '/Applications/Savrion.app/Contents/MacOS/savrion' : '/opt/savrion/savrion'
const temp = process.env.RUNNER_TEMP, run = (program, args, options = {}) => spawnSync(program, args, { encoding: 'utf8', timeout: 60_000, ...options })
const must = (program, ...args) => execFileSync(program, args, { encoding: 'utf8', timeout: 600_000, stdio: ['ignore', 'pipe', 'pipe'], maxBuffer: 1 << 26 }).trim()
/// What the Dock or the menu gives a program. Nothing of the runner, and the short PATH.
const KEEP = ['HOME', 'USER', 'LOGNAME', 'LANG', 'DISPLAY', 'XAUTHORITY', 'XDG_RUNTIME_DIR', 'DBUS_SESSION_BUS_ADDRESS', '__CF_USER_TEXT_ENCODING', ...(mac ? ['TMPDIR'] : [])]
const person = () => ({ ...Object.fromEntries(KEEP.filter((k) => process.env[k]).map((k) => [k, process.env[k]])), SHELL: mac ? '/bin/zsh' : '/bin/bash', PATH: mac ? '/usr/bin:/bin:/usr/sbin:/sbin' : '/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/snap/bin' })
/// A terminal of the person: a shell that reads their settings.
const shell = (command, options) => run(mac ? '/bin/zsh' : '/bin/bash', ['-lic', command], { env: { ...person(), TERM: 'xterm-256color' }, stdio: ['ignore', 'pipe', 'pipe'], ...options })

const back = [], AWAY = '.away-newcomer'
const hide = (path) => { if (run('sudo', ['test', '-e', path]).status === 0) { must('sudo', 'mv', path, path + AWAY); back.push(() => { if (run('sudo', ['test', '-e', path]).status !== 0) must('sudo', 'mv', path + AWAY, path) }) } }
const show = (path) => { if (run('sudo', ['test', '-e', path + AWAY]).status === 0) must('sudo', 'mv', path + AWAY, path) }
/// Takes Git, Node and everything else of the runner out of sight, as on a new computer. The settings of its shells too.
export function clean() {
  for (const f of ['.bash_profile', '.bash_login', '.zprofile', '.zshrc', '.zshenv', '.nvm', '.npm-global', '.npmrc', '.local/bin', '.claude', '.codex', ...(mac ? ['.bashrc', '.profile'] : [])]) hide(join(home, f))
  for (const n of ['git', 'node', 'npm', 'npx', 'corepack', 'claude', 'codex']) for (const d of ['/usr/local/bin', '/opt/homebrew/bin', ...(mac ? [] : ['/usr/bin'])]) hide(join(d, n))
  if (mac) for (const f of ['/Applications/Xcode.app', '/Library/Developer/CommandLineTools']) hide(f)
  // Chrome asks for its terms before the first page, and those aren't ours to accept. Firefox shows the page.
  else for (const n of ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser', 'microsoft-edge', 'microsoft-edge-stable']) hide(join('/usr/bin', n))
  return ['git', 'node', 'npm', 'claude', 'codex'].filter((n) => shell(`command -v ${n}`).status === 0)
}
export function restore() { for (const f of back.reverse()) try { f() } catch (e) { console.log(`Not put back: ${e.message.split('\n')[0]}`) } }

export const screen = whole
let page = null
export const shot = async (file) => { if (!page) throw new Error('there is no window of Savrion'); await page.shot(file) }
const BROWSER = 'firefox|google-chrome|chromium|Safari|Google Chrome|Microsoft Edge'
export const browser = () => (mac ? run('ps', ['-axo', 'comm']).stdout.split('\n').filter((l) => /\/(Safari|Google Chrome|Firefox|Microsoft Edge)$/i.test(l)).map((l) => basename(l)) : run('xdotool', ['search', '--onlyvisible', '--class', 'firefox|chrome|chromium']).stdout.split('\n').filter(Boolean).map((w) => run('xdotool', ['getwindowname', w]).stdout.trim()))
export const noBrowser = () => { for (const n of mac ? ['Safari', 'Google Chrome', 'firefox', 'Microsoft Edge'] : ['firefox', 'firefox-bin', 'chrome', 'chromium']) run('pkill', ['-x', n]) }
const window = () => run('xdotool', ['search', '--all', '--onlyvisible', '--name', '^Savrion$']).stdout.split('\n').filter(Boolean)[0]
/// Another program is in front, as the terminal is after an install.
export const leave = async () => { if (mac) { run('open', ['-a', 'Finder']); await sleep(2000) } }
export const front = async () => (mac ? (await page.front()) === 'real' : run('xdotool', ['windowactivate', '--sync', window()]).status === 0)

const pids = (name) => run('pgrep', ['-f', `^${(mac ? '/Applications/Savrion.app/Contents/MacOS/' : '/opt/savrion/').replaceAll('.', '\\.')}${name}( |$)`]).stdout.split('\n').filter(Boolean).map(Number)
export const running = () => ['savrion', 'savrion-engine'].filter((n) => pids(n).length).join(', ')
/// Starts it as the Dock or the menu does. The driver of the page is all that comes with it.
export async function start(main) {
  if (main && page && pids('savrion').length) { if (mac) must('open', '-a', programs); else spawn(exe, [], { detached: true, stdio: 'ignore', env: person() }).unref(); return main }
  if (!mac) run('pkill', ['-x', 'WebKitWebDriver'])
  const got = await openWebkit({ program: exe, args: [], top: temp, said: join(temp, 'window.txt'), env: person(), pids: () => pids('savrion') }); page = got.page; return page
}
export function stop() { for (const n of ['savrion', 'savrion-engine']) for (const p of pids(n)) try { process.kill(p, 'SIGKILL') } catch { /* gone */ } page = null }

export async function install(w, setup) {
  if (mac) {
    // Safari's mark on the download, which macOS passes on to what is in it.
    must('xattr', '-w', 'com.apple.quarantine', '0083;00000000;Safari;', setup); must('open', setup); await sleep(8000); w.screen('disk-image')
    const from = readdirSync('/Volumes').find((v) => v.startsWith('Savrion')); if (!from) throw new Error('the disk image didn’t open')
    must('ditto', join('/Volumes', from, 'Savrion.app'), programs); must('xattr', '-w', 'com.apple.quarantine', '0083;00000000;Safari;', programs); run('hdiutil', ['detach', join('/Volumes', from)])
    // What everybody sees at the first double click. `open` waits for no answer.
    const said = run('open', [programs]); await sleep(6000); w.screen('macos-refuses'); w.say(`macOS said: ${(said.stderr || 'nothing in the terminal').trim()}. Running: ${running() || 'nothing'}`)
    for (const n of ['CoreServicesUIAgent', 'Finder']) run('pkill', ['-x', n]); await sleep(1500)
    // Open Anyway asks for a password, and nobody can type that here. This is what install.sh of the readme does.
    must('xattr', '-dr', 'com.apple.quarantine', programs)
  } else {
    // The .deb as the readme says.
    const r = run('sudo', ['apt-get', 'install', '--yes', setup], { timeout: 300_000 }); w.say(`\`sudo apt install ./${basename(setup)}\` ended with ${r.status}\n\n\`\`\`\n${(r.stdout + r.stderr).split('\n').filter(Boolean).slice(-6).join('\n')}\n\`\`\``)
    if (r.status) throw new Error('the package didn’t install')
  }
  return start()
}
/// The AppImage: a double click before and after it may run. Only looked at, and ended after a moment.
export async function image(w, file) {
  if (!file || !existsSync(file)) return
  const plain = join(home, 'Downloads', basename(file)); mkdirSync(join(home, 'Downloads'), { recursive: true }); must('cp', file, plain); must('chmod', '644', plain)
  w.say(`The AppImage as it comes from the browser: ${run(plain, [], { env: person() }).error?.message ?? 'it starts'}`); must('chmod', '755', plain)
  const p = spawn(plain, [], { stdio: ['ignore', 'pipe', 'pipe'], env: { ...person(), SAVRION_DATA: join(temp, 'image-data') }, detached: true }); let said = ''; for (const s of [p.stdout, p.stderr]) s.on('data', (d) => { said += d })
  await sleep(12_000); w.screen('appimage'); w.say(`With permission to run: ${p.exitCode === null ? 'it runs' : `it ended with ${p.exitCode}`}. It said: ${said.trim().slice(0, 600) || 'nothing'}`); try { process.kill(-p.pid, 'SIGKILL') } catch { /* gone */ }
  run('pkill', ['-f', 'usr/lib/savrion/savrion']); await sleep(1000)
}

export const commands = { claude: 'curl -fsSL https://claude.ai/install.sh | bash', codex: 'curl -fsSL https://chatgpt.com/codex/install.sh | sh' }
export async function terminal(w, name, command, log) {
  const said = await new Promise((done) => {
    const p = spawn(mac ? '/bin/zsh' : '/bin/bash', ['-lic', command], { env: { ...person(), TERM: 'xterm-256color' }, stdio: ['ignore', 'pipe', 'pipe'], detached: true }); let text = ''
    const late = setTimeout(() => { text += '\n(It never ended, so it was stopped after 9 minutes.)'; try { process.kill(-p.pid, 'SIGKILL') } catch { /* gone */ } }, 9 * 60_000)
    for (const s of [p.stdout, p.stderr]) s.on('data', (d) => { text += d }); p.once('close', (c) => { clearTimeout(late); done(`${text}\n(It ended with ${c}.)`) })
  })
  writeFileSync(log, said); return said.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '').split(/[\r\n]+/).filter((l) => l.trim() && !/no job control|cannot set terminal/.test(l))
}
/// The window of the system that chooses a folder.
export async function pickFolder(w, dir, first) {
  await sleep(3000); if (first) w.screen('choose-a-folder')
  if (mac) {
    const keys = (s) => { const r = run('osascript', ['-e', `tell application "System Events" to ${s}`], { timeout: 15_000 }); if (r.status) throw new Error(`this machine lets nobody type for a person: ${r.stderr.trim()}`) }
    keys('keystroke "g" using {command down, shift down}'); await sleep(1200); run('osascript', ['-e', `set the clipboard to "${dir}"`]); keys('keystroke "v" using {command down}'); await sleep(800); keys('key code 36'); await sleep(1200); keys('key code 36')
  } else {
    // A slash opens the line for a path in the dialog of GTK.
    must('xdotool', 'type', '--delay', '40', '/'); await sleep(600); must('xdotool', 'key', 'ctrl+a'); must('xdotool', 'type', '--delay', '25', dir); await sleep(600); must('xdotool', 'key', 'Return'); await sleep(900)
    if (run('xdotool', ['search', '--onlyvisible', '--name', 'Open|Select|Choose|Folder']).stdout.trim()) run('xdotool', ['key', 'Return'])
  }
}
export function noDialog() { if (mac) run('osascript', ['-e', 'tell application "System Events" to key code 53'], { timeout: 15_000 }); else run('xdotool', ['key', 'Escape']) }
/// Git as a person gets it here. Ubuntu: what the readme and the package of Savrion bring. Mac: Apple's tools, which `git` in a terminal offers.
export async function getGit(w) {
  // Their setup also makes them the chosen ones. The runner has chosen an Xcode, and with that one away its `git` says nothing.
  if (mac) {
    const was = run('xcode-select', ['-p']).stdout?.trim(); show('/Library/Developer/CommandLineTools'); must('sudo', 'xcode-select', '--switch', '/Library/Developer/CommandLineTools')
    if (was) back.unshift(() => must('sudo', 'xcode-select', '--switch', was)); w.say(`Apple’s command line tools are there now: ${run('/usr/bin/git', ['--version']).stdout.trim()}`); return
  }
  // The runner has a newer Git from elsewhere. This is the one of Ubuntu itself.
  const v = run('apt-cache', ['madison', 'git']).stdout.split('\n').map((l) => l.split('|').map((x) => x.trim())).find((l) => l[2] && !/ppa|launchpad/i.test(l[2]))?.[1]
  const r = run('sudo', ['apt-get', 'install', '--yes', '--reinstall', '--allow-downgrades', ...(v ? [`git=${v}`, `git-man=${v}`] : ['git'])], { timeout: 300_000 }); w.say(`\`sudo apt install git\` (${v ?? 'the version that apt chose'}) ended with ${r.status}: ${run('/usr/bin/git', ['--version']).stdout?.trim() || r.stderr.trim().slice(-300)}`)
}
/// A Git that is new enough, when the first one wasn't. Gives how.
export async function newerGit(w) { for (const f of mac ? ['/Applications/Xcode.app', '/usr/local/bin/git', '/opt/homebrew/bin/git'] : ['/usr/bin/git']) { if (!mac) run('sudo', ['mv', '/usr/bin/git', '/usr/bin/git.old']); show(f) } w.say(`A newer Git is there now: ${shell('git --version').stdout.trim()}`) }

/// The cross is part of the page on Linux. On a Mac this is its key.
export const cross = (t) => { if (mac) must('osascript', '-e', 'tell application "System Events" to keystroke "w" using {command down}'); else return t.click('.wins .win.close') }
export async function remove(w) {
  if (mac) { w.screen('remove'); w.gone(); stop(); await sleep(1500); must('sudo', 'mv', programs, join(temp, 'Trash-Savrion.app')); return }
  const r = run('sudo', ['apt-get', 'remove', '--yes', 'savrion'], { timeout: 120_000 }); w.say(`\`sudo apt remove savrion\` while it is open ended with ${r.status}. Running after it: ${running() || 'nothing'}`); await sleep(3000); w.screen('removed-while-open'); w.gone(); stop()
}
export const leftovers = () => (mac ? ['Library/Application Support/dev.savrion.desktop', 'Library/WebKit/dev.savrion.desktop', 'Library/WebKit/savrion', 'Library/Caches/dev.savrion.desktop', 'Library/Caches/savrion', 'Library/Preferences/dev.savrion.desktop.plist', 'Library/Saved Application State/dev.savrion.desktop.savedState'] : ['.local/share/dev.savrion.desktop', '.cache/dev.savrion.desktop', '.config/dev.savrion.desktop', '.config/autostart/dev.savrion.desktop', '.local/share/savrion', '.cache/savrion']).map((f) => [f, join(home, f)]).concat([['Claude Code', join(home, '.local/bin/claude')], ['Codex', join(home, '.local/bin/codex')]])

/// No way out to the internet, with the cable still in. It comes back by itself, whatever happens here.
export function cut(seconds) {
  const way = mac ? (/gateway: (\S+)/.exec(must('route', '-n', 'get', 'default')) ?? [])[1] : must('ip', '-4', 'route', 'show', 'default').split('\n')[0]
  if (!way) throw new Error('this machine has no usual way out')
  const [off, on] = mac ? ['route -n delete default', `route -n add default ${way}`] : [`ip route del ${way}`, `ip route add ${way}`]
  spawn('sudo', ['sh', '-c', `${off}; sleep ${seconds}; ${on}; sleep 5; ${on}`], { detached: true, stdio: 'ignore' }).unref()
}

/// Other ways in which people have the agents.
export const places = () => {
  // Homebrew needs Git itself.
  if (mac) for (const f of ['/Library/Developer/CommandLineTools', '/Applications/Xcode.app']) show(f)
  for (const f of ['.local/bin/claude', '.local/share/claude', '.local/bin/codex', '.codex/packages']) rmSync(join(home, f), { recursive: true, force: true })
  const rc = mac ? '.zshrc' : '.bashrc', was = existsSync(join(home, rc)) ? readFileSync(join(home, rc), 'utf8') : '', undo = () => writeFileSync(join(home, rc), was)
  const add = (line) => writeFileSync(join(home, rc), `${was}\n${line}\n`), node = 'export NVM_DIR="$HOME/.nvm"; . "$NVM_DIR/nvm.sh"', both = 'npm install -g @anthropic-ai/claude-code @openai/codex', off = 'npm uninstall -g @anthropic-ai/claude-code @openai/codex'
  const nvm = 'touch ~/.zshrc; curl -fsSL https://raw.githubusercontent.com/nvm-sh/nvm/v0.40.3/install.sh | bash'
  return [
    ['nvm', () => {}, `${nvm}; ${node}; nvm install 24; ${both}; command -v claude codex`, { typed: `${node}; ${off}`, undo: () => {} }],
    ['npm with a folder of its own', () => add(`export PATH="$HOME/my tools/bin:$PATH"`), `${node}; nvm use 24; ${both} --prefix "$HOME/my tools"; ls -l "$HOME/my tools/bin"`, { typed: 'rm -rf "$HOME/my tools"', undo }],
    ['npm with a folder of its own that is not in PATH', () => {}, `${node}; nvm use 24; ${both} --prefix "$HOME/elsewhere"; ls -l "$HOME/elsewhere/bin"`, { typed: 'rm -rf "$HOME/elsewhere"', undo }],
    ...(mac ? [['Homebrew', () => {}, 'B=$(ls /opt/homebrew/bin/brew /usr/local/bin/brew 2>/dev/null | head -1); $B install --cask claude-code codex; ls -l $($B --prefix)/bin/claude $($B --prefix)/bin/codex', { typed: 'B=$(ls /opt/homebrew/bin/brew /usr/local/bin/brew 2>/dev/null | head -1); $B uninstall --cask claude-code codex', undo }]] : []),
    ['a Claude Code and a Codex of last year', () => {}, `${node}; nvm use 24; npm install -g @anthropic-ai/claude-code@1.0.100 @openai/codex@0.50.0; claude --version; codex --version`, { typed: `${node}; ${off}`, undo }],
  ]
}
