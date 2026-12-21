// The unsigned body of a macOS update list, shaped like windows-x64.txt. Uploads and signs nothing.
//   node packaging/mac/manifest.mjs --arch arm64 --archive <Savrion-macos-arm64.tar.gz> --app <Savrion.app> --news <news.txt> --out <macos-arm64.unsigned.json>
// windows-x64.txt is one line of signature (hex) and then this JSON, signed as a whole by
// packaging/release.mjs with the offline key. The Mac list will be macos-<arch>.txt in the same
// form. This file holds exactly the bytes to sign. `release.mjs sign-all` checks its own bytes against it.
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { parseArgs } from 'node:util'

const workspace = resolve(import.meta.dirname, '../..')

/// The workspace version, as packaging/mac/bundle.mjs reads it for Info.plist.
export function workspaceVersion(cargoToml) {
  const section = /^\[workspace\.package\]\n([^[]*)/m.exec(cargoToml.replaceAll('\r', ''))?.[1]
  const version = /^version\s*=\s*"(\d+\.\d+\.\d+)"\s*$/m.exec(section ?? '')?.[1]
  if (!version) throw Error('Expected a three-part workspace version.')
  return version
}

/// Same rules as release.mjs: 1 to 12 lines of at most 200 characters, list marks removed.
export function newsLines(text) {
  const news = text.split(/\r?\n/).map((l) => l.replace(/^[-*]\s+/, '').trim()).filter(Boolean)
  if (!news.length || news.length > 12 || news.some((l) => l.length > 200))
    throw Error('What is new has 1 to 12 lines of at most 200 characters.')
  return news
}

/// Returns the exact bytes to sign.
export function manifest({ arch, archive, bytes, plist, cargoToml, news }) {
  if (!['arm64', 'x64'].includes(arch)) throw Error('The architecture is arm64 or x64.')
  const file = basename(archive)
  if (file !== `Savrion-macos-${arch}.tar.gz`) throw Error(`Expected Savrion-macos-${arch}.tar.gz, not ${file}.`)
  if (bytes.length < 2 || bytes[0] !== 0x1f || bytes[1] !== 0x8b) throw Error('The archive is not gzip.')
  const version = workspaceVersion(cargoToml)
  const shown = /<key>CFBundleShortVersionString<\/key>\s*<string>([^<]*)<\/string>/.exec(plist)?.[1]
  if (shown !== version) throw Error(`Info.plist says ${shown}, Cargo.toml says ${version}.`)
  // Same keys in the same order as windows-x64.txt.
  return Buffer.from(JSON.stringify({
    what: `savrion macos-${arch}`, version, file, size: bytes.length,
    sha256: createHash('sha256').update(bytes).digest('hex'), news: newsLines(news),
  }))
}

if (import.meta.main) {
  try {
    const { values: v } = parseArgs({ options: { arch: { type: 'string' }, archive: { type: 'string' }, app: { type: 'string' }, news: { type: 'string' }, out: { type: 'string' } } })
    if (!v.arch || !v.archive || !v.app || !v.news || !v.out) throw Error('Use --arch <arm64|x64> --archive <tar.gz> --app <Savrion.app> --news <text file> --out <file>')
    const body = manifest({
      arch: v.arch, archive: v.archive, bytes: readFileSync(v.archive),
      plist: readFileSync(join(v.app, 'Contents/Info.plist'), 'utf8'),
      cargoToml: readFileSync(join(workspace, 'Cargo.toml'), 'utf8'), news: readFileSync(v.news, 'utf8'),
    })
    writeFileSync(v.out, body, { flag: 'wx' })
    console.log(`Unsigned update list for macos-${v.arch} in ${v.out}. Sign it offline before any release.`)
  } catch (error) {
    console.error(error.message)
    process.exitCode = 1
  }
}
