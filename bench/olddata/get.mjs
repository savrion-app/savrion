// Fetches the released programs from their public place and checks each file against the SHA-256 of the release, which also stands
// here. `node bench/olddata/get.mjs`, then the programs are in out-programs/<version>.
import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { exe, mac, PROGRAMS, runnable, say, sum, windows } from './lib.mjs'

const FILES = {
  '0.1.1': { win32: ['Savrion-0.1.1-setup.exe', 'a00a481292dad6f0fb22bd3fedb121e8c9c1c6b6acea1bceca2a601d2a792b5c'], linux: ['Savrion-linux-x64.tar.gz', '03b602166793a028b1f966caf131227e2c95dfd36069c917ae3e73c3e1558e5c'], darwin: ['Savrion-macos-x64.tar.gz', 'a7b3dba1215f0fc076dcef3dc4a6ec2bae9c3c3c26ed8223dc7412f0039422c9'] },
  '0.1.2': { win32: ['Savrion-0.1.2-setup.exe', 'c0fa31a360d2aa454cd866658dedc9e7da0772f0c237b6d041873d20384d8f75'], linux: ['Savrion-linux-x64.tar.gz', 'c19593af78cb66b725b3e986b49f3841516fc92a63b7b9f80626d7255e628ec6'], darwin: ['Savrion-macos-x64.tar.gz', '99ecb72b0e8431de8a39d7d4d79c082f5a032ab3256f1183bd4d4974df16ba21'] },
}
const find = (dir, name) => { for (const e of readdirSync(dir, { withFileTypes: true })) { const p = join(dir, e.name); if (e.isDirectory()) { const f = find(p, name); if (f) return f } else if (e.name === name) return p } }

for (const [v, all] of Object.entries(FILES)) {
  const to = join(PROGRAMS, v); if (existsSync(join(to, 'savrion-engine' + exe))) continue
  const [name, want] = all[process.platform], answer = await fetch(`https://github.com/savrion-app/savrion/releases/download/v${v}/${name}`)
  if (!answer.ok) throw new Error(`${name} of ${v}: ${answer.status}`)
  const bytes = Buffer.from(await answer.arrayBuffer()); if (sum(bytes) !== want) throw new Error(`${name} of ${v} has another SHA-256: ${sum(bytes)}`)
  const box = join(PROGRAMS, `box-${v}`); rmSync(box, { recursive: true, force: true }); mkdirSync(box, { recursive: true }); mkdirSync(to, { recursive: true })
  const file = join(PROGRAMS, `${v}-${name}`); writeFileSync(file, bytes)
  if (windows) execFileSync('7z', ['x', '-y', `-o${box}`, file], { stdio: 'ignore', windowsHide: true }); else execFileSync('tar', ['-xzf', file, '-C', box])
  for (const n of ['savrion', 'savrion-engine']) copyFileSync(find(box, n + exe), join(to, n + exe))
  runnable(to)
  // Out of its app the signature of the program names files that aren't there.
  if (mac) for (const n of ['savrion', 'savrion-engine']) execFileSync('codesign', ['--force', '--sign', '-', join(to, n)], { stdio: 'ignore' })
  say(`${v}: ${name} has the SHA-256 of the release${mac ? ', for Intel' : ''}. Its engine is ${readFileSync(join(to, 'savrion-engine' + exe)).length} bytes`)
}
