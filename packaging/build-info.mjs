// Prints the tools and inputs of a Windows build, so a build on GitHub and one on your own computer can be compared.
// node packaging/build-info.mjs
// The release workflow keeps this as build-info.txt next to the installer. docs/RELEASE.md: compare two builds.
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { cmake } from './speech.mjs'

const root = join(import.meta.dirname, '..')
const output = (program, args) => {
  const r = spawnSync(program, args, { cwd: root, encoding: 'utf8', windowsHide: true })
  return r.status === 0 ? r.stdout.trim() : 'unknown'
}
const shell = (line) => output(process.env.ComSpec ?? 'cmd.exe', ['/d', '/s', '/c', line])
const hash = (file) => createHash('sha256').update(readFileSync(join(root, file))).digest('hex')
const newest = (names) => names.filter((n) => /^\d+(\.\d+)+$/.test(n)).sort((a, b) => a.localeCompare(b, 'en', { numeric: true })).at(-1) ?? 'unknown'

// The Visual C++ tools that cargo finds: the newest Visual Studio with them, and its default version.
const vswhere = join(process.env['ProgramFiles(x86)'] ?? 'C:/Program Files (x86)', 'Microsoft Visual Studio/Installer/vswhere.exe')
const studio = existsSync(vswhere) ? output(vswhere, ['-latest', '-products', '*', '-requires', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '-property', 'installationPath']) : ''
const vcFile = join(studio, 'VC/Auxiliary/Build/Microsoft.VCToolsVersion.default.txt')
const vc = studio && existsSync(vcFile) ? readFileSync(vcFile, 'utf8').trim() : 'unknown'
// The Windows SDK that cargo finds: the newest one under Windows Kits 10.
const kits = /KitsRoot10\s+REG_SZ\s+(.+)/.exec(output('reg', ['query', 'HKLM\\SOFTWARE\\Microsoft\\Windows Kits\\Installed Roots', '/v', 'KitsRoot10']))?.[1]?.trim()
const sdk = kits && existsSync(join(kits, 'Lib')) ? newest(readdirSync(join(kits, 'Lib'))) : 'unknown'
const makensis = [process.env.MAKENSIS, join(process.env.LOCALAPPDATA ?? '', 'tauri/NSIS/makensis.exe'), 'C:/Program Files (x86)/NSIS/makensis.exe'].find((f) => f && existsSync(f))

const cmakeTool = cmake()

const lines = [
  ['commit', output('git', ['rev-parse', 'HEAD'])],
  ['SOURCE_DATE_EPOCH', process.env.SOURCE_DATE_EPOCH ?? 'not set'],
  ['windows', output('cmd.exe', ['/d', '/c', 'ver']).replace(/^.*\[|\].*$/g, '')],
  ['runner image', process.env.ImageVersion ? `${process.env.ImageOS ?? ''} ${process.env.ImageVersion}`.trim() : 'not a GitHub runner'],
  ['node', process.version],
  ['npm', shell('npm --version')],
  ['rustc', output('rustc', ['-V'])],
  ['cargo', output('cargo', ['-V'])],
  ['visual c++ tools', vc],
  ['windows sdk', sdk],
  ['cmake', cmakeTool ? output(cmakeTool, ['--version']).split(/\r?\n/)[0].replace('cmake version ', '') : 'not found'],
  ['makensis', makensis ? output(makensis, ['-VERSION']) : 'not found'],
  ['Cargo.lock sha256', hash('Cargo.lock')],
  ['ui/package-lock.json sha256', hash('ui/package-lock.json')],
]
for (const [name, value] of lines) console.log(`${name.padEnd(28)} ${value}`)
