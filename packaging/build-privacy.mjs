// Keep checks and the compiler's prefix map in sync. A --with build is already
// compiled, so it only gets the checks, including its extra staging folder.
export function buildPrivacy(home, root, target, from) {
  const paths = [[home, '~'], [root, '/workspace'], [target, '/build']]
  // rustc applies the last matching prefix.
  paths.sort(([a], [b]) => a.length - b.length)
  const flags = paths.flatMap(([path, to]) => [path, path.replaceAll('\\', '/')].map(prefix =>
    '--remap-path-prefix=' + prefix + '=' + to))
  const normalize = text => text.replace(/[\\/]+/g, '/').toLowerCase()
  const names = [home, root, target, from].filter(Boolean).map(normalize)
  const contains = text => {
    const normalized = normalize(text)
    return names.some(name => normalized.includes(name))
  }
  // Avoid decoding a whole executable into several large strings. Overlap
  // covers paths split across chunks, including escaped separators.
  const overlap = Math.max(...names.map(name => name.length)) * 4 + 8
  function problem(bytes) {
    for (let start = 0; start < bytes.length; start += 65536) {
      const part = bytes.subarray(start, start + 65536 + overlap)
      if (contains(part.toString('utf8')) || contains(part.toString('utf16le')) || contains(part.toString('utf16le', 1)))
        return 'contains a local build path'
    }
    return null
  }
  return { flags, problem }
}
