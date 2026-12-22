// The key for updates, and the signed list that Savrion reads. docs/RELEASE.md has all steps. It uploads nothing.
//   node packaging/release.mjs key <file>                       makes a key with a password, and prints its public half,
//       which is also written next to it as <file>-public.txt
//   node packaging/release.mjs sign <setup.exe> <key> <news>    makes target/packaging/release/ with the two files of a release
//   node packaging/release.mjs sign-all <folder> <key> <news>   signs every platform found in <folder> at once, one password:
//       Savrion-<version>-setup.exe, Savrion-macos-arm64.tar.gz, Savrion-macos-x64.tar.gz, Savrion-linux-x64.tar.gz,
//       Savrion-linux-x64.AppImage and Savrion-linux-x64.deb. Makes target/packaging/release/ with each file and its
//       <platform>.txt.
//   node packaging/release.mjs which                            says the version of this checkout and which key must sign it
//   --public <hex>   with sign or sign-all: checks against this key instead of the one in apps/desktop/src/update/source.rs. For tests.
//   --out <folder>   with sign or sign-all: another empty folder
import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, sign, verify } from 'node:crypto'
import { existsSync, mkdirSync, readdirSync, readFileSync, realpathSync, statSync, writeFileSync } from 'node:fs'
import { basename, dirname, isAbsolute, join, relative, resolve, sep } from 'node:path'
import { createInterface } from 'node:readline'
import { Writable } from 'node:stream'

const root = join(import.meta.dirname, '..'), source = join(root, 'apps/desktop/src/update/source.rs')
const stop = (why) => { console.error(`Stopped: ${why}`); process.exit(1) }
const args = process.argv.slice(2), given = (name) => { const i = args.indexOf(name); return i < 0 ? undefined : args.splice(i, 2)[1] }
const other = given('--public'), out = resolve(given('--out') ?? join(root, 'target/packaging/release'))

/// Asked without showing it. Tests give it in SAVRION_KEY_PASSWORD.
async function password(what) {
  if (process.env.SAVRION_KEY_PASSWORD !== undefined) return process.env.SAVRION_KEY_PASSWORD
  if (!process.stdin.isTTY) stop('type the password yourself, in a terminal.')
  process.stdout.write(what)
  const r = createInterface({ input: process.stdin, output: new Writable({ write: (_, __, done) => done() }), terminal: true })
  const text = await new Promise((y) => r.question('', y)); r.close(); process.stdout.write('\n')
  return text
}
/// x and then y of the point, in hex: what source.rs holds.
const half = (key) => { const { x, y } = createPublicKey(key).export({ format: 'jwk' }); return Buffer.concat([x, y].map((n) => Buffer.from(n, 'base64url'))).toString('hex') }
/// The version that Windows shows, as setup and Savrion read it: 0xFEEF04BD, and the numbers 8 bytes further.
function exeVersion(bytes, setup) {
  const at = bytes.indexOf(Buffer.from('bd04effe', 'hex')); if (at < 0 || at > 1e6) stop(`${setup} has no version in it.`)
  return [bytes.readUInt16LE(at + 10), bytes.readUInt16LE(at + 8), bytes.readUInt16LE(at + 14)].join('.')
}
/// A line of the file is one thing that is new.
function readNews(newsFile) {
  const news = readFileSync(newsFile, 'utf8').split(/\r?\n/).map((l) => l.replace(/^[-*]\s+/, '').trim()).filter(Boolean)
  if (!news.length || news.length > 12 || news.some((l) => l.length > 200)) stop('what is new has 1 to 12 lines of at most 200 letters.')
  return news
}
/// The keys in source.rs. `last`: the version up to which an old key counts, while another takes over from it.
function keys() {
  const block = /const KEYS[^;]*/.exec(readFileSync(source, 'utf8'))?.[0] ?? ''
  const all = [...block.matchAll(/"([0-9a-f]{128})",\s*(?:None|Some\("(\d+\.\d+\.\d+)"\))/g)].map((m) => ({ public: m[1], last: m[2] }))
  // A key with a mistake in it, or two that both sign everything.
  const texts = [...block.matchAll(/"([^"]*)"/g)].map((m) => m[1])
  if (texts.length !== all.length + all.filter((k) => k.last).length || new Set(texts).size !== texts.length || all.filter((k) => !k.last).length !== 1) stop('KEYS in apps/desktop/src/update/source.rs isn’t right: one key with None, and an old one with Some("<version>").')
  return all
}
const newer = (a, b) => { const [x, y] = [a, b].map((v) => v.split('.').map(Number)); for (const i of [0, 1, 2]) if (x[i] !== y[i]) return x[i] > y[i]; return false }
/// The key that must sign this version, or the copies that are out there refuse it.
function signer(version) {
  if (other) return { public: other, name: 'key' }
  const all = keys(), olds = all.filter((k) => k.last), high = olds.find((k) => newer(k.last, version))
  if (high) stop(`KEYS in source.rs lets the old key sign ${high.last}, and this is ${version}. Make them the same.`)
  const old = olds.find((k) => k.last === version)
  return old ? { ...old, name: 'OLD key' } : { ...all.find((k) => !k.last), name: olds.length ? 'NEW key' : 'key', since: olds[0]?.last }
}
async function openKey(keyFile, needs, version) {
  let key
  if (!/^-----BEGIN (ENCRYPTED |EC )?PRIVATE KEY-----/m.test(readFileSync(keyFile, 'latin1'))) stop('this file isn’t a key.')
  try { key = createPrivateKey({ key: readFileSync(keyFile), passphrase: await password('The password of the key: ') }) } catch { stop('this password doesn’t open this key.') }
  if (half(key) === needs.public) return key
  if (!other && keys().some((k) => k.public === half(key))) stop(`this is the other key. Version ${version} must be signed with the ${needs.name}.`)
  stop('this key isn’t in KEYS in apps/desktop/src/update/source.rs, so nobody’s Savrion would take this release.')
}
/// Who can't take a version that the new key signed.
const left = (needs) => needs.since ? `\nCopies older than ${needs.since} only know the old key, so they can’t take this version by themselves.` : ''
/// The signed bytes of a list: the same keys in the same order on every platform, as Savrion reads them (update/release.rs).
const body = (platform, version, file, bytes, news) => Buffer.from(JSON.stringify({ what: `savrion ${platform}`, version, file, size: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex'), news }))
function signBody(rest, key) {
  const signature = sign('sha256', rest, { key, dsaEncoding: 'ieee-p1363' })
  if (!verify('sha256', rest, { key: createPublicKey(key), dsaEncoding: 'ieee-p1363' }, signature)) stop('the signature is wrong.')
  return Buffer.concat([Buffer.from(signature.toString('hex') + '\n'), rest])
}
/// The workspace version of this checkout, as packaging/mac/manifest.mjs reads it.
function workspaceVersion() {
  const section = /^\[workspace\.package\]\n([^[]*)/m.exec(readFileSync(join(root, 'Cargo.toml'), 'utf8').replaceAll('\r', ''))?.[1]
  return /^version\s*=\s*"(\d+\.\d+\.\d+)"\s*$/m.exec(section ?? '')?.[1] ?? stop('Cargo.toml has no three-part workspace version.')
}

if (args[0] === 'key') {
  const file = resolve(args[1] ?? stop('say where the key goes: node packaging/release.mjs key <file>'))
  const shared = `${file.replace(/\.[^.\\/]*$/, '')}-public.txt`
  for (const f of [file, shared]) if (existsSync(f)) stop(`${f} is there already. A key is never replaced.`)
  const inside = (base, target) => {
    const path = relative(base, target)
    return !isAbsolute(path) && path !== '..' && !path.startsWith('..' + sep)
  }
  if (inside(root, file) || inside(realpathSync(root), join(realpathSync(dirname(file)), basename(file)))) {
    stop('keep the key outside of this repository, so it never ends up on GitHub.')
  }
  const word = await password('A password for the key (12 letters or more, you don’t see it): ')
  if (word.length < 12) stop('the password needs 12 letters or more.')
  if (word !== await password('The same once more: ')) stop('the two passwords were different.')
  const { privateKey } = generateKeyPairSync('ec', { namedCurve: 'P-256' })
  writeFileSync(file, privateKey.export({ type: 'pkcs8', format: 'pem', cipher: 'aes-256-cbc', passphrase: word }), { flag: 'wx', mode: 0o600 })
  // What is on the disk now is the key, and this password opens it.
  if (half(createPrivateKey({ key: readFileSync(file), passphrase: word })) !== half(privateKey)) stop('the key wasn’t written well. Throw that file away and try again.')
  writeFileSync(shared, half(privateKey) + '\n', { flag: 'wx' })
  console.log(`The key is in ${file}\nNever give it to anyone. Its public half goes in KEYS in apps/desktop/src/update/source.rs:\n${half(privateKey)}`)
} else if (args[0] === 'sign') {
  const [, setup, keyFile, newsFile] = args
  if (!setup || !keyFile || !newsFile) stop('node packaging/release.mjs sign <setup.exe> <key> <news.txt>')
  const bytes = readFileSync(setup)
  const version = exeVersion(bytes, setup)
  const news = readNews(newsFile), needs = signer(version)
  const key = await openKey(keyFile, needs, version)
  const file = `Savrion-${version}-setup.exe`
  const rest = Buffer.from(JSON.stringify({ what: 'savrion windows-x64', version, file, size: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex'), news }))
  const signature = sign('sha256', rest, { key, dsaEncoding: 'ieee-p1363' })
  if (!verify('sha256', rest, { key: createPublicKey(key), dsaEncoding: 'ieee-p1363' }, signature)) stop('the signature is wrong.')
  const installer = join(out, file), list = join(out, 'windows-x64.txt')
  mkdirSync(out, { recursive: true })
  const entries = readdirSync(out, { withFileTypes: true })
  if (!entries.length) {
    // Write exactly the bytes that were signed. A file that appeared meanwhile stays untouched.
    writeFileSync(installer, bytes, { flag: 'wx' })
    writeFileSync(list, Buffer.concat([Buffer.from(signature.toString('hex') + '\n'), rest]), { flag: 'wx' })
  } else {
    // An identical release can be used again. Matching filenames alone don't establish ownership.
    const refuse = () => stop('the output folder is in use. Choose an empty folder with --out.')
    if (entries.length !== 2 || entries.some((e) => !e.isFile() || ![file, 'windows-x64.txt'].includes(e.name))) refuse()
    const prior = readFileSync(list)
    if (prior[128] !== 10 || !prior.subarray(129).equals(rest)
      || !verify('sha256', rest, { key: createPublicKey(key), dsaEncoding: 'ieee-p1363' }, Buffer.from(prior.toString('ascii', 0, 128), 'hex'))
      || !readFileSync(installer).equals(bytes)) refuse()
  }
  console.log(`Version ${version}, ${(bytes.length / 1e6).toFixed(1)} MB. These two files are the release:\n${join(out, file)}\n${join(out, 'windows-x64.txt')}${left(needs)}`)
} else if (args[0] === 'sign-all') {
  const [, folder, keyFile, newsFile] = args
  if (!folder || !keyFile || !newsFile) stop('node packaging/release.mjs sign-all <folder> <key> <news.txt>')
  const version = workspaceVersion(), news = readNews(newsFile), needs = signer(version)
  // The file of each platform, and what its first bytes must be.
  const gzip = (b) => b[0] === 0x1f && b[1] === 0x8b
  const kinds = [
    ['windows-x64', `Savrion-${version}-setup.exe`, (b) => b[0] === 0x4d && b[1] === 0x5a],
    ['macos-arm64', 'Savrion-macos-arm64.tar.gz', gzip],
    ['macos-x64', 'Savrion-macos-x64.tar.gz', gzip],
    ['linux-x64', 'Savrion-linux-x64.tar.gz', gzip],
    // An ELF program with the AppImage mark "AI" 2 at byte 8.
    ['linux-x64-appimage', 'Savrion-linux-x64.AppImage', (b) => b.readUInt32BE(0) === 0x7f454c46 && b[8] === 0x41 && b[9] === 0x49 && b[10] === 2],
    // An ar archive whose first member is debian-binary: savrion_<version>_amd64.deb from the Linux build, renamed.
    ['linux-x64-deb', 'Savrion-linux-x64.deb', (b) => b.toString('latin1', 0, 21) === '!<arch>\ndebian-binary'],
  ]
  const names = readdirSync(folder)
  const stray = names.filter((n) => /^Savrion-.*(\.exe|\.tar\.gz|\.AppImage|\.deb)$/.test(n) && !kinds.some((k) => k[1] === n))
  if (stray.length) stop(`${stray.join(', ')} isn’t a file of version ${version}. Check out the release commit, or remove it from ${folder}.`)
  const found = kinds.filter(([, file]) => names.includes(file) && statSync(join(folder, file)).isFile())
  if (!found.length) stop(`${folder} has none of the files of version ${version}.`)
  const lists = found.map(([platform, file, looks]) => {
    const bytes = readFileSync(join(folder, file))
    if (bytes.length < 16 || !looks(bytes)) stop(`${file} isn’t what its name says.`)
    if (platform === 'windows-x64' && exeVersion(bytes, file) !== version) stop(`${file} says version ${exeVersion(bytes, file)}, Cargo.toml says ${version}.`)
    const rest = body(platform, version, file, bytes, news)
    // The Mac build writes the same bytes, unsigned. When it is here, both must agree.
    const unsigned = join(folder, `${platform}.unsigned.json`)
    if (existsSync(unsigned) && !readFileSync(unsigned).equals(rest)) stop(`${platform}.unsigned.json differs from ${file} with this news. Use the same news.txt as the build, or remove that file.`)
    return { platform, file, bytes, rest }
  })
  const key = await openKey(keyFile, needs, version)
  mkdirSync(out, { recursive: true })
  if (readdirSync(out).length) stop('the output folder is in use. Choose an empty folder with --out.')
  for (const l of lists) {
    writeFileSync(join(out, l.file), l.bytes, { flag: 'wx' })
    writeFileSync(join(out, `${l.platform}.txt`), signBody(l.rest, key), { flag: 'wx' })
  }
  const missing = kinds.filter((k) => !found.includes(k)).map((k) => k[0])
  console.log(`Version ${version}. Signed ${lists.map((l) => l.platform).join(', ')}.${missing.length ? ` Not found, so not signed: ${missing.join(', ')}.` : ''}\nAttach every file in ${out} to the release.${left(needs)}`)
} else if (args[0] === 'which') {
  const version = workspaceVersion()
  console.log(`${version} ${signer(version).name}`)
} else stop('key, sign, sign-all or which? The first lines of packaging/release.mjs say how.')
