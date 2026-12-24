// The program that writes down speech (crates/dictation), for every installer. It compiles C++, so it needs CMake.
// node packaging/speech.mjs build [--target <triple>]   Mac and Linux. On Windows build.mjs does it, with its own Rust flags.
// node packaging/speech.mjs check <program>             starts it without a model and without a microphone, and reads its answer
import { spawn, spawnSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'

export const SPEECH = 'savrion-dictation'
const root = join(import.meta.dirname, '..')
/// Its C++ calculates with parts of Accelerate that came with this macOS. The window starts from an older one on, and then leaves
/// this program alone (apps/desktop/src/older_mac.rs).
export const OLDEST_MAC = '13.3'

/// What cargo gets. Apart from the engine and the window, so that these stay the same with or without it.
export const speechArgs = (target) => ['build', '--release', '--locked', '-j', '4', '-p', 'dictation', '--features', 'dictation/speech', ...(target ? ['--target', target] : [])]

/// C++ writes the place of its source files in the program too, and Rust's own flags don't reach it. Names of hidden classes are
/// made from that place, so without this a build in another home folder also gives other bytes.
export function speechEnv(platform = process.platform, env = process.env, home = homedir()) {
  const cargo = env.CARGO_HOME || (platform === 'win32' ? home + '\\.cargo' : home + '/.cargo')
  if (/\s/.test(cargo)) throw Error('The folder of cargo has a space in its name. Set CARGO_HOME to one without.')
  const flag = platform === 'win32' ? `/d1trimfile:${cargo.replaceAll('/', '\\').replace(/\\$/, '')}\\` : `-ffile-prefix-map=${cargo.replace(/\/$/, '')}=cargo`
  const add = (name) => [env[name], flag].filter(Boolean).join(' ')
  return {
    CFLAGS: add('CFLAGS'), CXXFLAGS: add('CXXFLAGS'),
    // CMake would ask for the Visual C++ files that not every computer has, and build.mjs links without them.
    ...(platform === 'win32' && { CMAKE_ARGS: [env.CMAKE_ARGS, '-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded'].filter(Boolean).join(' ') }),
  }
}

/// CMake of the path, or the one that comes with Visual Studio. Nothing when there is none.
export function cmake() {
  const works = (file) => spawnSync(file, ['--version'], { windowsHide: true }).status === 0
  if (process.env.CMAKE) return process.env.CMAKE
  if (works('cmake')) return 'cmake'
  const vswhere = join(process.env['ProgramFiles(x86)'] ?? 'C:/Program Files (x86)', 'Microsoft Visual Studio/Installer/vswhere.exe')
  if (process.platform !== 'win32' || !existsSync(vswhere)) return undefined
  const found = spawnSync(vswhere, ['-latest', '-products', '*', '-requires', 'Microsoft.VisualStudio.Component.VC.CMake.Project', '-find', 'Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin/cmake.exe'], { encoding: 'utf8', windowsHide: true })
  return found.stdout?.split(/\r?\n/).find((f) => f && existsSync(f))
}

/// The pretend recogniser shows that sound goes in and words come out. Then the real one gets a file that is no model, so its C++
/// has run on this computer too. The input stays open: the program ends at once when that closes.
export async function answers(program) {
  const ask = (args, body) => new Promise((done, fail) => {
    const p = spawn(program, args, { windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'] })
    const late = setTimeout(() => { p.kill(); fail(Error('it gives no answer')) }, 30_000)
    let out = ''
    p.stdout.on('data', (d) => { out += d })
    p.stdin.on('error', () => {})
    p.once('error', (e) => { clearTimeout(late); fail(e) })
    p.once('close', (code, signal) => {
      clearTimeout(late)
      if (code !== 0) return fail(Error(`it ended with ${signal ?? code}`))
      done(out.trim().split(/\r?\n/).filter(Boolean).map((line) => JSON.parse(line)))
    })
    if (body) p.stdin.write(body)
  })
  const second = Buffer.alloc(32000)
  for (let i = 0; i < 16000; i++) second.writeInt16LE(Math.round(8000 * Math.sin(i / 5)), 2 * i)
  const part = (kind, b) => { const head = Buffer.alloc(5); head[0] = kind; head.writeUInt32LE(b.length, 1); return Buffer.concat([head, b]) }
  const words = await ask(['--fake'], Buffer.concat([part(1, second), part(2, Buffer.alloc(0))]))
  if (words.map((w) => w.is).join() !== 'ready,words,done') throw Error('sound doesn\'t become words: ' + JSON.stringify(words))
  const refused = await ask(['--model', join(root, 'LICENSE')])
  if (JSON.stringify(refused) !== '[{"is":"failed","why":"model"}]') throw Error('a file that is no model gives ' + JSON.stringify(refused))
}

if (import.meta.main) {
  const [what, ...rest] = process.argv.slice(2)
  try {
    if (what === 'check' && rest.length === 1) {
      await answers(resolve(rest[0]))
      console.log('The speech program starts, listens and answers.')
    } else if (what === 'build' && process.platform !== 'win32' && (!rest.length || (rest.length === 2 && rest[0] === '--target'))) {
      const tool = cmake()
      if (!tool) throw Error('CMake is missing.')
      const r = spawnSync('cargo', speechArgs(rest[1]), { cwd: root, stdio: 'inherit', env: { ...process.env, ...speechEnv(), ...(process.platform === 'darwin' && { MACOSX_DEPLOYMENT_TARGET: OLDEST_MAC }), CMAKE: tool } })
      if (r.status !== 0) throw Error(r.error?.message ?? `cargo ended with ${r.status}`)
    } else throw Error('Use build [--target <triple>] on a Mac or Linux, or check <program>')
  } catch (e) {
    console.error(`${SPEECH}: ${e.message}`)
    process.exitCode = 1
  }
}
