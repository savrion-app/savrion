// For the tests of the release steps: a small checkout, three builds and a release server, all made up. Never the release key.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { Worker } from 'node:worker_threads'
import { gzipSync } from 'node:zlib'

const from = join(import.meta.dirname, '..'), ours = (f) => readFileSync(join(from, f), 'utf8')
const put = (file, bytes) => { mkdirSync(dirname(file), { recursive: true }); writeFileSync(file, bytes) }
export const hash = (bytes) => createHash('sha256').update(bytes).digest('hex')
/// Git without the settings of whoever runs the test.
export const git = (root, ...args) => execFileSync('git', ['-C', root, '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid', '-c', 'core.autocrlf=false', ...args], { encoding: 'utf8', windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'], env: { ...process.env, GIT_CONFIG_GLOBAL: join(root, 'none'), GIT_CONFIG_NOSYSTEM: '1' } }).trim()
export const commit = (root) => { git(root, 'add', '--all'); git(root, 'commit', '-q', '--allow-empty', '-m', 'A test'); return git(root, 'rev-parse', 'HEAD') }

/// A checkout with only what a release reads: its version, and the real scripts and source.rs with the first key made up.
export function checkout(root, version, first, releases = 'http://127.0.0.1:9/') {
  mkdirSync(join(root, 'packaging'), { recursive: true })
  for (const f of ['owner.mjs', 'pick.ps1', 'NEW-KEY.cmd', 'check-release.mjs']) copyFileSync(join(from, 'packaging', f), join(root, 'packaging', f))
  put(join(root, 'packaging/mac/install.sh'), '#!/bin/sh\necho install\n')
  put(join(root, 'packaging/release.mjs'), ours('packaging/release.mjs').replace(/const OLD = '[0-9a-f]{128}'/, () => `const OLD = '${first}'`))
  numbered(root, version)
  put(join(root, 'apps/desktop/src/update/source.rs'), ours('apps/desktop/src/update/source.rs').replace(/"[0-9a-f]{128}"/, () => `"${first}"`)
    .replace(/(const LIST: &str = )"[.\w]+"/, '$1".txt"').replace(/(const RELEASES: &str = )"[^"]+"/, `$1"${releases}"`))
  git(root, 'init', '-q'); commit(root)
  return root
}
export function numbered(root, version) {
  put(join(root, 'Cargo.toml'), `[workspace.package]\nversion = "${version}"\n`)
  put(join(root, 'Cargo.lock'), `version = 4\n\n[[package]]\nname = "engine"\nversion = "${version}"\n\n[[package]]\nname = "savrion"\nversion = "${version}"\n\n[[package]]\nname = "serde"\nversion = "1.0.1"\nsource = "registry"\n`)
}

/// A Windows program with only a version in it.
export function exe(version) {
  const b = Buffer.alloc(64), [major, minor, patch] = version.split('.').map(Number)
  b.write('MZ'); b.write('bd04effe', 16, 'hex'); b.writeUInt16LE(minor, 24); b.writeUInt16LE(major, 26); b.writeUInt16LE(patch, 30)
  return b
}
/// What the three workflows make of this commit, as { artifact: { file: bytes } }.
export function builds(root) {
  const head = git(root, 'rev-parse', 'HEAD'), version = /version = "(.*)"/.exec(readFileSync(join(root, 'Cargo.toml'), 'utf8'))[1], key = /"([0-9a-f]{128})"/.exec(readFileSync(join(root, 'apps/desktop/src/update/source.rs'), 'utf8'))[1]
  const program = (system) => Buffer.from(`${system} ${key} <string>${version}</string><key>LSMinimumSystemVersion</key><string>11.0.0</string>`), sums = (files, mark) => Object.entries(files).map(([n, b]) => `${hash(b)} ${mark}${n}\n`).join('')
  const unsigned = (platform, file, b) => JSON.stringify({ what: `savrion ${platform}`, version, file, size: b.length, sha256: hash(b), news: ['Test build from GitHub Actions. Not a release.'] })
  const image = Buffer.alloc(64); image.writeUInt32BE(0x7f454c46, 0); image.write('AI', 8); image[10] = 2
  const windows = { [`Savrion-${version}-setup.exe`]: exe(version), 'programs/savrion.exe': program('windows'), 'programs/savrion-engine.exe': Buffer.from('engine'), 'programs/savrion-dictation.exe': Buffer.from('speech') }
  const mac = { 'Savrion-macos-arm64.dmg': Buffer.from('arm64 disk'), 'Savrion-macos-arm64.tar.gz': gzipSync(program('arm64')), 'Savrion-macos-x64.dmg': Buffer.from('x64 disk'), 'Savrion-macos-x64.tar.gz': gzipSync(program('x64')) }
  const linux = { 'Savrion-linux-x64.AppImage': image, [`savrion_${version}_amd64.deb`]: Buffer.from('!<arch>\ndebian-binary   0           0     0     100644  4         `\n2.0\n'), 'Savrion-linux-x64.tar.gz': gzipSync(program('linux')), [`savrion-${version}-1.x86_64.rpm`]: Buffer.from('an rpm') }
  return {
    [`savrion-${version}-windows-x64-unsigned`]: { ...windows, 'SHA256SUMS.txt': sums(windows, '*'), 'build-info.txt': `commit                       ${head}\nnode                         v24\n` },
    [`savrion-macos-${head}`]: { ...mac, 'SHA256SUMS.txt': sums(mac, ' '), ...Object.fromEntries(['arm64', 'x64'].map((a) => [`macos-${a}.unsigned.json`, unsigned(`macos-${a}`, `Savrion-macos-${a}.tar.gz`, mac[`Savrion-macos-${a}.tar.gz`])])) },
    [`savrion-linux-x64-${head}`]: { ...linux, 'SHA256SUMS.txt': sums(linux, ' '), 'linux-x64.unsigned.json': unsigned('linux-x64', 'Savrion-linux-x64.tar.gz', linux['Savrion-linux-x64.tar.gz']) },
  }
}
export const write = (dir, all) => { for (const [name, b] of Object.entries(all)) if (b instanceof Buffer || typeof b === 'string') put(join(dir, name), b); else write(join(dir, name), b) }
/// The release folder as it is before signing.
export function releaseFolder(root, dir) {
  const all = builds(root); write(join(dir, 'builds'), all)
  const files = Object.assign({}, ...Object.values(all)), debian = Object.keys(files).find((n) => n.endsWith('.deb'))
  for (const n of Object.keys(files)) if (/setup\.exe$|\.tar\.gz$|\.AppImage$/.test(n)) put(join(dir, 'sign-in', n), files[n])
  put(join(dir, 'sign-in/Savrion-linux-x64.deb'), files[debian]); put(join(dir, 'news.txt'), 'Faster\n')
  return dir
}

/// Gives the files of this folder at http://127.0.0.1:<port>/, also while the test itself waits for a program.
/// One connection for each file: a kept one is closed here after 5 seconds, and a test that waited longer would use it once more.
export async function serve(dir) {
  const worker = new Worker(`
    const { parentPort, workerData } = require('node:worker_threads'), fs = require('node:fs'), path = require('node:path')
    const server = require('node:http').createServer((q, a) => { a.setHeader('connection', 'close'); const f = path.join(workerData, path.basename(q.url)); fs.existsSync(f) ? a.end(fs.readFileSync(f)) : a.writeHead(404).end() })
    server.listen(0, '127.0.0.1', () => parentPort.postMessage(server.address().port))`, { eval: true, workerData: dir })
  const port = await new Promise((y, n) => { worker.once('message', y); worker.once('error', n) })
  return { at: `http://127.0.0.1:${port}/`, end: () => worker.terminate() }
}
/// What a released version says of itself to who asks whether there is a new one.
export const released = (dir, version) => put(join(dir, 'windows-x64.txt'), `${'0'.repeat(128)}\n${JSON.stringify({ what: 'savrion windows-x64', version })}`)
