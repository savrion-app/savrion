// node --test --test-isolation=none packaging/mac/test.mjs
// Tiny, inert binary headers. No programs in the fixture are executed.
import assert from 'node:assert/strict'
import test from 'node:test'
import { spawnSync } from 'node:child_process'
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, statSync, symlinkSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { crc32, deflateSync } from 'node:zlib'
import * as mac from './bundle.mjs'
import { takes } from './macho.mjs'
import { BEFORE, heard, older, use } from './oldest.mjs'
import { OLDEST_MAC } from '../speech.mjs'

const arm = 0x100000c, intel = 0x1000007
function thin(cpu = arm, min = 0x0b0000, platform = 1) {
  const b = Buffer.alloc(96)
  // 64-bit executable, LC_BUILD_VERSION and LC_MAIN.
  ;[0xfeedfacf, cpu, cpu === arm ? 0 : 3, 2, 2, 48, 0, 0, 0x32, 24, platform, min, 0x100000, 0,
    0x80000028, 24, 80, 0, 0, 0].forEach((value, i) => b.writeUInt32LE(value, 4 * i))
  return b
}
// Append a single inert dependency between the load commands and payload.
function linked(name, command = 0xc) {
  const offset = command === 0xe ? 12 : 24
  const size = Math.ceil((offset + Buffer.byteLength(name) + 1) / 8) * 8
  const b = Buffer.concat([thin().subarray(0, 80), Buffer.alloc(size + 16)])
  b.writeUInt32LE(3, 16)
  b.writeUInt32LE(48 + size, 20)
  b.writeUInt32LE(80 + size, 64)
  b.writeUInt32LE(command, 80)
  b.writeUInt32LE(size, 84)
  b.writeUInt32LE(offset, 88)
  b.write(name, 80 + offset)
  return b
}
function fat(name = 'savrion') {
  const b = Buffer.alloc(12288)
  ;[0xcafebabe, 2, intel, 3, 4096, 96, 12, arm, 0, 8192, 96, 12]
    .forEach((value, i) => b.writeUInt32BE(value, 4 * i))
  thin(intel, 0x0a0f00).copy(b, 4096)
  thin().copy(b, 8192)
  // Distinguish the two inert payloads without changing either Mach-O header.
  for (const offset of [4096, 8192]) b.write(name, offset + 80)
  return b
}
function png() {
  const chunk = (tag, data) => {
    const b = Buffer.alloc(data.length + 12)
    b.writeUInt32BE(data.length)
    b.write(tag, 4)
    data.copy(b, 8)
    b.writeUInt32BE(crc32(b.subarray(4, -4)), b.length - 4)
    return b
  }
  return Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'),
    chunk('IHDR', Buffer.from('00000100000001000806000000', 'hex')),
    chunk('IDAT', deflateSync(Buffer.alloc(256 * 1025))), chunk('IEND', Buffer.alloc(0))])
}
function fixture(t) {
  const root = mkdtempSync(join(import.meta.dirname, '.fixture-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  const bin = join(root, 'two programs é'), out = join(root, 'Savrion.app')
  const file = (name) => join(out, 'Contents', name)
  const desktop = join(root, 'apps/desktop')
  mkdirSync(join(desktop, 'icons'), { recursive: true })
  mkdirSync(join(root, 'packaging'))
  mkdirSync(bin)
  writeFileSync(join(desktop, 'icons/icon.png'), png())
  writeFileSync(join(desktop, 'tauri.conf.json'), JSON.stringify({ productName: 'Savrion', identifier: 'dev.savrion.desktop' }))
  writeFileSync(join(root, 'Cargo.toml'), '[workspace.package]\r\nversion = "0.12.3"\r\n')
  writeFileSync(join(root, 'LICENSE'), 'Synthetic licence')
  writeFileSync(join(root, 'packaging/notices.txt'), 'Synthetic notices')
  writeFileSync(join(bin, 'savrion'), thin())
  writeFileSync(join(bin, 'savrion-engine'), thin(arm, 0x0c0102))
  const speech = thin(arm, 0x0b0000)
  speech.write('speech', 80)
  writeFileSync(join(bin, 'savrion-dictation'), speech)
  writeFileSync(join(bin, 'not-requested'), 'unrelated')
  return { root, bin, out, file }
}

test('assembles a Finder bundle with its engine and speech program beside the desktop and no unrelated files', t => {
  const f = fixture(t)
  mac.build(f)
  assert.deepEqual(mac.check(f).architectures, ['arm64'])
  const plist = readFileSync(f.file('Info.plist'), 'utf8')
  for (const [k, v] of Object.entries({
    CFBundleExecutable: 'savrion', CFBundleName: 'Savrion', CFBundlePackageType: 'APPL',
    CFBundleIdentifier: 'dev.savrion.desktop', CFBundleShortVersionString: '0.12.3',
    CFBundleVersion: '0.12.3', LSMinimumSystemVersion: '12.1.2', CFBundleIconFile: 'Savrion.icns',
  })) assert.ok(plist.includes('<key>' + k + '</key><string>' + v + '</string>'), k)
  assert.match(plist, /<key>NSMicrophoneUsageDescription<\/key><string>[^<]+<\/string>/)
  for (const place of ['DocumentsFolder', 'DesktopFolder', 'DownloadsFolder', 'RemovableVolumes', 'NetworkVolumes'])
    assert.match(plist, new RegExp('<key>NS' + place + 'UsageDescription</key><string>So agents can [^<&]+</string>'), place)
  assert.ok(!plist.includes(f.root))
  assert.deepEqual(readdirSync(f.file('MacOS')).sort(), ['savrion', 'savrion-dictation', 'savrion-engine'])
  for (const program of ['savrion', 'savrion-engine', 'savrion-dictation']) {
    const path = f.file('MacOS/' + program)
    assert.deepEqual(readFileSync(path), readFileSync(join(f.bin, program)))
    if (process.platform !== 'win32') assert.equal(statSync(path).mode & 0o7777, 0o755)
  }
  const icon = readFileSync(f.file('Resources/Savrion.icns'))
  assert.equal(icon.toString('ascii', 0, 4), 'icns')
  assert.equal(icon.readUInt32BE(4), icon.length)
  assert.equal(icon.toString('ascii', 8, 12), 'ic08')
  assert.equal(icon.readUInt32BE(12), icon.length - 8)
  assert.deepEqual(icon.subarray(16), png())
  assert.equal(readFileSync(f.file('Resources/LICENSE.txt'), 'utf8'), 'Synthetic licence')
  assert.equal(readFileSync(f.file('Resources/third-party.txt'), 'utf8'), 'Synthetic notices')
})

test('the oldest macOS is the same in the message, the page, the program for speech, the install script and what people read', () => {
  const read = (path) => readFileSync(join(import.meta.dirname, '../..', path), 'utf8')
  // The programs start on an older one too, to say what they need.
  assert.match(read('.github/workflows/mac-build.yml'), /^      MACOSX_DEPLOYMENT_TARGET: '11\.0'$/m)
  // Tauri gives the window another one than the other programs, unless this says it.
  assert.equal(JSON.parse(read('apps/desktop/tauri.conf.json')).bundle.macOS.minimumSystemVersion, '11.0')
  const [, oldest] = /^const NEEDS: &str = "(\d+\.\d+)";$/m.exec(read('apps/desktop/src/older_mac.rs').replaceAll('\r', ''))
  assert.equal(OLDEST_MAC, oldest)
  // Which Safari a macOS came with. The page is built for that one, because its WebKit shows it.
  const safari = { '13.3': '16.4', '14.0': '17.0', '15.0': '18.0' }[oldest]
  assert.ok(safari, 'say here which Safari macOS ' + oldest + ' came with')
  assert.match(read('ui/vite.config.ts'), new RegExp("target: \\['chrome\\d+', 'safari" + safari.replace('.0', '(\\.0)?').replace('.4', '\\.4') + "'\\]"))
  for (const path of ['README.md', 'docs/guide/faq.md', 'packaging/mac/install.sh']) assert.ok(read(path).includes('macOS ' + oldest + ' or newer'), path)
})

test('only the program for speech may need a newer macOS than the app says', t => {
  const f = fixture(t), speech = thin(arm, 0x0d0300)
  speech.write('speech', 80)
  writeFileSync(join(f.bin, 'savrion-dictation'), speech)
  mac.build(f)
  assert.match(readFileSync(f.file('Info.plist'), 'utf8'), /<key>LSMinimumSystemVersion<\/key><string>12\.1\.2<\/string>/)
})

test('what a program takes from the system is read with its library, and whether it starts without', () => {
  const lib = (name, cmd) => { const b = Buffer.alloc(24 + Math.ceil((name.length + 1) / 8) * 8); [cmd, b.length, 24].forEach((v, i) => b.writeUInt32LE(v, 4 * i)); b.write(name, 24); return b }
  const names = ['', '_malloc', '_newer', '_own', '_here'], strings = Buffer.from(names.join('\0') + '\0'), at = (n) => names.slice(0, names.indexOf(n)).join('\0').length + (names.indexOf(n) ? 1 : 0)
  const one = (n, type, about) => { const b = Buffer.alloc(16); b.writeUInt32LE(at(n), 0); b[4] = type; b.writeUInt16LE(about, 6); return b }
  const table = Buffer.alloc(24), commands = [thin().subarray(32, 80), lib('/usr/lib/libSystem.B.dylib', 0xc), lib('/System/Library/Frameworks/New.framework/Versions/A/New', 0x80000018), table], size = Buffer.concat(commands).length
  const rows = [one('_malloc', 1, 0x100), one('_newer', 1, 0x240), one('_own', 0x0f, 0), one('_here', 0, 0), one('_malloc', 0x65, 0x100)]
  ;[2, 24, 32 + size, rows.length, 32 + size + 16 * rows.length, strings.length].forEach((v, i) => table.writeUInt32LE(v, 4 * i))
  const b = Buffer.concat([thin().subarray(0, 32), ...commands, ...rows, strings]); b.writeUInt32LE(5, 16); b.writeUInt32LE(size, 20); b.writeUInt32LE(32 + size, 64)
  assert.deepEqual(takes(b), [{ arch: 'arm64', minimum: '11.0.0', libraries: [{ name: '/usr/lib/libSystem.B.dylib', weak: false }, { name: '/System/Library/Frameworks/New.framework/Versions/A/New', weak: true }],
    names: [{ name: '_malloc', weak: false, from: '/usr/lib/libSystem.B.dylib' }, { name: '_newer', weak: true, from: '/System/Library/Frameworks/New.framework/Versions/A/New' }] }])
})

test('each name of the system is asked of the headers, and the answer of clang is understood', () => {
  assert.equal(use('_malloc'), '(void)&(malloc);'); assert.equal(use('___error'), '(void)&(__error);'); assert.equal(use('_opendir$INODE64'), '(void)&(opendir);'); assert.equal(use('_fopen$DARWIN_EXTSN'), '(void)&(fopen);')
  assert.equal(use('_OBJC_CLASS_$_NSAlert'), '(void)[NSAlert class];'); for (const n of ['dyld_stub_binder', '__ZdlPv', '_cblas_sgemm$NEWLAPACK', '_OBJC_EHTYPE_$_NSException']) assert.equal(use(n), null, n)
  const { unknown, since } = heard(["names.m:3:11: error: use of undeclared identifier 'odd'", "names.m:7:11: warning: 'backtrace_async' is only available on macOS 12.0 or newer [-Wunguarded-availability-new]", "names.m:7:11: note: enclose 'backtrace_async' in a __builtin_available check", "/a/b.h:9:1: error: something else"].join('\n'))
  assert.deepEqual([[...unknown], [...since]], [[3], [[7, '12.0']]])
  assert.ok(older('11.0', '12.0') && older('13.2.9', '13.3') && !older('13.3.0', '13.3') && !older('14', '13.3'))
  // These two came with macOS 13, and a newer clang writes them for a program that is made for it.
  for (const n of ['_objc_claimAutoreleasedReturnValue', '_objc_retain_x19']) assert.ok(!BEFORE.has(n), n)
})

test('a permissive umask cannot make the app or its directories writable by others', { skip: process.platform === 'win32' }, t => {
  const f = fixture(t)
  const previous = process.umask(0)
  try { mac.build(f) } finally { process.umask(previous) }
  mac.check(f)
  assert.equal(statSync(f.out).mode & 0o7777, 0o700)
  for (const dir of [f.file(''), f.file('MacOS'), f.file('Resources')])
    assert.equal(statSync(dir).mode & 0o7777, 0o755)
})

test('check refuses writable bundle directories without repairing them', { skip: process.platform === 'win32' }, t => {
  const f = fixture(t)
  mac.build(f)
  for (const dir of [f.out, f.file(''), f.file('MacOS'), f.file('Resources')]) {
    const original = statSync(dir).mode & 0o7777
    try {
      chmodSync(dir, 0o775)
      assert.throws(() => mac.check(f), /directory permissions/)
      assert.equal(statSync(dir).mode & 0o7777, 0o775)
    } finally { chmodSync(dir, original) }
  }
})

test('prepared Mac notices accompany the project notices in a universal build', t => {
  const f = fixture(t)
  for (const name of ['savrion', 'savrion-engine', 'savrion-dictation']) writeFileSync(join(f.bin, name), fat(name))
  const notices = join(f.root, 'mac-extra.txt')
  writeFileSync(notices, 'Additional Mac licences')
  mac.build({ ...f, notices })
  assert.deepEqual(mac.check({ ...f, notices }).architectures.sort(), ['arm64', 'x86_64'])
  const text = readFileSync(f.file('Resources/third-party.txt'), 'utf8')
  assert.ok(text.includes('Synthetic notices') && text.includes('Additional Mac licences'))
})

test('accepts a legacy Intel deployment target from LC_VERSION_MIN_MACOSX', t => {
  const f = fixture(t), b = thin(intel)
  b.writeUInt32LE(40, 20)
  b.writeUInt32LE(0x24, 32)
  b.writeUInt32LE(16, 36)
  b.writeUInt32LE(0x0a0f00, 40)
  b.copy(b, 48, 56, 80)
  for (const name of ['savrion', 'savrion-engine', 'savrion-dictation']) {
    b.fill(0, 80).write(name.slice(0, 16).replace('savrion-', ''), 80)
    writeFileSync(join(f.bin, name), b)
  }
  assert.deepEqual(mac.build(f).architectures, ['x86_64'])
  assert.ok(readFileSync(f.file('Info.plist'), 'utf8').includes('10.15.0'))
})

test('rejects an arm64e engine paired with a generic arm64 desktop', t => {
  const f = fixture(t)
  const engine = thin(arm, 0x0c0102)
  engine.writeUInt32LE(2, 8)
  writeFileSync(join(f.bin, 'savrion-engine'), engine)
  assert.throws(() => mac.build(f), /CPU subtype/)
  assert.equal(existsSync(f.out), false)
})

test('rejects an Intel universal entry whose subtype differs from its slice', t => {
  const f = fixture(t)
  const engine = fat('savrion-engine')
  engine.writeUInt32BE(8, 12) // x86_64h in the table, generic x86_64 in the slice.
  writeFileSync(join(f.bin, 'savrion'), fat())
  writeFileSync(join(f.bin, 'savrion-dictation'), fat('savrion-dictation'))
  writeFileSync(join(f.bin, 'savrion-engine'), engine)
  assert.throws(() => mac.build(f), /CPU subtype/)
  assert.equal(existsSync(f.out), false)
})

test('Intel capability bits do not change the CPU subtype', t => {
  const f = fixture(t)
  const engine = fat('savrion-engine')
  engine.writeUInt32LE(0x80000003, 4096 + 8)
  writeFileSync(join(f.bin, 'savrion-dictation'), fat('savrion-dictation'))
  writeFileSync(join(f.bin, 'savrion'), fat())
  writeFileSync(join(f.bin, 'savrion-engine'), engine)
  assert.deepEqual(mac.build(f).architectures, ['arm64', 'x86_64'])
})

test('rejects a second copy of the desktop in place of its engine', t => {
  const f = fixture(t)
  copyFileSync(join(f.bin, 'savrion'), join(f.bin, 'savrion-engine'))
  assert.throws(() => mac.build(f), /identical.*arm64/)
  assert.equal(existsSync(f.out), false)
})

test('rejects a universal bundle even when only the Intel slice is duplicated', t => {
  const f = fixture(t), desktop = fat(), engine = fat('savrion-engine')
  desktop.copy(engine, 4096, 4096, 4096 + 96)
  writeFileSync(join(f.bin, 'savrion-dictation'), fat('savrion-dictation'))
  writeFileSync(join(f.bin, 'savrion'), desktop)
  writeFileSync(join(f.bin, 'savrion-engine'), engine)
  assert.throws(() => mac.build(f), /identical.*x86_64/)
  assert.equal(existsSync(f.out), false)
})

for (const [label, change] of [
  ['missing engine', f => {
    renameSync(join(f.bin, 'savrion-engine'), join(f.bin, 'old-engine'))
    assert.deepEqual(readdirSync(f.bin).sort(), ['not-requested', 'old-engine', 'savrion', 'savrion-dictation'])
  }],
  ['missing speech program', f => renameSync(join(f.bin, 'savrion-dictation'), join(f.bin, 'old-speech'))],
  ['engine in place of the speech program', f => copyFileSync(join(f.bin, 'savrion-engine'), join(f.bin, 'savrion-dictation'))],
  ['empty notices', f => writeFileSync(join(f.root, 'packaging/notices.txt'), '  ')],
  ['missing licence', f => rmSync(join(f.root, 'LICENSE'))],
  ['invalid version', f => writeFileSync(join(f.root, 'Cargo.toml'), '[workspace.package]\nversion = "1.0&"')],
  ['wrong icon size', f => { const b = png(); b.writeUInt32BE(64, 16); writeFileSync(join(f.root, 'apps/desktop/icons/icon.png'), b) }],
  ['Windows executable', f => writeFileSync(join(f.bin, 'savrion'), 'MZ')],
  ['mismatched architecture', f => writeFileSync(join(f.bin, 'savrion-engine'), thin(intel))],
  ['iOS executable', f => writeFileSync(join(f.bin, 'savrion-engine'), thin(arm, 0x0b0000, 2))],
  ['dynamic library', f => { const b = thin(); b.writeUInt32LE(6, 12); writeFileSync(join(f.bin, 'savrion'), b) }],
  ['truncated load commands', f => writeFileSync(join(f.bin, 'savrion'), thin().subarray(0, 60))],
  ['overlapping slices', f => {
    for (const name of ['savrion', 'savrion-engine', 'savrion-dictation']) {
      const b = fat(name)
      b.writeUInt32BE(4096, 36)
      writeFileSync(join(f.bin, name), b)
    }
  }],
]) test('refuses ' + label + ' before creating any app', t => {
  const f = fixture(t)
  change(f)
  assert.throws(() => mac.build(f))
  assert.equal(existsSync(f.out), false)
})

for (const [source, path, command] of [
  ['savrion', '/opt/homebrew/opt/dependency/lib/libexample.dylib', 0xc],
  ['savrion-engine', '/usr/local/lib/libexample.dylib', 0xc],
  ['savrion', '/Library/Developer/CommandLineTools/usr/lib/libexample.dylib', 0x8000001f],
  ['savrion-engine', '@executable_path/../Frameworks/libexample.dylib', 0x20],
  ['savrion', '@rpath/libexample.dylib', 0x80000023],
  ['savrion-engine', '/usr/lib/../../opt/libexample.dylib', 0xc],
  ['savrion', '/opt/local/dyld', 0xe],
]) test('rejects a machine-specific dependency in ' + source + ' at ' + path, t => {
  const f = fixture(t)
  writeFileSync(join(f.bin, source), linked(path, command))
  assert.throws(() => mac.build(f), /dependency/)
  assert.equal(existsSync(f.out), false)
})

test('accepts system libraries, frameworks and the macOS loader', t => {
  const f = fixture(t)
  for (const [name, path] of [['savrion', '/System/Library/Frameworks/AppKit.framework/Versions/C/AppKit'],
    ['savrion-engine', '/usr/lib/libSystem.B.dylib']]) writeFileSync(join(f.bin, name), linked(path))
  mac.build(f)
  mac.check(f)
  writeFileSync(join(f.bin, 'savrion-engine'), linked('/usr/lib/dyld', 0xe))
  assert.throws(() => mac.check(f), /Bundle differs/)
})

test('requires a terminated dependency name inside its own load command', t => {
  const f = fixture(t), b = linked('/usr/lib/libSystem.B.dylib')
  b.fill(65, 80 + 24, b.readUInt32LE(64))
  writeFileSync(join(f.bin, 'savrion'), b)
  assert.throws(() => mac.build(f), /dependency/)
})

test('the checked-in Mac icon source fits the packaged ICNS representation', t => {
  const f = fixture(t)
  const asset = readFileSync(new URL('../../apps/desktop/icons/icon.png', import.meta.url))
  writeFileSync(join(f.root, 'apps/desktop/icons/icon.png'), asset)
  mac.build(f)
  assert.deepEqual(readFileSync(f.file('Resources/Savrion.icns')).subarray(16), asset)
})

test('an existing app and its contents stay untouched', t => {
  const f = fixture(t)
  mkdirSync(f.out)
  writeFileSync(join(f.out, 'kept'), 'before')
  assert.throws(() => mac.build(f))
  assert.deepEqual(readdirSync(f.out), ['kept'])
  assert.equal(readFileSync(join(f.out, 'kept'), 'utf8'), 'before')
})

test('check detects a changed executable, missing notice, modified plist and unexpected files', t => {
  const f = fixture(t)
  mac.build(f)
  for (const path of ['Info.plist', 'MacOS/savrion-engine', 'MacOS/savrion-dictation', 'Resources/third-party.txt']) {
    const old = readFileSync(f.file(path))
    writeFileSync(f.file(path), 'changed')
    assert.throws(() => mac.check(f))
    writeFileSync(f.file(path), old)
  }
  if (process.platform !== 'win32') {
    chmodSync(f.file('MacOS/savrion'), 0o644)
    assert.throws(() => mac.check(f))
    chmodSync(f.file('MacOS/savrion'), 0o755)
  }
  writeFileSync(f.file('Resources/unexpected'), 'extra')
  assert.throws(() => mac.check(f))
  rmSync(f.file('Resources/unexpected'))
  rmSync(f.file('Resources/third-party.txt'))
  assert.throws(() => mac.check(f))
})

test('check refuses a substituted directory even if its contents match', t => {
  const f = fixture(t)
  mac.build(f)
  const other = join(f.root, 'moved')
  renameSync(f.file('MacOS'), other)
  symlinkSync(other, f.file('MacOS'), process.platform === 'win32' ? 'junction' : 'dir')
  assert.throws(() => mac.check(f))
})

test('the CLI assembles and rechecks the synthetic bundle, never signing or starting it', t => {
  const f = fixture(t), scripts = join(f.root, 'packaging/mac')
  mkdirSync(scripts)
  for (const name of ['bundle.mjs', 'macho.mjs', 'licences.mjs']) copyFileSync(join(import.meta.dirname, name), join(scripts, name))
  const cli = (verb, ...extra) => spawnSync(process.execPath, [
    join(scripts, 'bundle.mjs'), verb, '--with', f.bin, '--out', f.out, ...extra,
  ], { cwd: f.root, encoding: 'utf8', windowsHide: true, timeout: 20_000, killSignal: 'SIGKILL' })
  assert.equal(cli('build', '--sign').status, 1)
  const bypass = cli('build', '--reviewed', '--notices', join(f.root, 'packaging/notices.txt'))
  assert.equal(bypass.status, 1)
  assert.match(bypass.stderr, /Use --reviewed without --notices/)
  assert.equal(existsSync(f.out), false)
  const built = cli('build')
  assert.equal(built.status, 0, built.stderr)
  assert.match(built.stdout, /Mac dependency notices are pending/)
  assert.equal(cli('check').status, 0)
  assert.equal(cli('build').status, 1)
  writeFileSync(f.file('MacOS/savrion'), 'edited')
  assert.equal(cli('check').status, 1)
})

test('Applications accepts a shared app root while keeping private and staging roots private', async t => {
  const f = fixture(t)
  const { constants } = await import('node:fs')
  function drag(source, target) {
    mkdirSync(target, { mode: 0o755 })
    for (const entry of readdirSync(source, { withFileTypes: true })) {
      const from = join(source, entry.name), to = join(target, entry.name)
      if (entry.isDirectory()) drag(from, to)
      else {
        assert.ok(entry.isFile())
        copyFileSync(from, to, constants.COPYFILE_EXCL)
      }
      if (process.platform !== 'win32') chmodSync(to, statSync(from).mode & 0o777)
    }
    if (process.platform !== 'win32') chmodSync(target, statSync(source).mode & 0o777)
  }
  const shared = { ...f, applications: true }
  mac.build(shared)
  mac.check(shared)
  if (process.platform !== 'win32') {
    assert.equal(statSync(f.out).mode & 0o7777, 0o755)
    assert.throws(() => mac.check(f), /directory permissions/)
  }
  const install = join(f.root, 'Applications', 'Savrion.app')
  mkdirSync(join(f.root, 'Applications'))
  drag(f.out, install)
  const installed = { ...shared, out: install }
  mac.check(installed)
  for (const program of ['savrion', 'savrion-engine', 'savrion-dictation']) {
    const path = join(install, 'Contents/MacOS', program)
    assert.deepEqual(readFileSync(path), readFileSync(join(f.bin, program)))
    if (process.platform !== 'win32') assert.equal(statSync(path).mode & 0o7777, 0o755)
  }
  if (process.platform !== 'win32') {
    try {
      chmodSync(install, 0o775)
      assert.throws(() => mac.check(installed), /directory permissions/)
    } finally { chmodSync(install, 0o755) }
  }
})
