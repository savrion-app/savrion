// The key for updates, and the signed list that Savrion reads. docs/RELEASE.md has all steps. It uploads nothing.
//   node packaging/release.mjs key <file>                       makes a key with a password, and prints its public half
//   node packaging/release.mjs sign <setup.exe> <key> <news>    makes target/packaging/release/ with the two files of a release
//   --public <hex>   with sign: checks against this key instead of the one in apps/desktop/src/update/source.rs. For tests.
//   --out <folder>   with sign: another empty folder
import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, sign, verify } from 'node:crypto'
import { existsSync, mkdirSync, readdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs'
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

if (args[0] === 'key') {
  const file = resolve(args[1] ?? stop('say where the key goes: node packaging/release.mjs key <file>'))
  if (existsSync(file)) stop(`${file} is there already. A key is never replaced.`)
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
  console.log(`The key is in ${file}\nNever give it to anyone. Its public half goes in KEYS in apps/desktop/src/update/source.rs:\n${half(privateKey)}`)
} else if (args[0] === 'sign') {
  const [, setup, keyFile, newsFile] = args
  if (!setup || !keyFile || !newsFile) stop('node packaging/release.mjs sign <setup.exe> <key> <news.txt>')
  const bytes = readFileSync(setup)
  // The version that Windows shows, as setup and Savrion read it: 0xFEEF04BD, and the numbers 8 bytes further.
  const at = bytes.indexOf(Buffer.from('bd04effe', 'hex')); if (at < 0 || at > 1e6) stop(`${setup} has no version in it.`)
  const version = [bytes.readUInt16LE(at + 10), bytes.readUInt16LE(at + 8), bytes.readUInt16LE(at + 14)].join('.')
  // A line of the file is one thing that is new.
  const news = readFileSync(newsFile, 'utf8').split(/\r?\n/).map((l) => l.replace(/^[-*]\s+/, '').trim()).filter(Boolean)
  if (!news.length || news.length > 12 || news.some((l) => l.length > 200)) stop('what is new has 1 to 12 lines of at most 200 letters.')
  let key
  try { key = createPrivateKey({ key: readFileSync(keyFile), passphrase: await password('The password of the key: ') }) } catch { stop('this password doesn’t open this key.') }
  const known = other ? [other] : [...(/const KEYS[^;]*/.exec(readFileSync(source, 'utf8'))?.[0] ?? '').matchAll(/"([0-9a-f]{128})"/g)].map((m) => m[1])
  if (!known.includes(half(key))) stop('this key isn’t in KEYS in apps/desktop/src/update/source.rs, so nobody’s Savrion would take this release.')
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
  console.log(`Version ${version}, ${(bytes.length / 1e6).toFixed(1)} MB. These two files are the release:\n${join(out, file)}\n${join(out, 'windows-x64.txt')}`)
} else stop('key or sign? The first lines of packaging/release.mjs say how.')
