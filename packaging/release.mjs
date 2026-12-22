// The key for updates, and the signed list that Savrion reads. docs/RELEASE.md has all steps. It uploads nothing.
//   node packaging/release.mjs key <file>                       makes a key with a password, and prints its public half,
//       which is also written next to it as <file>-public.txt
//   node packaging/release.mjs trust <public half>              makes the next version trust a new key instead of the first one
//   node packaging/release.mjs sign <setup.exe> <key> <news>    makes target/packaging/release/ with the two files of a release
//   node packaging/release.mjs sign-all <folder> <key> <news>   signs every platform found in <folder> at once, one password:
//       Savrion-<version>-setup.exe, Savrion-macos-arm64.tar.gz, Savrion-macos-x64.tar.gz, Savrion-linux-x64.tar.gz,
//       Savrion-linux-x64.AppImage and Savrion-linux-x64.deb. Makes target/packaging/release/ with each file and its
//       <platform>.txt. When two keys sign a release (see `which`): once with --key OLD and once with --key NEW, to the same
//       --out. The new key signs <platform>.2.txt.
//   node packaging/release.mjs which                            says the version of this checkout and the keys that sign it
//   --public <hex>   with sign or sign-all: checks against this key instead of the one in apps/desktop/src/update/source.rs. For tests.
//   --out <folder>   with sign or sign-all: another empty folder
import { createCipheriv, createHash, createPrivateKey, createPublicKey, generateKeyPairSync, pbkdf2Sync, randomBytes, sign, verify } from 'node:crypto'
import { existsSync, mkdirSync, readdirSync, readFileSync, realpathSync, statSync, writeFileSync } from 'node:fs'
import { basename, dirname, isAbsolute, join, relative, resolve, sep } from 'node:path'
import { createInterface } from 'node:readline'
import { Writable } from 'node:stream'

const root = join(import.meta.dirname, '..'), source = join(root, 'apps/desktop/src/update/source.rs')
/// The first key, in every copy up to 0.1.2. Its lists are the `<platform>.txt`. While the next key is in source.rs, a release
/// has both kinds of list. Empty this once hardly anyone has such an old copy: those then find no list, and stay as they are.
const OLD = '20a426e4cae15747d32d6e1c4aa6a00cb0c5d7bda60b4605ef152925721c856192d57911afe1bc5e414a97ab1ccbbf2f8b1d604ab9c3807eb558141da73e5399'
const stop = (why) => { console.error(`Stopped: ${why}`); process.exit(1) }
const args = process.argv.slice(2), given = (name) => { const i = args.indexOf(name); return i < 0 ? undefined : args.splice(i, 2)[1] }
const other = given('--public'), which = given('--key'), out = resolve(given('--out') ?? join(root, 'target/packaging/release'))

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
/// The other way around. Throws when it's no key.
const opened = (hex) => createPublicKey({ key: { kty: 'EC', crv: 'P-256', x: Buffer.from(hex.slice(0, 64), 'hex').toString('base64url'), y: Buffer.from(hex.slice(64), 'hex').toString('base64url') }, format: 'jwk' })
const KEYS = /(const KEYS: &\[&str\] = &\[\s*")([0-9a-f]{128})(",?\s*\];)/, LIST = /(const LIST: &str = ")([.\w]+)(";)/
/// Who signs a release: `{ public, name, list }`, with how the names of its lists end.
function signers() {
  const text = readFileSync(source, 'utf8'), key = KEYS.exec(text)?.[2], list = LIST.exec(text)?.[2]
  // A new key under the name that old copies read, or the first key under the new name: copies would refuse each other's lists.
  if (!key || !list || (OLD && (key === OLD) !== (list === '.txt'))) stop('KEYS and LIST in apps/desktop/src/update/source.rs don’t belong together. Use: node packaging/release.mjs trust <public half>')
  if (other) return [{ public: other, name: 'key', list }]
  return OLD && key !== OLD ? [{ public: OLD, name: 'OLD key', list: '.txt' }, { public: key, name: 'NEW key', list }] : [{ public: key, name: 'key', list }]
}
/// The one that signs now.
function signer() {
  const all = signers(), one = all.length === 1 && !which ? all[0] : all.find((s) => s.name === `${which} key`)
  return one ?? stop(all.length === 1 ? 'one key signs this release, so leave out --key.' : 'two keys sign this release: use sign-all with --key OLD, and then with --key NEW and the same --out.')
}
/// The key as a file that only the password opens. It is what Node writes itself (PKCS #8, PBKDF2 with SHA-256, AES-256), but
/// Node does 2048 rounds on the password. With this many each guess costs about a thousand times as much, and opening the key
/// about half a second. Node and OpenSSL read the number from the file.
const ROUNDS = 2_000_000
function locked(key, word) {
  const part = (type, ...inside) => {
    const all = Buffer.concat(inside), n = all.length
    return Buffer.concat([Buffer.from(n < 128 ? [type, n] : n < 256 ? [type, 0x81, n] : [type, 0x82, n >> 8, n & 255]), all])
  }
  const name = (hex) => part(6, Buffer.from(hex, 'hex')), list = (...inside) => part(0x30, ...inside), salt = randomBytes(16), iv = randomBytes(16)
  const rounds = Buffer.alloc(4); rounds.writeUInt32BE(ROUNDS)
  const lock = createCipheriv('aes-256-cbc', pbkdf2Sync(word, salt, ROUNDS, 32, 'sha256'), iv)
  const der = list(
    list(name('2a864886f70d01050d'), list( // PBES2
      list(name('2a864886f70d01050c'), list(part(4, salt), part(2, rounds.subarray(1)), list(name('2a864886f70d0209'), part(5)))), // PBKDF2, HMAC with SHA-256
      list(name('60864801650304012a'), part(4, iv)))), // AES-256-CBC
    part(4, lock.update(key.export({ type: 'pkcs8', format: 'der' })), lock.final()))
  return `-----BEGIN ENCRYPTED PRIVATE KEY-----\n${der.toString('base64').match(/.{1,64}/g).join('\n')}\n-----END ENCRYPTED PRIVATE KEY-----\n`
}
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
async function openKey(keyFile, needs) {
  let key
  if (!/^-----BEGIN (ENCRYPTED |EC )?PRIVATE KEY-----/m.test(readFileSync(keyFile, 'latin1'))) stop('this file isn’t a key.')
  try { key = createPrivateKey({ key: readFileSync(keyFile), passphrase: await password(`The password of the ${needs.name}: `) }) } catch { stop('this password doesn’t open this key.') }
  if (half(key) === needs.public) return key
  const found = signers().find((s) => s.public === half(key))
  stop(found ? `this is the ${found.name}, and the ${needs.name} was asked.` : 'this key isn’t in KEYS in apps/desktop/src/update/source.rs, so nobody’s Savrion would take this release.')
}
/// The signed bytes of a list: the same keys in the same order on every platform, as Savrion reads them (update/release.rs).
const body = (platform, version, file, bytes, news) => Buffer.from(JSON.stringify({ what: `savrion ${platform}`, version, file, size: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex'), news }))
function signBody(rest, key) {
  const signature = sign('sha256', rest, { key, dsaEncoding: 'ieee-p1363' })
  if (!verify('sha256', rest, { key: createPublicKey(key), dsaEncoding: 'ieee-p1363' }, signature)) stop('the signature is wrong.')
  return Buffer.concat([Buffer.from(signature.toString('hex') + '\n'), rest])
}
const signed = (text, rest, hex) => text[128] === 10 && text.subarray(129).equals(rest) && verify('sha256', rest, { key: opened(hex), dsaEncoding: 'ieee-p1363' }, Buffer.from(text.toString('ascii', 0, 128), 'hex'))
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
  writeFileSync(file, locked(privateKey, word), { flag: 'wx', mode: 0o600 })
  // What is on the disk now is the key, and this password opens it.
  if (half(createPrivateKey({ key: readFileSync(file), passphrase: word })) !== half(privateKey)) stop('the key wasn’t written well. Throw that file away and try again.')
  writeFileSync(shared, half(privateKey) + '\n', { flag: 'wx' })
  console.log(`The key is in ${file}\nNever give it to anyone. Its public half goes in Savrion:\n${half(privateKey)}`)
} else if (args[0] === 'sign') {
  const [, setup, keyFile, newsFile] = args
  if (!setup || !keyFile || !newsFile) stop('node packaging/release.mjs sign <setup.exe> <key> <news.txt>')
  const bytes = readFileSync(setup)
  const version = exeVersion(bytes, setup)
  const news = readNews(newsFile), needs = signer(), name = `windows-x64${needs.list}`
  const key = await openKey(keyFile, needs)
  const file = `Savrion-${version}-setup.exe`
  const rest = Buffer.from(JSON.stringify({ what: 'savrion windows-x64', version, file, size: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex'), news }))
  const signature = sign('sha256', rest, { key, dsaEncoding: 'ieee-p1363' })
  if (!verify('sha256', rest, { key: createPublicKey(key), dsaEncoding: 'ieee-p1363' }, signature)) stop('the signature is wrong.')
  const installer = join(out, file), list = join(out, name)
  mkdirSync(out, { recursive: true })
  const entries = readdirSync(out, { withFileTypes: true })
  if (!entries.length) {
    // Write exactly the bytes that were signed. A file that appeared meanwhile stays untouched.
    writeFileSync(installer, bytes, { flag: 'wx' })
    writeFileSync(list, Buffer.concat([Buffer.from(signature.toString('hex') + '\n'), rest]), { flag: 'wx' })
  } else {
    // An identical release can be used again. Matching filenames alone don't establish ownership.
    const refuse = () => stop('the output folder is in use. Choose an empty folder with --out.')
    if (entries.length !== 2 || entries.some((e) => !e.isFile() || ![file, name].includes(e.name))) refuse()
    const prior = readFileSync(list)
    if (!signed(prior, rest, needs.public) || !readFileSync(installer).equals(bytes)) refuse()
  }
  console.log(`Version ${version}, ${(bytes.length / 1e6).toFixed(1)} MB. These two files are the release:\n${join(out, file)}\n${list}`)
} else if (args[0] === 'sign-all') {
  const [, folder, keyFile, newsFile] = args
  if (!folder || !keyFile || !newsFile) stop('node packaging/release.mjs sign-all <folder> <key> <news.txt>')
  const version = workspaceVersion(), news = readNews(newsFile), needs = signer(), rest = signers().filter((s) => s.public !== needs.public)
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
  const key = await openKey(keyFile, needs)
  mkdirSync(out, { recursive: true })
  // The other key can have been here first, for exactly these files.
  for (const name of readdirSync(out)) {
    const bytes = readFileSync(join(out, name)), known = lists.some((l) => (name === l.file && bytes.equals(l.bytes)) || rest.some((s) => name === l.platform + s.list && signed(bytes, l.rest, s.public)))
    if (!rest.length || !known) stop('the output folder is in use. Choose an empty folder with --out.')
  }
  for (const l of lists) {
    if (!existsSync(join(out, l.file))) writeFileSync(join(out, l.file), l.bytes, { flag: 'wx' })
    writeFileSync(join(out, l.platform + needs.list), signBody(l.rest, key), { flag: 'wx' })
  }
  const todo = rest.filter((s) => lists.some((l) => !existsSync(join(out, l.platform + s.list))))
  const missing = kinds.filter((k) => !found.includes(k)).map((k) => k[0])
  console.log(`Version ${version}. Signed ${lists.map((l) => l.platform).join(', ')}.${missing.length ? ` Not found, so not signed: ${missing.join(', ')}.` : ''}\n${todo.length ? `Not ready: sign it with the ${todo[0].name} too.` : `Attach every file in ${out} to the release.`}`)
} else if (args[0] === 'which') {
  console.log(`${workspaceVersion()} ${signers().map((s) => s.name).join(', ')}`)
} else if (args[0] === 'trust') {
  const hex = args[1] ?? '', text = readFileSync(source, 'utf8')
  try { if (!/^[0-9a-f]{128}$/.test(hex)) throw 0; opened(hex) } catch { stop('this isn’t the public half of a key. It has 128 letters and digits.') }
  if (hex === OLD) stop('this is the first key.')
  // A third key needs a third name for its lists.
  if (KEYS.exec(text)?.[2] !== OLD || LIST.exec(text)?.[2] !== '.txt') stop('source.rs doesn’t have the first key anymore.')
  writeFileSync(source, text.replace(KEYS, (_, a, b, c) => a + hex + c).replace(LIST, (_, a, b, c) => a + '.2.txt' + c))
  console.log(`The next version trusts only ${hex}`)
} else stop('key, trust, sign, sign-all or which? The first lines of packaging/release.mjs say how.')
