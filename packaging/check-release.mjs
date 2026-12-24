// Is this whole release right? It changes nothing. docs/RELEASE.md has all steps, and says when to run this.
//   node packaging/check-release.mjs sign-in <folder>     the three builds, and the 6 files that are signed. Also by itself in owner.mjs ready
//   node packaging/check-release.mjs signed <folder>      and what came out of signing. Also by itself at the end of SIGN.cmd
//   node packaging/check-release.mjs upload <folder>      and everything that goes to GitHub
//   node packaging/check-release.mjs draft <folder>       and the same files, downloaded again from the draft to draft/
//   node packaging/check-release.mjs published <folder>   and what everybody gets now. It downloads that itself, without signing in
// `--no-old-mac-lists` after the folder, for the last three: macos-arm64.txt and macos-x64.txt are left out. See docs/RELEASE.md.
// Not for a version that has the first key itself: its own Macs read those two.
// Run it in a clean checkout of the commit that was built. The release folder holds:
//   builds/     what the three runs on GitHub made, each in a folder with the name that GitHub gives it
//   sign-in/, news.txt, signed/, upload/, draft/
import { execFileSync } from 'node:child_process'
import { createHash, createPublicKey, verify } from 'node:crypto'
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { gunzipSync } from 'node:zlib'

/// The versions for which the owner chose to keep the first key. They have one list for each system, `<platform>.txt`, signed with that
/// key. In every other version the first key means that `trust` was forgotten.
const FIRST_KEY_IN = ['0.2.0']
const root = join(import.meta.dirname, '..'), STAGES = ['sign-in', 'signed', 'upload', 'draft', 'published']
const hash = (bytes) => createHash('sha256').update(bytes).digest('hex')
const opened = (hex) => createPublicKey({ key: { kty: 'EC', crv: 'P-256', x: Buffer.from(hex.slice(0, 64), 'hex').toString('base64url'), y: Buffer.from(hex.slice(64), 'hex').toString('base64url') }, format: 'jwk' })
const newer = (a, b) => { const [x, y] = [a, b].map((v) => v.split('.').map(Number)), i = x.findIndex((n, i) => n !== y[i]); return i >= 0 && x[i] > y[i] }
async function get(url) {
  const answer = await fetch(url, { headers: { 'cache-control': 'no-cache' }, signal: AbortSignal.timeout(600_000) })
  if (!answer.ok) throw Error(`it answers ${answer.status}`)
  return Buffer.from(await answer.arrayBuffer())
}

/// Every reason why it isn't right, in plain sentences: none is good. `signed`: another folder than signed/, for signing itself.
/// `offline`: without the question which version is out now. `noOldMac`: the lists for a Mac that knows only the first key don't go to GitHub.
export async function check(stage, folder, { signed = join(folder, 'signed'), offline = false, noOldMac = false } = {}) {
  const wrong = new Set(), no = (line) => { wrong.add(line) }, until = STAGES.indexOf(stage)
  const text = (file) => readFileSync(join(root, file), 'utf8').replaceAll('\r', '')
  const source = text('apps/desktop/src/update/source.rs'), NEW = /const KEYS: &\[&str\] = &\[\s*"([0-9a-f]{128})",?\s*\];/.exec(source)?.[1], LIST = /const LIST: &str = "([.\w]+)";/.exec(source)?.[1]
  const RELEASES = /const RELEASES: &str = "([^"]+)";/.exec(source)?.[1], OLD = /const OLD = '([0-9a-f]{128})?'/.exec(text('packaging/release.mjs'))?.[1]
  const version = /^\[workspace\.package\]\n[^[]*?^version\s*=\s*"(\d+\.\d+\.\d+)"/m.exec(text('Cargo.toml'))?.[1]
  // ---------- the checkout. Without these nothing below says anything.
  if (!version) return ['Cargo.toml has no version of three numbers.']
  const first = !!OLD && NEW === OLD && LIST === '.txt' && FIRST_KEY_IN.includes(version)
  if (!NEW || !RELEASES || (!first && (NEW === OLD || LIST === '.txt'))) return ['source.rs still trusts the first key. Run `node packaging/release.mjs trust <public half>`, commit it, and build again.']
  const git = (...args) => execFileSync('git', ['-C', root, ...args], { encoding: 'utf8', windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] }).trim()
  let commit
  try { commit = git('rev-parse', 'HEAD'); if (git('status', '--porcelain')) no('This checkout has changes that aren’t in its commit.') } catch { return ['This isn’t a checkout of Git, so nothing says which commit was built.'] }
  // The packages of Savrion itself have no source.
  for (const p of text('Cargo.lock').split('\n\n')) {
    const [name, has] = ['name', 'version'].map((k) => new RegExp(`^${k} = "(.*)"$`, 'm').exec(p)?.[1])
    if (p.startsWith('[[package]]') && !/^source = /m.test(p) && has !== version) no(`Cargo.lock has version ${has} of ${name}, and Cargo.toml says ${version}.`)
  }

  // ---------- the files and lists of a release
  const setup = `Savrion-${version}-setup.exe`, debian = `savrion_${version}_amd64.deb`, archive = { 'macos-arm64': 'Savrion-macos-arm64.tar.gz', 'macos-x64': 'Savrion-macos-x64.tar.gz', 'linux-x64': 'Savrion-linux-x64.tar.gz' }
  const kinds = { 'windows-x64': setup, ...archive, 'linux-x64-appimage': 'Savrion-linux-x64.AppImage', 'linux-x64-deb': 'Savrion-linux-x64.deb' }, files = Object.values(kinds)
  const keys = first ? [['.txt', OLD, 'first']] : [...OLD ? [['.txt', OLD, 'old']] : [], [LIST, NEW, 'new']]
  const lists = Object.entries(kinds).flatMap(([platform, file]) => keys.map(([end, key, age]) => ({ name: platform + end, platform, file, key, age })))
  if (first && noOldMac) no(`Savrion ${version} has the first key, so its own Macs read macos-arm64.txt and macos-x64.txt too. Leave out --no-old-mac-lists.`)
  const goes = lists.filter((l) => !(noOldMac && l.age === 'old' && l.platform.startsWith('macos-')))
  const windows = `builds/savrion-${version}-windows-x64-unsigned`, mac = `builds/savrion-macos-${commit}`, linux = `builds/savrion-linux-x64-${commit}`
  const dmgs = ['Savrion-macos-arm64.dmg', 'Savrion-macos-x64.dmg'], rpm = `savrion-${version}-1.x86_64.rpm`, programs = ['savrion', 'savrion-engine', 'savrion-dictation'].map((p) => `programs/${p}.exe`)
  const at = (f) => f.startsWith('signed/') ? join(signed, f.slice(7)) : join(folder, f), read = (f) => existsSync(at(f)) ? readFileSync(at(f)) : null
  const sums = new Map(), sum = (f) => { if (!sums.has(f)) { const b = read(f); sums.set(f, b && hash(b)) } return sums.get(f) }
  /// Exactly these files are in a folder: none missing, and none twice under another name or of another version.
  const only = (dir, names) => {
    if (!existsSync(at(`${dir}/`))) return no(`The folder ${dir} is missing.`)
    const there = readdirSync(at(`${dir}/`), { recursive: true }).map((n) => n.replaceAll('\\', '/')).filter((n) => statSync(at(`${dir}/${n}`)).isFile())
    for (const n of names) if (!there.includes(n)) no(`${dir} has no ${n}.`)
    for (const n of there) if (!names.includes(n)) no(`${dir} has ${n}, which isn’t a part of Savrion ${version} there.`)
  }
  const same = (a, b) => { if (sum(a) && sum(b) && sum(a) !== sum(b)) no(`${a} isn’t the same file as ${b}.`) }
  /// SHA256SUMS.txt has each of these files once, with the right sum.
  const listed = (dir, names) => {
    const said = (read(`${dir}/SHA256SUMS.txt`)?.toString() ?? '').split('\n').filter(Boolean).map((l) => /^([0-9a-f]{64}) [ *](\S+)$/.exec(l) ?? no(`${dir}/SHA256SUMS.txt has a line that can’t be read.`)).filter(Boolean)
    for (const n of names) {
      const found = said.filter((l) => l[2] === n)
      if (found.length !== 1) no(`${dir}/SHA256SUMS.txt has ${n} ${found.length} times, and not once.`)
      else if (sum(`${dir}/${n}`) && found[0][1] !== sum(`${dir}/${n}`)) no(`${dir}/SHA256SUMS.txt has another sum for ${n}.`)
    }
    for (const l of said) if (!names.includes(l[2])) no(`${dir}/SHA256SUMS.txt has ${l[2]}, which isn’t a part of Savrion ${version} there.`)
  }
  /// The key is in every program that takes updates, so a build from before `trust` or of another key shows itself.
  const keyIn = (name, bytes) => {
    if (first) { if (!bytes.includes(OLD)) no(`${name} doesn’t trust the first key: it is from another build.`) } else if (!bytes.includes(NEW) || (OLD && bytes.includes(OLD))) no(`${name} doesn’t trust the new key only: it is from another build.`)
  }

  // ---------- the three builds
  const three = [windows, mac, linux].map((b) => b.slice(7)), had = existsSync(at('builds')) ? readdirSync(at('builds')) : []
  for (const b of three) if (!had.includes(b)) no(`builds has no ${b}.`)
  for (const b of had) if (!three.includes(b)) no(`builds has ${b}, which isn’t a build of Savrion ${version} at commit ${commit}.`)
  if (had.includes(three[0])) {
    only(windows, [setup, ...programs, 'build-info.txt', 'SHA256SUMS.txt']); listed(windows, [setup, ...programs])
    const info = read(`${windows}/build-info.txt`), exe = read(`${windows}/${setup}`), program = read(`${windows}/${programs[0]}`)
    if (info && /^commit\s+(\S+)/m.exec(info)?.[1] !== commit) no(`The Windows build is of another commit than ${commit}.`)
    if (exe) { const i = exe.indexOf(Buffer.from('bd04effe', 'hex')), is = i < 0 ? 'no version' : `version ${[10, 8, 14].map((n) => exe.readUInt16LE(i + n)).join('.')}`; if (is !== `version ${version}`) no(`${setup} has ${is} inside, and not ${version}.`) }
    if (program) keyIn(`${windows}/${programs[0]}`, program)
  }
  if (had.includes(three[1])) { const all = [archive['macos-arm64'], archive['macos-x64'], ...dmgs]; only(mac, [...all, 'macos-arm64.unsigned.json', 'macos-x64.unsigned.json', 'SHA256SUMS.txt']); listed(mac, all) }
  if (had.includes(three[2])) { const all = [kinds['linux-x64-appimage'], debian, archive['linux-x64'], rpm]; only(linux, [...all, 'linux-x64.unsigned.json', 'SHA256SUMS.txt']); listed(linux, all) }
  for (const [platform, file] of Object.entries(archive)) {
    const dir = platform === 'linux-x64' ? linux : mac, bytes = read(`${dir}/${file}`), said = read(`${dir}/${platform}.unsigned.json`)
    if (!bytes) continue
    let inside = Buffer.alloc(0); try { inside = gunzipSync(bytes) } catch { no(`${dir}/${file} can’t be unpacked.`); continue }
    keyIn(`${dir}/${file}`, inside)
    if (dir === mac && !inside.includes(`<string>${version}</string>`)) no(`${dir}/${file} isn’t version ${version}.`)
    // Copies up to 0.1.2 don't look which macOS a new version needs. Those on an old one may only get what starts there, and says what it needs.
    const needs = dir === mac && /<key>LSMinimumSystemVersion<\/key>\s*<string>(\d+)\.(\d+)[.\d]*<\/string>/.exec(inside)
    if (dir === mac && until >= 2 && goes.some((l) => l.age !== 'new' && l.platform === platform) && (!needs || +needs[1] > 11 || (+needs[1] === 11 && +needs[2] > 0))) no(`${file} needs macOS ${needs ? `${needs[1]}.${needs[2]}` : '(it doesn’t say)'}, and ${platform}.txt gives it to copies that don’t look at that. It has to start on macOS 11${first ? '' : ', or use --no-old-mac-lists without macos-arm64.txt and macos-x64.txt'}.`)
    let j = {}; try { j = JSON.parse(said ?? '{}') } catch { /* said below */ }
    if (said && (j.what !== `savrion ${platform}` || j.version !== version || j.size !== bytes.length || j.sha256 !== hash(bytes))) no(`${dir}/${platform}.unsigned.json isn’t about ${file} of ${version}.`)
  }

  // ---------- what is signed
  const from = { [setup]: windows, [archive['macos-arm64']]: mac, [archive['macos-x64']]: mac, [archive['linux-x64']]: linux, [kinds['linux-x64-appimage']]: linux, [kinds['linux-x64-deb']]: linux }
  only('sign-in', files)
  for (const f of files) same(`sign-in/${f}`, `${from[f]}/${f === kinds['linux-x64-deb'] ? debian : f}`)
  const news = (read('news.txt')?.toString() ?? '').split(/\r?\n/).map((l) => l.replace(/^[-*]\s+/, '').trim()).filter(Boolean)
  if (!news.length || news.length > 12 || news.some((l) => l.length > 200)) no('news.txt needs 1 to 12 lines of at most 200 letters.')
  if (!offline && stage !== 'signed' && stage !== 'published') {
    // What an installed Savrion compares with.
    try { const out = JSON.parse((await get(`${RELEASES}windows-x64.txt`)).subarray(129)).version; if (!newer(version, out)) no(`Version ${version} isn’t newer than ${out}, which is out now.`) } catch (e) { no(`It isn’t known which version is out now: ${e.message}.`) }
  }

  // ---------- after signing
  if (until >= 1) {
    only('signed', [...files, ...lists.map((l) => l.name)])
    for (const f of files) same(`signed/${f}`, `sign-in/${f}`)
    for (const l of lists) {
      const list = read(`signed/${l.name}`), bytes = read(`signed/${l.file}`), rest = list?.subarray(129)
      if (!list || !bytes) continue
      const good = list[128] === 10 && verify('sha256', rest, { key: opened(l.key), dsaEncoding: 'ieee-p1363' }, Buffer.from(list.toString('ascii', 0, 128), 'hex'))
      if (!good) { no(`signed/${l.name} isn’t signed with the ${l.age} key.`); continue }
      if (rest.toString() !== JSON.stringify({ what: `savrion ${l.platform}`, version, file: l.file, size: bytes.length, sha256: hash(bytes), news })) no(`signed/${l.name} isn’t about ${l.file} of ${version} with this news.`)
    }
  }

  // ---------- everything that goes to GitHub
  const install = 'install.sh', others = { [dmgs[0]]: mac, [dmgs[1]]: mac, [debian]: linux, [rpm]: linux }, all = [...files, ...goes.map((l) => l.name), ...Object.keys(others), install, 'SHA256SUMS.txt']
  if (until >= 2) {
    only('upload', all)
    for (const f of [...files, ...goes.map((l) => l.name)]) same(`upload/${f}`, `signed/${f}`)
    for (const [f, dir] of Object.entries(others)) same(`upload/${f}`, `${dir}/${f}`)
    const script = read(`upload/${install}`)
    if (script?.includes('\r')) no('upload/install.sh has the line ends of Windows, so it doesn’t run on a Mac.')
    else if (script && script.toString() !== text('packaging/mac/install.sh')) no('upload/install.sh isn’t the one of this commit.')
    listed('upload', [...files, ...Object.keys(others), install])
  }
  if (stage === 'draft') { only('draft', all); for (const f of all) same(`draft/${f}`, `upload/${f}`) }

  // ---------- what everybody gets
  if (stage === 'published') {
    const github = /^https:\/\/github\.com\/([^/]+\/[^/]+)\/releases\/latest\/download\/$/.exec(RELEASES)
    try {
      const now = JSON.parse(await get(github ? `https://api.github.com/repos/${github[1]}/releases/latest` : `${RELEASES}release.json`)), there = now.assets.map((a) => a.name)
      if (now.tag_name !== `v${version}`) no(`Latest is ${now.tag_name}, and not v${version}.`)
      for (const n of there) if (!all.includes(n)) no(`The release has ${n}, which isn’t a part of Savrion ${version}.`)
    } catch (e) { no(`The release can’t be read: ${e.message}.`) }
    for (const n of all) try { if (hash(await get(RELEASES + n)) !== sum(`upload/${n}`)) no(`Who downloads ${n} gets another file than the one in upload.`) } catch (e) { no(`${n} can’t be downloaded: ${e.message}.`) }
  }
  return [...wrong]
}

if (import.meta.main) {
  const [stage, folder, extra, ...rest] = process.argv.slice(2), noOldMac = extra === '--no-old-mac-lists'
  if (!STAGES.includes(stage) || !folder || rest.length || (extra && (!noOldMac || STAGES.indexOf(stage) < 2))) { console.error(`${STAGES.join(', ')}, and then the release folder. The first lines of packaging/check-release.mjs say more.`); process.exit(1) }
  const wrong = await check(stage, resolve(folder), { noOldMac })
  console.log(wrong.length ? `NOT READY\n${wrong.map((l) => `- ${l}`).join('\n')}` : `READY: ${stage} is right${noOldMac ? ', without the lists for a Mac that knows only the first key' : ''}.`)
  process.exitCode = wrong.length ? 1 : 0
}
