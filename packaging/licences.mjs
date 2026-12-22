// Lists every package that Savrion uses, with its licence. Fails on a licence that doesn't fit Apache-2.0.
// node packaging/licences.mjs                  writes the list in THIRD_PARTY.md, below the line. What is above it is written by hand.
// node packaging/licences.mjs --check          fails when the list isn't up to date
// node packaging/licences.mjs --texts <file>   writes the full licence texts of what is in the Windows app. They go in the installer.
import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { credits, nested } from './mac/licences.mjs'

const root = join(import.meta.dirname, '..')
// MPL-2.0 §3.2 requires directions to the source even for unchanged code. See allTexts below.
const fine = new Set('0BSD Apache-2.0 BSD-1-Clause BSD-2-Clause BSD-3-Clause BSL-1.0 CC0-1.0 CDLA-Permissive-2.0 ISC MIT MIT-0 MPL-2.0 Unicode-3.0 Unicode-DFS-2016 Unlicense Zlib'.split(' '))
const fonts = new Set(['OFL-1.1'])
const exceptions = new Set(['LLVM-exception'])

/// Reads "(MIT OR Apache-2.0) AND Unicode-3.0". Anything it doesn't know is not fine.
export function fits(text, ok = fine) {
  const words = (text ?? '').replace(/\//g, ' OR ').match(/[()]|[^\s()]+/g) ?? []
  const one = () => {
    if (words[0] === '(') { words.shift(); const r = any(); return words.shift() === ')' && r }
    const name = words.shift(); let r = ok.has(name)
    if (words[0] === 'WITH') { words.shift(); r = exceptions.has(words.shift()) && r }
    return r
  }
  const all = () => { let r = one(); while (words[0] === 'AND') { words.shift(); r = one() && r } return r }
  const any = () => { let r = all(); while (words[0] === 'OR') { words.shift(); r = all() || r } return r }
  return words.length > 0 && any() && !words.length
}

const places = ['Windows app', 'Mac and Linux app', 'building and testing']

function rust() {
  const read = (...more) => {
    const r = spawnSync('cargo', ['metadata', '--format-version', '1', '--locked', '--features', 'dictation/speech', ...more], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28, windowsHide: true })
    if (r.status !== 0) throw new Error(`cargo metadata failed:\n${r.stderr}`)
    return JSON.parse(r.stdout)
  }
  const used = new Map()
  // A package that is both a dev-dependency and a dependency for another system stays in the filtered list, with that
  // system's cfg. Check the cfg against the target, so only what is built into the app counts.
  const holds = (target) => {
    const r = spawnSync('rustc', ['--print', 'cfg', '--target', target], { cwd: root, encoding: 'utf8', windowsHide: true })
    if (r.status !== 0) throw new Error(`rustc --print cfg failed:\n${r.stderr}`)
    const set = new Set(r.stdout.split(/\r?\n/).filter(Boolean))
    const test = (e) => {
      e = e.trim()
      const call = /^(all|any|not)\((.*)\)$/s.exec(e)
      if (!call) return set.has(e.replace(/\s*=\s*/, '='))
      const parts = [], text = call[2]
      let depth = 0, from = 0
      for (let i = 0; i < text.length; i++) {
        if (text[i] === '(') depth++
        else if (text[i] === ')') depth--
        else if (text[i] === ',' && depth === 0) { parts.push(text.slice(from, i)); from = i + 1 }
      }
      if (text.slice(from).trim()) parts.push(text.slice(from))
      if (call[1] === 'not') return !test(parts[0])
      return call[1] === 'all' ? parts.every(test) : parts.some(test)
    }
    return (spec) => spec === null || (/^cfg\((.*)\)$/s.test(spec) ? test(/^cfg\((.*)\)$/s.exec(spec)[1]) : spec === target)
  }
  const walk = (target, place) => {
    const m = read('--filter-platform', target), nodes = new Map(m.resolve.nodes.map((n) => [n.id, n])), on = holds(target)
    const seen = new Set(), next = m.workspace_members.slice()
    while (next.length) {
      const id = next.pop()
      if (seen.has(id)) continue
      seen.add(id)
      next.push(...nodes.get(id).deps.filter((d) => d.dep_kinds.some((k) => k.kind === null && on(k.target))).map((d) => d.pkg))
    }
    for (const id of seen) used.set(id, Math.min(place, used.get(id) ?? 2))
  }
  walk('x86_64-pc-windows-msvc', 0)
  walk('aarch64-apple-darwin', 1)
  walk('x86_64-unknown-linux-gnu', 1)
  const all = read()
  if (![...used].some(([id, place]) => place === 0 && id.includes('transcribe-cpp-sys'))) throw new Error('The recogniser of the program for speech is not in the list.')
  if (!all.packages.some((p) => p.name === 'tauri')) console.warn('Note: the window (apps/desktop) is not in the workspace, so its packages are missing.')
  return all.packages.filter((p) => p.source).map((p) => ({ name: p.name, version: p.version, licence: p.license, place: used.get(p.id) ?? 2, link: p.repository ?? `https://crates.io/crates/${p.name}`, dir: dirname(p.manifest_path) }))
}

function npm() {
  const { packages } = JSON.parse(readFileSync(join(root, 'ui/package-lock.json'), 'utf8'))
  return Object.entries(packages).filter(([k]) => k).map(([k, p]) => {
    const name = k.slice(k.lastIndexOf('node_modules/') + 13), font = name.startsWith('@fontsource')
    // The fonts and PDF.js are only needed to build, but they end up in the app.
    return { name, version: p.version, licence: p.license, place: p.dev && !font && name !== 'pdfjs-dist' ? 2 : 0, link: `https://www.npmjs.com/package/${name}`, dir: join(root, 'ui', k), font }
  })
}

const sort = (l) => l.sort((a, b) => a.place - b.place || (a.name < b.name ? -1 : a.name > b.name ? 1 : a.version < b.version ? -1 : 1))
const packages = [['Rust', sort(rust())], ['Interface', sort(npm())]]

const wrong = packages.flatMap(([, l]) => l).filter((p) => !fits(p.licence, p.font ? fonts : fine))
if (wrong.length) {
  console.error(`These licences don't fit Apache-2.0, or nobody looked at them yet:\n${wrong.map((p) => `  ${p.name} ${p.version}: ${p.licence ?? 'no licence given'}`).join('\n')}`)
  process.exit(1)
}

// Some crates omit the workspace licence. Match the exact release and licence so an upgrade gets reviewed.
const attribution = new Map([
  // Upstream LICENSE files, at the commit in each crate's .cargo_vcs_info.json.
  // dropbox/rust-alloc-no-stdlib 0a81fd6928ea3b33c8cd484aa4575d50ffb98012
  ['alloc-stdlib 0.3.0 BSD-3-Clause', 'alloc-stdlib'],
  // Aleph-Alpha/ts-rs 7182ad8289596097235406b715fa04506443b4ad
  ['ts-rs 12.0.1 MIT', 'ts-rs'],
  ['ts-rs-macros 12.0.1 MIT', 'ts-rs'],
  // wravery/webview2-rs edc2caf886175ccaebe86078c9cfe1ae2a187328, macros dffa41a8a46d3f5565eefbff2de57d38d399f158
  ['webview2-com 0.39.1 MIT', 'webview2-rs'],
  ['webview2-com-sys 0.39.1 MIT', 'webview2-rs'],
  ['webview2-com-macros 0.8.1 MIT', 'webview2-rs'],
  // The three manifests name Jeff Muizelaar and MIT. Their repositories omit the text, so use standard MIT.
  ['adobe-cmap-parser 0.4.1 MIT', 'pdf-parsers'],
  ['pdf-extract 0.12.1 MIT', 'pdf-parsers'],
  ['type1-encoding-parser 0.1.1 MIT', 'pdf-parsers'],
  // selectors has MPL headers. The full standard text comes from cssparser 0.38.0.
  ['selectors 0.41.0 MPL-2.0', 'MPL-2.0'],
])

const texts = process.argv.indexOf('--texts')
if (texts > 0) writeFileSync(process.argv[texts + 1], allTexts())
else {
  const file = join(root, 'THIRD_PARTY.md'), mark = '<!-- Made by packaging/licences.mjs. Change nothing below this line. -->'
  const list = packages.map(([title, l]) => `### ${title}\n\n` + places.map((where, place) => {
    const rows = l.filter((p) => p.place === place)
    return rows.length ? `**In the ${where}: ${rows.length}**\n\n| Package | Licence |\n| --- | --- |\n${rows.map((p) => `| [${p.name}](${p.link}) ${p.version} | ${p.licence} |`).join('\n')}\n` : ''
  }).filter(Boolean).join('\n').replace('In the building', 'Only for building')).join('\n')
  const old = readFileSync(file, 'utf8').replace(/\r\n/g, '\n'), at = old.indexOf(mark)
  if (at < 0) throw new Error(`THIRD_PARTY.md misses its line: ${mark}`)
  const now = `${old.slice(0, at)}${mark}\n\n${list}`
  if (process.argv.includes('--check')) {
    allTexts()
    if (now !== old) { console.error('THIRD_PARTY.md is out of date. Run: node packaging/licences.mjs'); process.exit(1) }
  } else writeFileSync(file, now)
  console.log(`${packages.map(([t, l]) => `${t}: ${l.length}`).join(', ')} packages. All licences fit.`)
}

/// Most licences ask that their text goes along with the program. The same text is written once.
function allTexts() {
  const found = new Map(), without = [], sources = []
  const look = (dir, inside = '') => existsSync(dir) ? readdirSync(dir, { withFileTypes: true }).filter((f) => f.isFile() && /^(licen[cs]e|copying|copyright|notice|unlicen[cs]e)/i.test(f.name)).map((f) => [inside + f.name, readFileSync(join(dir, f.name), 'utf8').replace(/\r\n/g, '\n').trim()]) : []
  for (const [kind, list] of packages) for (const p of list) {
    if (p.place !== 0) continue
    const files = look(p.dir)
    if (p.name === 'pdfjs-dist') for (const part of ['cmaps', 'iccs', 'standard_fonts', 'wasm']) files.push(...look(join(p.dir, part), part + '/').filter(([name]) => !/QUICKJS|LIBERATION/.test(name)))
    for (const inside of nested.get(p.name) ?? []) {
      const more = look(join(p.dir, inside), inside + '/')
      if (!more.length) without.push(`${p.name} ${p.version}: ${inside}`)
      files.push(...more)
    }
    const supplied = (file) => readFileSync(join(import.meta.dirname, 'attribution', file + '.txt'), 'utf8').replace(/\r\n/g, '\n').trim()
    const name = `${p.name} ${p.version} ${p.licence}`
    const needsText = !files.some(([, text]) => text)
    if (needsText) {
      const file = attribution.get(name)
      if (!file) { without.push(name); continue }
      const text = supplied(file)
      if (!text) { without.push(name); continue }
      files.push([file, text])
    }
    if (needsText || /\bMPL-2\.0\b/.test(p.licence)) {
      const source = kind === 'Rust' ? `https://crates.io/crates/${p.name}/${p.version}` : `${p.link}/v/${p.version}`
      sources.push(`${name}  ${source}`)
    }
    // The source files credit earlier work that the top-level MIT licences don't mention.
    if (credits.has(p.name)) files.push([credits.get(p.name), supplied(credits.get(p.name))])
    for (const [, text] of files) {
      if (!text) continue
      const key = text.replace(/\s+/g, ' ')
      if (!found.has(key)) found.set(key, { text, names: new Set() })
      found.get(key).names.add(`${p.name} ${p.version}`)
    }
  }
  if (without.length) throw new Error(`Missing licence texts for the Windows app:\n${without.join('\n')}`)
  const line = '='.repeat(80)
  return 'Savrion is made with the work of others. These are their licences. Savrion itself is in LICENSE.txt.\n\n'
    + readFileSync(join(import.meta.dirname, 'notices.txt'), 'utf8').replace(/\r\n/g, '\n')
    + (sources.length ? `${line}\nWhere to get the source for MPL-2.0 packages and packages with separate notices\n${line}\n\n${sources.join('\n')}\n\n` : '')
    + [...found.values()].map((f) => `${line}\n${[...f.names].join(', ')}\n${line}\n\n${f.text}\n`).join('\n')
}
