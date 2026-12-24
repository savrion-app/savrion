// Checks packaging/check-release.mjs with made-up releases and keys made here: one test for every way a release can be wrong.
// Never the release key. Opens no window, and asks nobody outside this computer.
//   node packaging/test-check-release.mjs
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { appendFileSync, copyFileSync, cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync, unlinkSync, writeFileSync } from 'node:fs'
import { rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test, { after } from 'node:test'
import { pathToFileURL } from 'node:url'
import { gunzipSync, gzipSync } from 'node:zlib'
import { checkout, commit, exe, git, hash, numbered, released, releaseFolder, serve } from './made-up-release.mjs'

const top = mkdtempSync(join(tmpdir(), 'savrion-check-')), site = join(top, 'site'); mkdirSync(site)
const server = await serve(site)
after(async () => { await server.end(); await rm(top, { recursive: true, force: true }) })
const STAGES = ['sign-in', 'signed', 'upload', 'draft', 'published'], V = '0.2.0', env = { ...process.env, SAVRION_KEY_PASSWORD: 'a test password only' }
const tool = (root, script, ...args) => { const r = spawnSync(process.execPath, [join(root, 'packaging', script), ...args], { env, encoding: 'utf8', windowsHide: true, input: '' }); return { good: r.status === 0, said: r.stdout + r.stderr } }
const must = (...args) => { const r = tool(...args); assert.ok(r.good, r.said); return r.said }

const old = join(top, 'old.pem'), fresh = join(top, 'new.pem'), stranger = join(top, 'stranger.pem')
const half = (file) => must(join(import.meta.dirname, '..'), 'release.mjs', 'key', file).trim().split('\n').at(-1).trim()
const [OLD, NEW, OTHER] = [old, fresh, stranger].map(half)
const trusted = (name, version = V) => { const root = checkout(join(top, name), version, OLD, server.at); must(root, 'release.mjs', 'trust', NEW); commit(root); return root }
const root = trusted('checkout'), HEAD = git(root, 'rev-parse', 'HEAD'), good = releaseFolder(root, join(top, 'good'))
const checker = async (at) => (await import(pathToFileURL(join(at, 'packaging/check-release.mjs')))).check, check = await checker(root)

const sign = (at, dir, out = join(dir, 'signed')) => { for (const [key, name] of [[old, 'OLD'], [fresh, 'NEW']]) must(at, 'release.mjs', 'sign-all', join(dir, 'sign-in'), key, join(dir, 'news.txt'), '--key', name, '--out', out) }
sign(root, good)
const win = `builds/savrion-${V}-windows-x64-unsigned`, mac = `builds/savrion-macos-${HEAD}`, linux = `builds/savrion-linux-x64-${HEAD}`, deb = `savrion_${V}_amd64.deb`, rpm = `savrion-${V}-1.x86_64.rpm`, setup = `Savrion-${V}-setup.exe`
cpSync(join(good, 'signed'), join(good, 'upload'), { recursive: true })
for (const f of [`${mac}/Savrion-macos-arm64.dmg`, `${mac}/Savrion-macos-x64.dmg`, `${linux}/${deb}`, `${linux}/${rpm}`]) copyFileSync(join(good, f), join(good, 'upload', f.split('/').at(-1)))
copyFileSync(join(root, 'packaging/mac/install.sh'), join(good, 'upload/install.sh'))
const isList = (n) => /^(windows|macos|linux)-.*\.txt$/.test(n), sums = (dir) => writeFileSync(join(dir, 'SHA256SUMS.txt'), readdirSync(dir).filter((n) => n !== 'SHA256SUMS.txt' && !isList(n)).map((n) => `${hash(readFileSync(join(dir, n)))}  ${n}\n`).join(''))
sums(join(good, 'upload')); cpSync(join(good, 'upload'), join(good, 'draft'), { recursive: true })

test('a whole release is right at every step', async () => {
  released(site, '0.1.2')
  assert.equal(readdirSync(join(good, 'sign-in')).length, 6); assert.equal(readdirSync(join(good, 'signed')).length, 18); assert.equal(readdirSync(join(good, 'upload')).length, 24)
  for (const stage of ['sign-in', 'signed', 'upload', 'draft']) assert.deepEqual(await check(stage, good), [], stage)
  const r = tool(root, 'check-release.mjs', 'draft', good); assert.ok(r.good); assert.equal(r.said, 'READY: draft is right.\n')
  assert.ok(!tool(root, 'check-release.mjs', 'everything', good).good)
  released(site, V); const no = tool(root, 'check-release.mjs', 'upload', good); assert.ok(!no.good); assert.match(no.said, /^NOT READY\n- Version 0\.2\.0 isn’t newer/)
})

let n = 0
/// One thing is changed in a copy of the good release, and this sentence comes. `f` gets the paths in it.
const wrong = (name, stage, change, says) => test(name, async () => {
  const dir = join(top, `wrong ${++n}`); cpSync(good, dir, { recursive: true }); released(site, '0.1.2')
  const p = (f) => join(dir, f)
  await change({ dir, p, drop: (f) => unlinkSync(p(f)), edit: (f, to) => writeFileSync(p(f), to(readFileSync(p(f), 'latin1')), 'latin1'), more: (f) => appendFileSync(p(f), 'x'), copy: (a, b) => copyFileSync(p(a), p(b)) })
  const said = await check(stage, dir)
  assert.ok(said.some((l) => says.test(l)), `${says} isn’t in:\n${said.join('\n')}`)
})
const has = (text) => new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))

// ---------- the builds
wrong('a build is missing', 'sign-in', ({ p }) => renameSync(p(mac), p('mac')), has(`builds has no savrion-macos-${HEAD}.`))
wrong('a build of another commit', 'sign-in', ({ p }) => renameSync(p(linux), p(`builds/savrion-linux-x64-${'a'.repeat(40)}`)), /builds has savrion-linux-x64-a{40}, which isn’t a build of Savrion 0\.2\.0 at commit/)
wrong('two builds of one system', 'sign-in', ({ p }) => cpSync(p(win), p('builds/savrion-0.1.2-windows-x64-unsigned'), { recursive: true }), /builds has savrion-0\.1\.2-windows-x64-unsigned, which isn’t a build/)
wrong('the Windows build is of another commit', 'sign-in', ({ edit }) => edit(`${win}/build-info.txt`, (t) => t.replace(HEAD, 'b'.repeat(40))), /Windows build is of another commit/)
wrong('the Windows installer has another version inside', 'sign-in', ({ p }) => { for (const f of [`${win}/${setup}`, `sign-in/${setup}`]) writeFileSync(p(f), exe('0.1.2')) }, /has version 0\.1\.2 inside, and not 0\.2\.0/)
wrong('the Windows build is from before the new key', 'sign-in', ({ edit }) => edit(`${win}/programs/savrion.exe`, (t) => t.replace(NEW, OLD)), /programs\/savrion\.exe doesn’t trust the new key only/)
for (const [name, dir, file] of [['Mac', mac, 'Savrion-macos-x64.tar.gz'], ['Linux', linux, 'Savrion-linux-x64.tar.gz']]) {
  wrong(`the ${name} build trusts another key`, 'sign-in', ({ p }) => writeFileSync(p(`${dir}/${file}`), gzipSync(`${OTHER} <string>${V}</string>`)), has(`${file} doesn’t trust the new key only`))
  wrong(`the ${name} build still trusts the first key too`, 'sign-in', ({ p }) => writeFileSync(p(`${dir}/${file}`), gzipSync(`${NEW} ${OLD} <string>${V}</string>`)), has(`${file} doesn’t trust the new key only`))
  wrong(`the ${name} archive can’t be unpacked`, 'sign-in', ({ p }) => writeFileSync(p(`${dir}/${file}`), 'broken'), has(`${file} can’t be unpacked`))
}
wrong('the Mac build has another version inside', 'sign-in', ({ p }) => writeFileSync(p(`${mac}/Savrion-macos-arm64.tar.gz`), gzipSync(`${NEW} <string>0.1.2</string>`)), /Savrion-macos-arm64\.tar\.gz isn’t version 0\.2\.0/)
wrong('the Linux build has another version', 'sign-in', ({ edit }) => edit(`${linux}/linux-x64.unsigned.json`, (t) => t.replace(V, '0.1.2')), /linux-x64\.unsigned\.json isn’t about/)
for (const [dir, file] of [[win, setup], [mac, 'Savrion-macos-arm64.dmg'], [linux, rpm]]) {
  wrong(`a download is missing: ${file}`, 'sign-in', ({ drop }) => drop(`${dir}/${file}`), has(`${dir} has no ${file}.`))
  wrong(`a download came in broken: ${file}`, 'sign-in', ({ more }) => more(`${dir}/${file}`), has(`${dir}/SHA256SUMS.txt has another sum for ${file}.`))
}
wrong('a download is there twice', 'sign-in', ({ copy }) => copy(`${linux}/${deb}`, `${linux}/savrion_${V}_amd64 (1).deb`), /_amd64 \(1\)\.deb, which isn’t a part/)

// ---------- before signing
for (const f of [setup, 'Savrion-macos-arm64.tar.gz', 'Savrion-macos-x64.tar.gz', 'Savrion-linux-x64.tar.gz', 'Savrion-linux-x64.AppImage', 'Savrion-linux-x64.deb']) {
  wrong(`a system is missing before signing: ${f}`, 'sign-in', ({ drop }) => drop(`sign-in/${f}`), has(`sign-in has no ${f}.`))
  wrong(`a file of another build before signing: ${f}`, 'sign-in', ({ more }) => more(`sign-in/${f}`), has(`sign-in/${f} isn’t the same file as builds/`))
}
wrong('an older version beside the new one', 'sign-in', ({ copy }) => copy(`sign-in/${setup}`, 'sign-in/Savrion-0.1.2-setup.exe'), /sign-in has Savrion-0\.1\.2-setup\.exe, which isn’t a part/)
wrong('no sign-in folder', 'sign-in', ({ p }) => renameSync(p('sign-in'), p('sign')), /folder sign-in is missing/)
wrong('nothing in news.txt', 'sign-in', ({ p }) => writeFileSync(p('news.txt'), '\n'), /news\.txt needs 1 to 12 lines/)
wrong('news with a line that is too long', 'sign-in', ({ p }) => writeFileSync(p('news.txt'), 'x'.repeat(201)), /news\.txt needs 1 to 12 lines/)
wrong('this version is out already', 'sign-in', () => released(site, V), /Version 0\.2\.0 isn’t newer than 0\.2\.0/)
wrong('a newer version is out', 'upload', () => released(site, '0.10.0'), /Version 0\.2\.0 isn’t newer than 0\.10\.0/)
wrong('nobody can say which version is out', 'sign-in', () => unlinkSync(join(site, 'windows-x64.txt')), /isn’t known which version is out now: it answers 404/)

// ---------- after signing
for (const platform of ['windows-x64', 'macos-arm64', 'macos-x64', 'linux-x64', 'linux-x64-appimage', 'linux-x64-deb']) for (const end of ['.txt', '.2.txt']) {
  wrong(`a list is missing: ${platform}${end}`, 'signed', ({ drop }) => drop(`signed/${platform}${end}`), has(`signed has no ${platform}${end}.`))
}
wrong('a list has the signature of the other key', 'signed', ({ copy }) => copy('signed/windows-x64.txt', 'signed/windows-x64.2.txt'), /windows-x64\.2\.txt isn’t signed with the new key/)
wrong('and the other way around', 'signed', ({ copy }) => copy('signed/windows-x64.2.txt', 'signed/windows-x64.txt'), /windows-x64\.txt isn’t signed with the old key/)
wrong('a list was changed after signing', 'signed', ({ edit }) => edit('signed/macos-x64.2.txt', (t) => t.replace('Faster', 'Slower')), /macos-x64\.2\.txt isn’t signed with the new key/)
wrong('a list without its signature', 'signed', ({ edit }) => edit('signed/macos-x64.txt', (t) => t.slice(129)), /macos-x64\.txt isn’t signed with the old key/)
wrong('a list of another system', 'signed', ({ copy }) => copy('signed/macos-x64.2.txt', 'signed/macos-arm64.2.txt'), /macos-arm64\.2\.txt isn’t about Savrion-macos-arm64\.tar\.gz/)
wrong('a list of another build, with its size and sum', 'signed', ({ dir, p }) => { writeFileSync(p('sign-in/Savrion-linux-x64.AppImage'), Buffer.concat([readFileSync(p('sign-in/Savrion-linux-x64.AppImage')), Buffer.from('x')])); sign(root, dir, p('again')); copyFileSync(p('again/linux-x64-appimage.2.txt'), p('signed/linux-x64-appimage.2.txt')) }, /linux-x64-appimage\.2\.txt isn’t about Savrion-linux-x64\.AppImage/)
wrong('a list of an older version', 'signed', ({ dir, p }) => { const before = trusted(`older ${n}`, '0.1.2'), at = releaseFolder(before, p('older')); sign(before, at); copyFileSync(join(at, 'signed/macos-arm64.txt'), p('signed/macos-arm64.txt')) }, /macos-arm64\.txt isn’t about/)
wrong('the news changed after signing', 'signed', ({ p }) => writeFileSync(p('news.txt'), 'Other news'), /isn’t about .* with this news/)
wrong('a file changed after signing', 'signed', ({ more }) => more('signed/Savrion-linux-x64.deb'), /signed\/Savrion-linux-x64\.deb isn’t the same file as sign-in/)
wrong('a file too many after signing', 'signed', ({ copy }) => copy('signed/windows-x64.txt', 'signed/windows-x64 (1).txt'), /signed has windows-x64 \(1\)\.txt/)

// ---------- what goes to GitHub
for (const f of ['Savrion-macos-arm64.dmg', 'Savrion-macos-x64.dmg', deb, rpm, 'install.sh', 'SHA256SUMS.txt', 'linux-x64-deb.2.txt', setup]) wrong(`it isn’t in upload: ${f}`, 'upload', ({ drop }) => drop(`upload/${f}`), has(`upload has no ${f}.`))
wrong('a .dmg of another build', 'upload', ({ p, more }) => { more('upload/Savrion-macos-x64.dmg'); sums(p('upload')) }, /upload\/Savrion-macos-x64\.dmg isn’t the same file as builds/)
wrong('the .deb under its own name is of another build', 'upload', ({ p, more }) => { more(`upload/${deb}`); sums(p('upload')) }, /_amd64\.deb isn’t the same file as builds/)
wrong('a list was changed on the way', 'upload', ({ copy }) => copy('upload/macos-x64.txt', 'upload/linux-x64.txt'), /upload\/linux-x64\.txt isn’t the same file as signed/)
wrong('install.sh with the line ends of Windows', 'upload', ({ p, edit }) => { edit('upload/install.sh', (t) => t.replaceAll('\n', '\r\n')); sums(p('upload')) }, /install\.sh has the line ends of Windows/)
wrong('install.sh of another commit', 'upload', ({ p, more }) => { more('upload/install.sh'); sums(p('upload')) }, /install\.sh isn’t the one of this commit/)
wrong('a sum is wrong', 'upload', ({ edit }) => edit('upload/SHA256SUMS.txt', (t) => 'f'.repeat(64) + t.slice(64)), /upload\/SHA256SUMS\.txt has another sum for/)
wrong('a sum is missing', 'upload', ({ edit }) => edit('upload/SHA256SUMS.txt', (t) => t.slice(t.indexOf('\n') + 1)), /SHA256SUMS\.txt has \S+ 0 times/)
wrong('a sum is there twice', 'upload', ({ edit }) => edit('upload/SHA256SUMS.txt', (t) => t + t.slice(0, t.indexOf('\n') + 1)), /SHA256SUMS\.txt has \S+ 2 times/)
wrong('a sum of something else', 'upload', ({ edit }) => edit('upload/SHA256SUMS.txt', (t) => `${t}${'0'.repeat(64)}  Savrion-0.1.2-setup.exe\n`), /SHA256SUMS\.txt has Savrion-0\.1\.2-setup\.exe, which isn’t a part/)
wrong('the sums are no list', 'upload', ({ edit }) => edit('upload/SHA256SUMS.txt', (t) => t.replaceAll('\n', '\r\n')), /has a line that can’t be read/)
wrong('the draft misses a file', 'draft', ({ drop }) => drop('draft/windows-x64.2.txt'), /draft has no windows-x64\.2\.txt/)
wrong('the draft has a file of an earlier try', 'draft', ({ copy }) => copy('upload/macos-x64.txt', 'draft/old.txt'), /draft has old\.txt/)
wrong('the draft has another file under this name', 'draft', ({ more }) => more(`draft/${rpm}`), /\.rpm isn’t the same file as upload/)

// ---------- a Mac that is too old for the new version
const OLD_MAC = ['macos-arm64.txt', 'macos-x64.txt'], without = (dir, stage) => { for (const d of stage === 'draft' ? ['upload', 'draft'] : ['upload']) for (const f of OLD_MAC) unlinkSync(join(dir, d, f)) }
/// The good release, whose apps need this macOS.
function needs(dir, version) {
  const at = join(dir, mac)
  for (const a of ['arm64', 'x64']) {
    const f = `Savrion-macos-${a}.tar.gz`, b = gzipSync(gunzipSync(readFileSync(join(at, f))).toString().replace('11.0.0', version)); for (const d of [at, join(dir, 'sign-in')]) writeFileSync(join(d, f), b)
    const j = join(at, `macos-${a}.unsigned.json`); writeFileSync(j, JSON.stringify({ ...JSON.parse(readFileSync(j, 'utf8')), size: b.length, sha256: hash(b) }))
  }
  writeFileSync(join(at, 'SHA256SUMS.txt'), readdirSync(at).filter((n) => /\.(dmg|gz)$/.test(n)).map((n) => `${hash(readFileSync(join(at, n)))}  ${n}\n`).join(''))
  rmSync(join(dir, 'signed'), { recursive: true }); sign(root, dir); for (const f of readdirSync(join(dir, 'signed'))) copyFileSync(join(dir, 'signed', f), join(dir, 'upload', f)); sums(join(dir, 'upload'))
}
test('an app that needs a newer macOS isn’t given to copies that don’t look at that', async () => {
  const dir = join(top, 'newer mac'); cpSync(good, dir, { recursive: true }); released(site, '0.1.2'); needs(dir, '13.3.0')
  assert.deepEqual(await check('signed', dir), []); const said = await check('upload', dir); assert.equal(said.length, 2, said.join('\n')); for (const l of said) assert.match(l, /needs macOS 13\.3, and macos-(arm64|x64)\.txt gives it to copies/)
  without(dir, 'upload'); assert.deepEqual(await check('upload', dir, { noOldMac: true }), [])
})
test('the lists for old Macs are left out only when that is asked', async () => {
  const dir = join(top, 'no old lists'); cpSync(good, dir, { recursive: true }); released(site, '0.1.2')
  assert.deepEqual(await check('upload', dir, { noOldMac: true }), OLD_MAC.map((f) => `upload has ${f}, which isn’t a part of Savrion ${V} there.`))
  without(dir, 'draft'); assert.deepEqual((await check('upload', dir)).filter((l) => !/isn’t the same/.test(l)), OLD_MAC.map((f) => `upload has no ${f}.`))
  for (const stage of ['upload', 'draft']) { assert.deepEqual(await check(stage, dir, { noOldMac: true }), [], stage); const r = tool(root, 'check-release.mjs', stage, dir, '--no-old-mac-lists'); assert.ok(r.good, r.said); assert.match(r.said, /^READY: .* without the lists for a Mac/) }
  for (const more of [['signed', dir, '--no-old-mac-lists'], ['upload', dir, '--something']]) assert.ok(!tool(root, 'check-release.mjs', ...more).good, more.join(' '))
})

// ---------- the checkout
const checkouts = (name, change, says, version) => test(name, async () => {
  const at = trusted(`tree ${++n}`, version), dir = releaseFolder(at, join(top, `tree release ${n}`)); released(site, '0.1.2'); assert.deepEqual(await (await checker(at))('sign-in', dir), [])
  change(at); const said = await (await checker(at))('sign-in', dir); assert.ok(said.some((l) => says.test(l)), said.join('\n'))
})
const edit = (at, f, to) => writeFileSync(join(at, f), to(readFileSync(join(at, f), 'utf8')))
checkouts('trust was forgotten', (at) => { edit(at, 'apps/desktop/src/update/source.rs', (t) => t.replace(NEW, OLD).replace('".2.txt"', '".txt"')); commit(at) }, /still trusts the first key/, '0.2.1')
checkouts('Cargo.lock has the version of before', (at) => { edit(at, 'Cargo.lock', (t) => t.replace(`name = "engine"\nversion = "${V}"`, 'name = "engine"\nversion = "0.1.2"')); commit(at) }, /Cargo\.lock has version 0\.1\.2 of engine/)
checkouts('the version in Cargo.toml went up after the build', (at) => { numbered(at, '0.2.1'); commit(at) }, /builds has savrion-0\.2\.0-windows-x64-unsigned, which isn’t a build of Savrion 0\.2\.1/)
checkouts('a commit came after the build', (at) => commit(at), /isn’t a build of Savrion 0\.2\.0 at commit/)
checkouts('something isn’t committed', (at) => appendFileSync(join(at, 'packaging/mac/install.sh'), '# more\n'), /changes that aren’t in its commit/)
checkouts('there is no version', (at) => writeFileSync(join(at, 'Cargo.toml'), ''), /no version of three numbers/)

// ---------- 0.2.0 keeps the first key, because the owner chose that. No other version may.
const kept = checkout(join(top, 'first key'), V, OLD, server.at), KEPT = git(kept, 'rev-parse', 'HEAD'), one = releaseFolder(kept, join(top, 'one key')), PLATFORMS = ['windows-x64', 'macos-arm64', 'macos-x64', 'linux-x64', 'linux-x64-appimage', 'linux-x64-deb']
const signOne = (dir, key = old, out = join(dir, 'signed')) => tool(kept, 'release.mjs', 'sign-all', join(dir, 'sign-in'), key, join(dir, 'news.txt'), '--out', out)
const gather = (dir) => {
  cpSync(join(dir, 'signed'), join(dir, 'upload'), { recursive: true })
  for (const f of [`savrion-macos-${KEPT}/Savrion-macos-arm64.dmg`, `savrion-macos-${KEPT}/Savrion-macos-x64.dmg`, `savrion-linux-x64-${KEPT}/${deb}`, `savrion-linux-x64-${KEPT}/${rpm}`]) copyFileSync(join(dir, 'builds', f), join(dir, 'upload', f.split('/').at(-1)))
  copyFileSync(join(kept, 'packaging/mac/install.sh'), join(dir, 'upload/install.sh')); sums(join(dir, 'upload')); cpSync(join(dir, 'upload'), join(dir, 'draft'), { recursive: true })
}
{ const r = signOne(one); assert.ok(r.good, r.said); gather(one) }
const checkOne = await checker(kept)
test('0.2.0 with the first key: one list for each system, also for a Mac, and right at every step', async () => {
  released(site, '0.1.2'); assert.equal(must(kept, 'release.mjs', 'which'), `${V} key\n`)
  const lists = PLATFORMS.map((p) => `${p}.txt`).sort()
  assert.equal(readdirSync(join(one, 'signed')).length, 12); assert.equal(readdirSync(join(one, 'upload')).length, 18)
  for (const d of ['signed', 'upload', 'draft']) assert.deepEqual(readdirSync(join(one, d)).filter(isList).sort(), lists, d)
  for (const stage of ['sign-in', 'signed', 'upload', 'draft']) assert.deepEqual(await checkOne(stage, one), [], stage)
  for (const f of readdirSync(site)) unlinkSync(join(site, f)); cpSync(join(one, 'upload'), site, { recursive: true }); writeFileSync(join(site, 'release.json'), JSON.stringify({ tag_name: `v${V}`, assets: readdirSync(join(one, 'upload')).map((name) => ({ name })) }))
  assert.deepEqual(await checkOne('published', one), [])
})
for (const version of ['0.1.3', '0.2.1', '0.2.10', '0.3.0', '10.2.0']) test(`the first key in ${version} still means that trust was forgotten`, async () => {
  const at = checkout(join(top, `first key ${version}`), version, OLD, server.at), dir = releaseFolder(at, join(top, `one key ${version}`)); released(site, '0.1.2')
  for (const stage of STAGES) { const said = await (await checker(at))(stage, dir); assert.equal(said.length, 1); assert.match(said[0], /still trusts the first key/) }
})
/// One thing is changed in a copy of the release with one key, and this sentence comes.
const wrongOne = (name, stage, change, says, how) => test(`one key: ${name}`, async () => {
  const dir = join(top, `one ${++n}`); cpSync(one, dir, { recursive: true }); released(site, '0.1.2'); await change((f) => join(dir, f), dir)
  const said = await checkOne(stage, dir, how); assert.ok(said.some((l) => says.test(l)), `${says} isn’t in:\n${said.join('\n')}`)
})
const change = (file, to) => writeFileSync(file, to(readFileSync(file, 'latin1')), 'latin1')
wrongOne('the Windows build trusts another key', 'sign-in', (p) => change(p(`${win}/programs/savrion.exe`), (t) => t.replace(OLD, NEW)), /programs\/savrion\.exe doesn’t trust the first key/)
wrongOne('the Mac build trusts another key', 'sign-in', (p) => writeFileSync(p(`builds/savrion-macos-${KEPT}/Savrion-macos-x64.tar.gz`), gzipSync(`${NEW} <string>${V}</string>`)), /Savrion-macos-x64\.tar\.gz doesn’t trust the first key/)
wrongOne('the Linux build trusts another key', 'sign-in', (p) => writeFileSync(p(`builds/savrion-linux-x64-${KEPT}/Savrion-linux-x64.tar.gz`), gzipSync(`${OTHER} <string>${V}</string>`)), /Savrion-linux-x64\.tar\.gz doesn’t trust the first key/)
for (const platform of PLATFORMS) wrongOne(`a list is missing: ${platform}`, 'signed', (p) => unlinkSync(p(`signed/${platform}.txt`)), has(`signed has no ${platform}.txt.`))
wrongOne('a list for the new key', 'signed', (p) => copyFileSync(p('signed/windows-x64.txt'), p('signed/windows-x64.2.txt')), /signed has windows-x64\.2\.txt, which isn’t a part/)
wrongOne('a list signed with another key', 'signed', (p, dir) => { must(kept, 'release.mjs', 'sign-all', p('sign-in'), stranger, p('news.txt'), '--public', OTHER, '--out', p('again')); copyFileSync(p('again/macos-x64.txt'), p('signed/macos-x64.txt')) }, /macos-x64\.txt isn’t signed with the first key/)
wrongOne('a list was changed after signing', 'signed', (p) => change(p('signed/linux-x64.txt'), (t) => t.replace('Faster', 'Slower')), /linux-x64\.txt isn’t signed with the first key/)
wrongOne('the lists for a Mac aren’t in upload', 'upload', (p) => { for (const f of OLD_MAC) unlinkSync(p(`upload/${f}`)) }, /upload has no macos-arm64\.txt/)
wrongOne('the lists for a Mac can’t be left out', 'upload', (p) => { for (const f of OLD_MAC) unlinkSync(p(`upload/${f}`)) }, /its own Macs read macos-arm64\.txt and macos-x64\.txt too/, { noOldMac: true })
wrongOne('and then they still have to be there', 'upload', (p) => { for (const f of OLD_MAC) unlinkSync(p(`upload/${f}`)) }, /upload has no macos-x64\.txt/, { noOldMac: true })
wrongOne('an app that doesn’t start on an old Mac', 'upload', (p) => change(p(`builds/savrion-macos-${KEPT}/Savrion-macos-x64.tar.gz`), () => gzipSync(`${OLD} <string>${V}</string><key>LSMinimumSystemVersion</key><string>13.3.0</string>`).toString('latin1')), /needs macOS 13\.3, and macos-x64\.txt gives it to copies .* It has to start on macOS 11\.$/)
test('one key: another key signs nothing, and the way with two keys isn’t asked', () => {
  const dir = join(top, `one ${++n}`); cpSync(one, dir, { recursive: true }); rmSync(join(dir, 'signed'), { recursive: true })
  const r = signOne(dir, stranger); assert.ok(!r.good); assert.match(r.said, /isn’t in KEYS/); assert.ok(!readdirSync(dir).includes('signed'))
  const two = tool(kept, 'release.mjs', 'sign-all', join(dir, 'sign-in'), old, join(dir, 'news.txt'), '--key', 'OLD', '--out', join(dir, 'signed')); assert.ok(!two.good); assert.match(two.said, /one key signs this release/)
})

test('once the first key is retired, one kind of list is right', async () => {
  const at = trusted('later', '0.3.0'); edit(at, 'packaging/release.mjs', (t) => t.replace(/const OLD = '[0-9a-f]{128}'/, "const OLD = ''")); commit(at)
  const dir = releaseFolder(at, join(top, 'later release')); released(site, '0.1.2')
  must(at, 'release.mjs', 'sign-all', join(dir, 'sign-in'), fresh, join(dir, 'news.txt'), '--out', join(dir, 'signed'))
  assert.equal(readdirSync(join(dir, 'signed')).length, 12); assert.deepEqual(await (await checker(at))('signed', dir), [])
})

// ---------- what everybody gets
const online = (tag = `v${V}`) => { for (const f of readdirSync(site)) unlinkSync(join(site, f)); cpSync(join(good, 'upload'), site, { recursive: true }); writeFileSync(join(site, 'release.json'), JSON.stringify({ tag_name: tag, assets: readdirSync(join(good, 'upload')).map((name) => ({ name })) })) }
for (const [name, change, says] of [
  ['the published release is the one that was made', () => {}, null],
  ['the published release misses a list for new copies', () => unlinkSync(join(site, 'macos-arm64.2.txt')), /macos-arm64\.2\.txt can’t be downloaded: it answers 404/],
  ['the published release has another file', () => appendFileSync(join(site, setup), 'x'), /Who downloads Savrion-0\.2\.0-setup\.exe gets another file/],
  ['the published release has a file too many', () => writeFileSync(join(site, 'release.json'), JSON.stringify({ tag_name: `v${V}`, assets: [{ name: 'windows-x64 (1).txt' }] })), /The release has windows-x64 \(1\)\.txt/],
  ['Latest still points to the version of before', () => online('v0.1.2'), /Latest is v0\.1\.2, and not v0\.2\.0/],
  ['the published release can’t be read', () => unlinkSync(join(site, 'release.json')), /The release can’t be read/],
]) test(name, async () => {
  online(); change(); const said = await check('published', good)
  if (says) assert.ok(said.some((l) => says.test(l)), said.join('\n')); else assert.deepEqual(said, [])
})
