// Inspect the intended macOS targets without starting either program.
// Header and load command definitions: XNU EXTERNAL_HEADERS/mach-o/{loader,fat}.h.
const cpuNames = new Map([[0x01000007, 'x86_64'], [0x0100000c, 'arm64']])

// This bundle ships no private libraries. Inspect required, re-exported, lazy
// and upward loads, plus dyld. LC_LOAD_WEAK_DYLIB explicitly permits absence.
const dependencies = new Set([0xc, 0x8000001f, 0x20, 0x80000023, 0xe])
function checkDependency(command, cmd, arch) {
  const loader = cmd === 0xe
  const header = loader ? 12 : 24
  if (command.length <= header) throw Error('Truncated dependency command.')
  const start = command.readUInt32LE(8), end = command.indexOf(0, start)
  if (start < header || end <= start) throw Error('Invalid dependency path.')
  const name = command.toString('utf8', start, end)
  const system = loader ? name === '/usr/lib/dyld'
    : name.startsWith('/usr/lib/') || name.startsWith('/System/Library/')
  if (!system || name.endsWith('/') || name.split('/').includes('..'))
    throw Error('Review a non-system dependency for ' + arch + ' with otool -L and otool -l.')
}

function slice(bytes, expected) {
  const u32 = at => bytes.readUInt32LE(at)
  if (bytes.length < 32 || u32(0) !== 0xfeedfacf || u32(12) !== 2)
    throw Error('Expected a 64-bit Mach-O executable.')
  const arch = cpuNames.get(u32(4))
  if (!arch || (expected && arch !== expected)) throw Error('Unsupported or inconsistent CPU type.')
  const end = 32 + u32(20)
  if (end > bytes.length) throw Error('Truncated load commands.')
  let at = 32, minimum, entry
  for (let i = 0; i < u32(16); i++) {
    if (at + 8 > end) throw Error('Missing load command.')
    const cmd = u32(at), size = u32(at + 4)
    if (size < 8 || size % 8 !== 0 || at + size > end) throw Error('Invalid load command size.')
    if (dependencies.has(cmd)) {
      checkDependency(bytes.subarray(at, at + size), cmd, arch)
    } else if (cmd === 0x32 || cmd === 0x24) {
      // LC_BUILD_VERSION includes a platform. LC_VERSION_MIN_MACOSX predates it.
      if (minimum !== undefined || (cmd === 0x32
        ? size < 24 || u32(at + 8) !== 1 || size !== 24 + 8 * u32(at + 20)
        : size !== 16)) throw Error('Expected one macOS deployment target.')
      minimum = u32(at + (cmd === 0x32 ? 12 : 8))
    } else if (cmd === 0x80000028) {
      if (size !== 24 || entry !== undefined) throw Error('Invalid LC_MAIN command.')
      entry = Number(bytes.readBigUInt64LE(at + 8))
    }
    at += size
  }
  if (at !== end || !minimum || entry === undefined || entry < end || entry >= bytes.length)
    throw Error('Missing macOS target or executable entry point.')
  // The high byte contains capability flags, separate from the CPU subtype.
  return { arch, subtype: u32(8) & 0x00ffffff, minimum, bytes }
}

function slices(bytes) {
  if (bytes.length < 8) throw Error('Missing Mach-O header.')
  const magic = bytes.readUInt32BE(0)
  if (magic !== 0xcafebabe && magic !== 0xcafebabf) return [slice(bytes)]
  const wide = magic === 0xcafebabf, row = wide ? 32 : 20
  const count = bytes.readUInt32BE(4), end = 8 + row * count
  if (!count || end > bytes.length) throw Error('Invalid universal binary table.')
  const ranges = [], result = []
  for (let at = 8; at < end; at += row) {
    const cpu = cpuNames.get(bytes.readUInt32BE(at))
    const offset = wide ? Number(bytes.readBigUInt64BE(at + 8)) : bytes.readUInt32BE(at + 8)
    const length = wide ? Number(bytes.readBigUInt64BE(at + 16)) : bytes.readUInt32BE(at + 12)
    const align = bytes.readUInt32BE(at + (wide ? 24 : 16))
    const stop = offset + length
    if (!cpu || result.some(s => s.arch === cpu) || offset < end || offset % (2 ** align) !== 0 ||
      stop > bytes.length || ranges.some(([a, b]) => a < stop && offset < b))
      throw Error('Invalid universal binary slice.')
    ranges.push([offset, stop])
    const part = slice(bytes.subarray(offset, stop), cpu)
    if (part.subtype !== (bytes.readUInt32BE(at + 4) & 0x00ffffff))
      throw Error('Universal binary CPU subtype differs from its ' + cpu + ' slice.')
    result.push(part)
  }
  return result
}

const version = packed => [packed >>> 16, (packed >>> 8) & 255, packed & 255].join('.')

/// The desktop and the engine first. A program after these may need a newer macOS: the window doesn't start it on an older one.
export function targets(...programs) {
  const all = programs.map(slices)
  const architectures = all[0].map(s => s.arch).sort()
  for (const [i, one] of all.entries()) for (const two of all.slice(i + 1)) {
    if (two.length !== one.length || two.some(s => !architectures.includes(s.arch)))
      throw Error('The programs need matching architectures.')
    // Compare each pair, since universal files can differ on just one CPU.
    for (const { arch, subtype, bytes } of one) {
      const paired = two.find(s => s.arch === arch)
      if (subtype !== paired.subtype)
        throw Error('The programs need matching CPU subtypes for ' + arch + '.')
      if (bytes.equals(paired.bytes))
        throw Error('Two programs are identical for ' + arch + '.')
    }
  }
  // Use the higher minimum where these two differ.
  const packed = Math.max(...all.slice(0, 2).flat().map(s => s.minimum))
  return { architectures, minimum: version(packed) }
}

/// What each slice of a program takes from the system: its libraries, and every name that isn't its own. `weak`: it also starts without.
export function takes(bytes) {
  return slices(bytes).map(({ arch, minimum, bytes: b }) => {
    const u32 = at => b.readUInt32LE(at), text = at => b.toString('utf8', at, b.indexOf(0, at))
    const libraries = []
    let table
    for (let i = 0, at = 32; i < u32(16); at += u32(at + 4), i++) {
      const cmd = u32(at)
      if ([0xc, 0x20, 0x80000018, 0x8000001f, 0x80000023].includes(cmd)) libraries.push({ name: text(at + u32(at + 8)), weak: cmd === 0x80000018 })
      if (cmd === 2) table = { at: u32(at + 8), count: u32(at + 12), names: u32(at + 16) }
    }
    if (!table) throw Error('No table of names for ' + arch + '.')
    const names = []
    for (let i = 0, at = table.at; i < table.count; at += 16, i++) {
      const type = b[at + 4], about = b.readUInt16LE(at + 6)
      // Not for a debugger, not in this program itself, and seen from outside.
      if (type & 0xe0 || type & 0x0e || !(type & 1)) continue
      names.push({ name: text(table.names + u32(at)), weak: !!(about & 0x40), from: libraries[(about >> 8) - 1]?.name ?? null })
    }
    return { arch, minimum: version(minimum), libraries, names }
  })
}
