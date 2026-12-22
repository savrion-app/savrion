// Trusted, locked checkout only. Never fetch dependencies to prepare attribution.
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { lstatSync, readFileSync, readdirSync } from 'node:fs'
import { dirname, join } from 'node:path'

const targets = { arm64: 'aarch64-apple-darwin', x86_64: 'x86_64-apple-darwin' }
function metadata(target, root) {
  return JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--frozen',
    '--features', 'dictation/speech', '--filter-platform', target], { cwd: root, encoding: 'utf8', windowsHide: true, maxBuffer: 1 << 28 }))
}

function text(path) {
  if (!lstatSync(path).isFile()) throw Error('Expected regular licence file.')
  const s = new TextDecoder('utf-8', { fatal: true }).decode(readFileSync(path)).replace(/\r\n/g, '\n').trim()
  if (!s || s.includes('\0')) throw Error('Missing licence or invalid text.')
  return s
}

function inventory(root) {
  const groups = new Map([['Rust', new Set()], ['Interface', new Set()]])
  let rows
  for (const line of text(join(root, 'THIRD_PARTY.md')).split('\n')) {
    if (line.startsWith('### ')) rows = groups.get(line.slice(4))
    if (line.startsWith('**Only for building')) rows = undefined
    const m = /^\| \[([^\]]+)\]\(.+\) ([^ ]+) \| (.+) \|$/.exec(line)
    if (m && rows) rows.add(m.slice(1).join(' '))
  }
  return groups
}

// Exact shared attributions reviewed in packaging/licences.mjs. Fail closed on new versions.
const fallback = new Map([
  ['alloc-stdlib 0.3.0 BSD-3-Clause', 'alloc-stdlib'],
  ['ts-rs 12.0.1 MIT', 'ts-rs'],
  ['ts-rs-macros 12.0.1 MIT', 'ts-rs'],
  ['adobe-cmap-parser 0.4.1 MIT', 'pdf-parsers'],
  ['pdf-extract 0.12.1 MIT', 'pdf-parsers'],
  ['type1-encoding-parser 0.1.1 MIT', 'pdf-parsers'],
  ['selectors 0.41.0 MPL-2.0', 'MPL-2.0'],
])

// Folders in a package with the licence of what it brings along, and credits that only its source files have.
export const nested = new Map([
  ['zstd-sys', ['zstd']],
  ['transcribe-cpp-sys', ['ggml', 'src/third_party/miniz', 'src/third_party/silero_vad']],
])
export const credits = new Map([['temml', 'temml'], ['@xterm/xterm', 'xterm'], ['transcribe-cpp-sys', 'transcribe-cpp']])

// The locked archives omit the workspace LICENSE.md. The original manifest
// of each package matches the Git blob at its .cargo_vcs_info.json revision.
// All five upstream files are byte-identical and offer MIT for these packages.
const objc2 = new Map([
  ['block2 0.6.2 MIT', 'b4167b582b2f75f9a1be75495c41b765344fd03c'],
  ['dispatch2 0.3.1 Zlib OR Apache-2.0 OR MIT', '8852b424193ca41602281b3d7540d7c8ed51e49a'],
  ['objc2 0.6.5 MIT', 'd7d2fa23ceaa5e6096c923b081040e5d81b3b9df'],
  ['objc2-app-kit 0.3.2 Zlib OR Apache-2.0 OR MIT', '7b1abfd750a2cacaea71d6a56ecfb83cb7de560b'],
  ['objc2-core-foundation 0.3.2 Zlib OR Apache-2.0 OR MIT', '7b1abfd750a2cacaea71d6a56ecfb83cb7de560b'],
  ['objc2-core-graphics 0.3.2 Zlib OR Apache-2.0 OR MIT', '7b1abfd750a2cacaea71d6a56ecfb83cb7de560b'],
  ['objc2-encode 4.1.0 MIT', '8d214f5477365ffcbcbb7de058c86ed9a518efb7'],
  ['objc2-exception-helper 0.1.1 Zlib OR Apache-2.0 OR MIT', '8d214f5477365ffcbcbb7de058c86ed9a518efb7'],
  ['objc2-foundation 0.3.2 MIT', '7b1abfd750a2cacaea71d6a56ecfb83cb7de560b'],
  ['objc2-io-surface 0.3.2 Zlib OR Apache-2.0 OR MIT', '7b1abfd750a2cacaea71d6a56ecfb83cb7de560b'],
  ['objc2-quartz-core 0.3.2 Zlib OR Apache-2.0 OR MIT', '7b1abfd750a2cacaea71d6a56ecfb83cb7de560b'],
  ['objc2-uniform-type-identifiers 0.3.2 Zlib OR Apache-2.0 OR MIT', '7b1abfd750a2cacaea71d6a56ecfb83cb7de560b'],
  ['objc2-user-notifications 0.3.2 Zlib OR Apache-2.0 OR MIT', '7b1abfd750a2cacaea71d6a56ecfb83cb7de560b'],
  ['objc2-web-kit 0.3.2 Zlib OR Apache-2.0 OR MIT', '7b1abfd750a2cacaea71d6a56ecfb83cb7de560b'],
])

function objc2Texts(root, label) {
  function checked(name, sha) {
    const file = join(root, 'packaging/attribution', name)
    const stat = lstatSync(file, { throwIfNoEntry: false })
    if (!stat?.isFile()) throw Error('Missing licence text for ' + label)
    const contents = readFileSync(file, 'utf8').replace(/\r\n/g, '\n')
    if (createHash('sha256').update(contents).digest('hex') !== sha)
      throw Error('Changed objc2 attribution for ' + label)
    return contents.trimEnd()
  }
  return [
    'objc2 workspace licence and Apple SDK note',
    checked('objc2.txt', '7f976f7e9cb2d87df7230606feb932c3f21ac0e664045a775b600046ff850c54'),
    'MIT terms referenced by that licence (https://opensource.org/license/MIT)',
    checked('objc2-mit.txt', 'f9c4c77baa3828004ee54b8a4f2db2e88ed44a6237a493965bf551fac0fcb62d'),
  ]
}

function collect(graph, add) {
  const packages = new Map(graph.packages.map(p => [p.id, p]))
  const nodes = new Map(graph.resolve.nodes.map(n => [n.id, n]))
  const local = new Set(graph.workspace_members)
  const todo = ['engine','savrion','dictation'].map(name => graph.workspace_members.find(id => packages.get(id)?.name === name))
  const seen = new Set(), found = new Set()
  while (todo.length) {
    const id = todo.pop()
    if (seen.has(id)) continue
    seen.add(id)
    const p = packages.get(id), node = nodes.get(id)
    if (!p || !node) throw Error('Incomplete dependency metadata.')
    for (const dep of node.deps)
      if (dep.dep_kinds.some(k => k.kind === null)) todo.push(dep.pkg)
    if (local.has(id)) continue
    if (p.source !== 'registry+https://github.com/rust-lang/crates.io-index')
      throw Error('Unreviewed Rust dependency source.')
    found.add(p.name)
    add('Rust', p, dirname(p.manifest_path))
  }
  if (!found.has('objc2-web-kit') || found.has('webkit2gtk') || found.has('webview2-com'))
    throw Error('Expected a Mac dependency graph.')
  if (!found.has('transcribe-cpp-sys')) throw Error('Expected the recogniser in the dependency graph.')
}

export function macNotices(root, architectures, readGraph = metadata) {
  const groups = inventory(root), entries = new Map(), missing = []
  function add(kind, {name, version, license}, folder) {
    const label = [name, version, license].join(' ')
    if (!groups.get(kind).has(label)) throw Error('Unreviewed dependency: ' + label)
    const link = kind === 'Rust' ? 'https://crates.io/crates/' + name + '/' + version
      : 'https://www.npmjs.com/package/' + name + '/v/' + version
    entries.set(link, {kind, label, name, folder})
  }
  if (!architectures.length) throw Error('Missing Mac architecture.')
  for (const arch of architectures) {
    if (!Object.hasOwn(targets, arch)) throw Error('Unknown Mac architecture.')
    collect(readGraph(targets[arch], root), add)
  }
  const lock = JSON.parse(text(join(root, 'ui/package-lock.json')))
  const ui = new Set()
  for (const [location, p] of Object.entries(lock.packages)) {
    if (!location) continue
    const name = location.split('node_modules/').at(-1)
    // The fonts and PDF.js are only needed to build, but they end up in the app. The same as in ../licences.mjs.
    if (p.dev && !name.startsWith('@fontsource') && name !== 'pdfjs-dist') continue
    if (!/^node_modules\/(?:@[\w.-]+\/)?[\w-][\w.-]*$/.test(location))
      throw Error('Review nested UI package before bundling.')
    const folder = join(root, 'ui', location)
    const actual = JSON.parse(text(join(folder, 'package.json')))
    if (actual.name !== name || actual.version !== p.version) throw Error('Wrong UI package: ' + name)
    add('Interface', { ...p, name }, folder)
    ui.add(name)
  }
  if (!ui.size || ui.size !== groups.get('Interface').size) throw Error('Incomplete UI inventory.')
  const supplied = file => text(join(root, 'packaging/attribution', file + '.txt'))
  const sections = []
  let apple
  for (const url of [...entries.keys()].sort()) {
    const {kind, name, folder, label} = entries.get(url)
    const docs = dir => readdirSync(dir, {withFileTypes: true})
      // Those two parts of PDF.js stay out of the app, see ui/pdfframe.ts.
      .filter(f => f.isFile() && !(name === 'pdfjs-dist' && /QUICKJS|LIBERATION/.test(f.name)) && /^(?:unlicen[cs]e|licen[cs]e|copying|copyright|notice)(?:$|[-_.])/i.test(f.name))
      .map(f => f.name).sort().map(file => text(join(dir, file)))
    const files = docs(folder)
    for (const inside of (kind === 'Rust' ? nested.get(name) : name === 'pdfjs-dist' && ['cmaps', 'iccs', 'standard_fonts', 'wasm']) || []) {
      const more = docs(join(folder, inside))
      if (!more.length) missing.push(label + ' (' + inside + ')')
      files.push(...more)
    }
    if (!files.length && kind === 'Rust' && fallback.has(label)) files.push(supplied(fallback.get(label)))
    if (!files.length && kind === 'Rust' && objc2.has(label)) {
      apple ??= objc2Texts(root, label)
      files.push('MIT terms and Apple SDK note below. https://github.com/madsmtm/objc2/blob/' + objc2.get(label) + '/LICENSE.md')
    }
    if (!files.length) missing.push(label)
    if (credits.has(name)) files.push(supplied(credits.get(name)))
    sections.push(label, 'Source: ' + url, ...files)
  }
  if (apple) sections.push(...apple)
  if (missing.length) throw Error('Missing licence texts: ' + missing.join(', '))
  return sections.join('\n\n') + '\n'
}
