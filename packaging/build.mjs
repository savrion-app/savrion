// Builds interface, engine, window and the program for speech, and makes the installer for Windows: target/packaging/Savrion-<version>-setup.exe
// node packaging/build.mjs
//   --with <folder>    uses savrion.exe, savrion-engine.exe and savrion-dictation.exe from there and builds nothing
//   --try <folder>     an installer for tests: no registry, no start menu, and that folder in place of the user's chats
//   --version <1.2.3>  with --try: another version than the one in Cargo.toml
//   --sign <command>   signs the three programs, the uninstaller and the installer: this command gets the file at its end
// SOURCE_DATE_EPOCH (seconds) gives every file in the installer that time, so two builds of one commit can match byte for byte.
// Needs Rust, Node, CMake (Visual Studio has it), and NSIS: set MAKENSIS, or have the copy that Tauri keeps. It downloads nothing but packages of the lock files.
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, utimesSync } from 'node:fs'
import { homedir } from 'node:os'
import { basename, join, resolve } from 'node:path'
import { buildPrivacy } from './build-privacy.mjs'
import { answers, cmake, speechArgs, speechEnv } from './speech.mjs'

const LIMIT = 40e6
const PROGRAMS = ['savrion.exe', 'savrion-engine.exe', 'savrion-dictation.exe']
const root = join(import.meta.dirname, '..'), out = join(root, 'target/packaging'), app = join(out, process.argv.includes('--try') ? 'app-try' : 'app')
const given = (name) => { const i = process.argv.indexOf(name); return i > 0 ? resolve(process.argv[i + 1]) : undefined }
const stop = (why) => { console.error(`\nStopped: ${why}`); process.exit(1) }
const run = (what, program, args, env = {}) => {
  console.log(`\n== ${what}`)
  const r = spawnSync(program, args, { cwd: root, stdio: 'inherit', windowsHide: true, env: { ...process.env, ...env } })
  if (r.error || r.status !== 0) stop(`${what} failed. ${r.error?.message ?? `Exit code ${r.status}`}`)
}
if (process.platform !== 'win32') stop('the installer is for Windows and is made on Windows.')

const told = process.argv.indexOf('--version') > 0 && process.argv.includes('--try') ? process.argv[process.argv.indexOf('--version') + 1] : null
const version = told ?? /\[workspace\.package\][^[]*?\nversion = "(.+?)"/.exec(readFileSync(join(root, 'Cargo.toml'), 'utf8').replace(/\r/g, ''))?.[1]
const numbers = /^\d+\.\d+\.\d+/.exec(version ?? '')?.[0] ?? stop('Cargo.toml has no version like 1.2.3.')
const makensis = [process.env.MAKENSIS, join(process.env.LOCALAPPDATA ?? '', 'tauri/NSIS/makensis.exe'), 'C:/Program Files (x86)/NSIS/makensis.exe'].find((f) => f && existsSync(f))
if (!makensis) stop('NSIS is missing. Set MAKENSIS to makensis.exe.')

let from = given('--with')
const target = resolve(root, process.env.CARGO_TARGET_DIR ?? 'target')
const privacy = buildPrivacy(homedir(), root, target, from)
const checkPaths = (name, bytes) => {
  const problem = privacy.problem(bytes)
  if (problem) stop(name + ' ' + problem + '. Rebuild with the packaging script.')
}
if (!from) {
  const tool = cmake() ?? stop('CMake is missing. It comes with the C++ tools of Visual Studio, or set CMAKE to cmake.exe.')
  // One line, because npm on Windows only starts through cmd. Nothing in it comes from outside.
  const npm = (what, line) => run(what, process.env.ComSpec ?? 'cmd.exe', ['/d', '/s', '/c', `npm --prefix ui ${line}`])
  if (process.env.CI || !existsSync(join(root, 'ui/node_modules'))) npm('Packages of the interface', 'ci --no-audit --no-fund')
  npm('Interface', 'run build')
  const flags = [
    // Otherwise it doesn't start on a computer without Microsoft's Visual C++ files.
    '-Ctarget-feature=+crt-static',
    // Rust puts the place of source files in the program, and with that the name of whoever builds it.
    ...privacy.flags,
    // The linker writes no build time, so the same source gives the same program. docs/RELEASE.md: compare two builds.
    '-Clink-arg=/Brepro',
  ]
  run('Engine and window', 'cargo', ['build', '--release', '--locked', '-j', '4', '-p', 'engine', '-p', 'savrion'], { CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') })
  run('Speech', 'cargo', speechArgs(), { CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f'), ...speechEnv(), CMAKE: tool })
  from = join(target, 'release')
}

rmSync(app, { recursive: true, force: true })
mkdirSync(app, { recursive: true })
for (const name of PROGRAMS) {
  const file = join(from, name)
  if (!existsSync(file)) stop(`${name} doesn't exist in the build folder.`)
  const bytes = readFileSync(file), has = (text) => bytes.includes(text) || bytes.includes(Buffer.from(text, 'utf16le'))
  // What only a test installs may come from a quick build.
  if (process.argv.includes('--try')) { copyFileSync(file, join(app, name)); continue }
  if (['VCRUNTIME140.dll', 'VCRUNTIME140_1.dll', 'MSVCP140.dll', 'VCOMP140.DLL'].some((dll) => has(dll))) stop(`${name} needs Visual C++ files that not every computer has.`)
  checkPaths(name, bytes)
  copyFileSync(file, join(app, name))
}
if (!process.argv.includes('--try')) {
  try { await answers(join(app, 'savrion-dictation.exe')) } catch (e) { stop(`savrion-dictation.exe doesn't work: ${e.message}.`) }
}
// Signing changes a file, so this comes before anything that looks at it: first the programs, then the uninstaller while setup is
// made, then setup itself. docs/RELEASE.md says how to get a certificate.
const i = process.argv.indexOf('--sign'), signer = i > 0 ? process.argv[i + 1] : null
const signed = (file) => { if (signer) { const r = spawnSync(`${signer} "${file}"`, { shell: true, stdio: 'inherit', windowsHide: true }); if (r.status !== 0) stop(`${basename(file)} couldn't be signed.`) } }
for (const name of PROGRAMS) {
  signed(join(app, name))
  if (signer && !process.argv.includes('--try')) checkPaths(name, readFileSync(join(app, name)))
}
copyFileSync(join(root, 'LICENSE'), join(app, 'LICENSE.txt'))
run('Licence texts', process.execPath, [join(import.meta.dirname, 'licences.mjs'), '--texts', join(app, 'third-party.txt')])

// NSIS keeps the time of each file it packs, and a checkout or copy gets a new one.
const epoch = process.env.SOURCE_DATE_EPOCH
if (epoch) {
  if (!/^\d+$/.test(epoch)) stop('SOURCE_DATE_EPOCH is not a number of seconds.')
  for (const name of readdirSync(app)) utimesSync(join(app, name), Number(epoch), Number(epoch))
}

const trying = given('--try')
const setup = join(out, `Savrion-${version}-setup${trying ? '-try' : ''}.exe`)
const set = { FILES: app, VERSION: version, NUMBERS: `${numbers}.0`, ICON: join(root, 'apps/desktop/icons/icon.ico'), OUT: setup, ...(signer && { SIGN: signer }), ...(trying && { TRY: 1, TRYDATA: trying }) }
run('Installer', makensis, ['/V2', '/WX', '/NOCONFIG', '/INPUTCHARSET', 'UTF8', ...Object.entries(set).map(([k, v]) => `/D${k}=${v}`), join(import.meta.dirname, 'setup.nsi')])

signed(setup)
const size = statSync(setup).size
if (size > LIMIT && !trying) stop(`the installer is ${(size / 1e6).toFixed(1)} MB, and the limit is ${LIMIT / 1e6}.`)
const installer = readFileSync(setup)
if (!trying) checkPaths(basename(setup), installer)
console.log(`\ntarget/packaging/${basename(setup)}\n${(size / 1e6).toFixed(2)} MB, the limit is ${LIMIT / 1e6}\nSHA-256 ${createHash('sha256').update(installer).digest('hex')}`)
