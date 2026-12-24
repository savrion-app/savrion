// Can the programs start on the oldest macOS that they are made for? Only on a Mac with Xcode, and nothing is started:
//   node packaging/mac/oldest.mjs <Savrion.app> [<folder for what it found>]
// macOS ends a program at once when a library or a name that it always needs isn't there. So each program must be made for the
// macOS that was promised, and everything that it takes from the system must be in that one. The headers of Apple say since when
// something is there, and clang reads them: a small file that uses every name is compiled for the oldest macOS, never linked or run.
// A name that no header has must be in BEFORE. What is asked for while Savrion runs, such as an Objective-C class, isn't seen here.
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { OLDEST_MAC } from '../speech.mjs'
import { takes } from './macho.mjs'

/// In macOS 11, from the lists of Apple's documentation: every one of these came with 11.0 or before.
const LIBRARIES = /^\/(?:System\/Library\/Frameworks\/(?:AVFoundation|Accelerate|AppKit|ApplicationServices|AudioToolbox|CFNetwork|Carbon|Cocoa|ColorSync|CoreAudio|CoreFoundation|CoreGraphics|CoreMedia|CoreServices|CoreText|CoreVideo|DiskArbitration|Foundation|IOKit|IOSurface|ImageIO|LocalAuthentication|Metal|MetalKit|Network|OpenGL|QuartzCore|Quartz|Security|ServiceManagement|SystemConfiguration|UniformTypeIdentifiers|UserNotifications|WebKit)\.framework\/Versions\/\w+\/\w+|usr\/lib\/(?:libSystem\.B|libobjc\.A|libc\+\+\.1|libc\+\+abi|libiconv\.2|libz\.1|libresolv\.9|libsqlite3)\.dylib)$/

const HEADERS = `Cocoa/Cocoa.h WebKit/WebKit.h UserNotifications/UserNotifications.h Carbon/Carbon.h CoreServices/CoreServices.h ApplicationServices/ApplicationServices.h
Security/Security.h SystemConfiguration/SystemConfiguration.h QuartzCore/QuartzCore.h ImageIO/ImageIO.h Metal/Metal.h Accelerate/Accelerate.h
IOKit/IOKitLib.h IOKit/ps/IOPowerSources.h IOKit/pwr_mgt/IOPMLib.h UniformTypeIdentifiers/UniformTypeIdentifiers.h CFNetwork/CFNetwork.h
CommonCrypto/CommonCrypto.h CommonCrypto/CommonRandom.h Block.h dispatch/dispatch.h objc/objc.h objc/runtime.h objc/message.h objc/objc-exception.h objc/objc-sync.h
os/log.h os/lock.h os/signpost.h os/activity.h mach/mach.h mach/mach_time.h mach/mach_vm.h mach/thread_policy.h mach-o/dyld.h mach-o/getsect.h libproc.h crt_externs.h unwind.h execinfo.h malloc/malloc.h
pthread.h pthread/qos.h pthread/spawn.h spawn.h dlfcn.h errno.h assert.h ctype.h wctype.h wchar.h runetype.h locale.h xlocale.h langinfo.h math.h fenv.h setjmp.h signal.h stdio.h stdlib.h string.h strings.h time.h
unistd.h fcntl.h dirent.h fnmatch.h glob.h ftw.h fts.h getopt.h grp.h pwd.h uuid/uuid.h utime.h util.h termios.h poll.h aio.h semaphore.h syslog.h sysexits.h regex.h search.h libgen.h
netdb.h ifaddrs.h resolv.h dns_sd.h arpa/inet.h net/if.h net/if_dl.h netinet/in.h netinet/tcp.h copyfile.h removefile.h membership.h iconv.h zlib.h sqlite3.h notify.h sandbox.h
sys/types.h sys/acl.h sys/attr.h sys/clonefile.h sys/event.h sys/file.h sys/ioctl.h sys/ipc.h sys/mman.h sys/mount.h sys/param.h sys/ptrace.h sys/random.h sys/resource.h sys/select.h sys/sem.h sys/shm.h
sys/socket.h sys/stat.h sys/statvfs.h sys/sysctl.h sys/time.h sys/times.h sys/uio.h sys/un.h sys/utsname.h sys/wait.h sys/xattr.h libkern/OSAtomic.h libkern/OSCacheControl.h`.split(/\s+/)

/// No header has these, because a compiler writes them itself. Each is as old as macOS 10.15 or older.
export const BEFORE = new Set(`dyld_stub_binder __tlv_bootstrap ___CFConstantStringClassReference ___stack_chk_fail ___stack_chk_guard ___chkstk_darwin ____chkstk_darwin ___bzero _bzero
___memcpy_chk ___memmove_chk ___memset_chk ___strcpy_chk ___strncpy_chk ___strcat_chk ___strncat_chk ___strlcpy_chk ___strlcat_chk ___snprintf_chk ___vsnprintf_chk ___sprintf_chk ___vsprintf_chk
___sincos_stret ___sincosf_stret ___sincospi_stret ___sincospif_stret ___exp10 ___exp10f __NSConcreteGlobalBlock __NSConcreteStackBlock __NSConcreteMallocBlock __Block_object_assign __Block_object_dispose
___cxa_atexit ___cxa_thread_atexit ___cxa_throw ___cxa_begin_catch ___cxa_end_catch ___cxa_allocate_exception ___cxa_free_exception ___cxa_guard_acquire ___cxa_guard_release ___cxa_guard_abort ___cxa_pure_virtual ___cxa_rethrow ___gxx_personality_v0 ___objc_personality_v0
__Unwind_GetDataRelBase __Unwind_GetTextRelBase __tlv_atexit _environ __dispatch_main_q __os_log_default __os_log_impl __os_log_error_impl __os_log_debug_impl __availability_version_check
__objc_empty_cache __objc_empty_vtable _objc_msgSend _objc_msgSend_stret _objc_msgSend_fpret _objc_msgSendSuper _objc_msgSendSuper_stret _objc_msgSendSuper2 _objc_msgSendSuper2_stret
_objc_alloc _objc_alloc_init _objc_allocWithZone _objc_opt_class _objc_opt_isKindOfClass _objc_opt_new _objc_opt_respondsToSelector _objc_opt_self _objc_retain _objc_release _objc_autorelease _objc_retainBlock _objc_retainAutorelease
_objc_autoreleaseReturnValue _objc_retainAutoreleaseReturnValue _objc_retainAutoreleasedReturnValue _objc_unsafeClaimAutoreleasedReturnValue _objc_autoreleasePoolPush _objc_autoreleasePoolPop _objc_storeStrong
_objc_initWeak _objc_initWeakOrNil _objc_storeWeak _objc_storeWeakOrNil _objc_loadWeak _objc_loadWeakRetained _objc_destroyWeak _objc_copyWeak _objc_moveWeak _objc_begin_catch _objc_end_catch _objc_exception_throw _objc_exception_rethrow _objc_terminate _OBJC_EHTYPE_id`.split(/\s+/))

/// Newer than the oldest macOS, and only used after a look whether they are there: name, and where that look is.
export const LOOKS = new Map([])

/// The C of a name, or null when only a compiler knows it.
export function use(name) {
  const kind = /^_OBJC_(?:META)?CLASS_\$_(\w+)$/.exec(name)
  if (kind) return `(void)[${kind[1]} class];`
  // `_open$NOCANCEL` is `open`: the rest says how it behaves.
  const c = /^_([A-Za-z_]\w*?)(?:\$(?!NEWLAPACK)\w+)*$/.exec(name)
  return c && !name.startsWith('__Z') && !name.startsWith('_OBJC_') ? `(void)&(${c[1]});` : null
}
export const older = (a, b) => { const [x, y] = [a, b].map(v => v.split('.').map(Number)); for (let i = 0; i < 3; i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) < (y[i] ?? 0); return false }

/// What clang says: the lines whose name it doesn't know, and since which macOS the others are there.
export function heard(text) {
  const unknown = new Set(), since = new Map()
  for (const [, line, kind, words] of text.matchAll(/^[^\n:]*names\.m:(\d+):\d+: (error|warning): (.*)$/gm)) {
    const from = /is only available on macOS (\d+(?:\.\d+)*) or newer/.exec(words)?.[1]
    if (from) since.set(+line, from); else if (kind === 'error') unknown.add(+line)
  }
  return { unknown, since }
}

const brings = headers => headers.map(h => `#if __has_include(<${h}>)\n#import <${h}>\n#endif\n`).join('')
function clang(file, arch, oldest) {
  const r = spawnSync('xcrun', ['--sdk', 'macosx', 'clang', '-fsyntax-only', '-fobjc-arc', '-Wno-everything', '-Wunguarded-availability', '-ferror-limit=0', '-fno-color-diagnostics', '-target', `${arch}-apple-macos${oldest}`, file], { encoding: 'utf8', maxBuffer: 1 << 28 })
  if (r.error) throw r.error
  return r
}
/// Another Xcode can have a header that doesn't go with the others. What only that one says is then not known, which is said.
function headers(folder) {
  const file = join(folder, 'headers.m'), fits = all => { writeFileSync(file, brings(all)); return clang(file, 'x86_64', '11.0').status === 0 }
  if (!fits(HEADERS)) HEADERS.splice(0, HEADERS.length, ...HEADERS.reduce((good, h) => { if (fits([...good, h])) good.push(h); else console.log(`Without ${h}, which doesn’t go with the others`); return good }, []))
}

/// Since when each name is there. Undefined: no header has it. Null: in the oldest one already.
function since(names, arch, oldest, folder) {
  // The last one came with macOS 12.0 for certain, so it shows that the question works.
  const CHECK = '_backtrace_async', all = [...names, CHECK], file = join(folder, 'names.m'), left = new Map(all.map((name, i) => [i + 1, name]))
  const start = brings(HEADERS)
  const ask = () => {
    writeFileSync(file, `${start}void all(void) {\n#line 1 "names.m"\n${all.map((name, i) => left.has(i + 1) ? use(name) : '').join('\n')}\n}\n`)
    const r = clang(file, arch, oldest)
    return { ...heard(r.stderr), good: r.status === 0, said: r.stderr }
  }
  let r = ask()
  // Without the unknown ones, or an error could keep the rest from being looked at.
  for (let i = 0; !r.good && i < 5; i++) {
    if (!r.unknown.size) throw Error('clang stops: ' + r.said.slice(0, 2000))
    for (const line of r.unknown) left.delete(line)
    r = ask()
  }
  if (!r.good) throw Error('clang goes on finding errors: ' + r.said.slice(0, 2000))
  if (older(oldest, '12.0') && r.since.get(all.length) !== '12.0') throw Error('The question doesn’t work: ' + CHECK + ' came with macOS 12.0, and clang says ' + r.since.get(all.length))
  return new Map(names.map((name, i) => [name, left.has(i + 1) ? r.since.get(i + 1) ?? null : undefined]))
}

if (import.meta.main) {
  const [app, out] = process.argv.slice(2)
  if (!app || process.platform !== 'darwin') { console.error('On a Mac: node packaging/mac/oldest.mjs <Savrion.app> [<folder for what it found>]'); process.exit(1) }
  const said = spawnSync('/usr/libexec/PlistBuddy', ['-c', 'Print :LSMinimumSystemVersion', join(resolve(app), 'Contents/Info.plist')], { encoding: 'utf8' }).stdout.trim()
  const folder = mkdtempSync(join(tmpdir(), 'savrion-oldest-')), wrong = []
  if (out) mkdirSync(out, { recursive: true })
  try {
    headers(folder)
    for (const program of ['savrion', 'savrion-engine', 'savrion-dictation']) {
      const speech = program === 'savrion-dictation', oldest = speech ? OLDEST_MAC : said
      for (const { arch, minimum, libraries, names } of takes(readFileSync(join(resolve(app), 'Contents/MacOS', program)))) {
        const no = line => wrong.push(`${program} (${arch}): ${line}`), full = v => [...v.split('.'), '0', '0'].slice(0, 3).join('.')
        if (minimum !== full(oldest)) no(`made for macOS ${minimum}, and not for ${oldest}`)
        for (const l of libraries) if (!LIBRARIES.test(l.name) && !l.weak) no(`the library ${l.name} isn’t known to be in macOS 11`)
        // The compiler itself refuses what a newer library of C++ has, because it knows for which macOS the program is made.
        const cpp = names.filter(n => speech && n.name.startsWith('__Z')), rest = names.filter(n => !cpp.includes(n) && !BEFORE.has(n.name))
        const asked = rest.filter(n => use(n.name)), found = since(asked.map(n => n.name), arch, oldest, folder), weak = []
        for (const n of rest) {
          const from = n.name.endsWith('$NEWLAPACK') ? (older(oldest, '13.3') ? '13.3' : null) : found.get(n.name)
          if (from === undefined) no(`it isn’t known since when ${n.name} is there (${n.from}${n.weak ? ', weak' : ''})`)
          else if (from && !n.weak) no(`${n.name} came with macOS ${from}, and the program can’t start without it (${n.from})`)
          else if (from && !LOOKS.has(n.name)) no(`${n.name} came with macOS ${from}. The program starts without it, but who looks whether it’s there?`)
          if (n.weak) weak.push(n.name)
        }
        console.log(`${program} (${arch}): made for macOS ${minimum}. ${libraries.length} libraries, ${names.length} names: ${asked.length} asked of the headers, ${names.length - rest.length - cpp.length} from the compiler${cpp.length ? `, ${cpp.length} of C++` : ''}. Weak: ${weak.join(' ') || 'none'}`)
        if (out) writeFileSync(join(out, `${program}-${arch}.txt`), [...libraries.map(l => `library ${l.name}${l.weak ? ' weak' : ''}`), ...names.map(n => `${n.name} ${n.weak ? 'weak ' : ''}${n.from?.split('/').at(-1)} ${found.get(n.name) ?? ''}`)].join('\n') + '\n')
      }
    }
  } finally { rmSync(folder, { recursive: true, force: true }) }
  for (const line of wrong) console.error(`::error::${line}`)
  console.log(wrong.length ? `${wrong.length} things to look at` : `Every program can start on the macOS that it is made for. The app says ${said}.`)
  process.exitCode = wrong.length ? 1 : 0
}
