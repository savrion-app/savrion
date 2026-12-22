import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { tmpdir } from 'node:os'
import { macNotices } from './licences.mjs'

// Inert fixture. No binary, Cargo, host package cache or network.
function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'mac-notice-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  function put(file, value) {
    const path = join(root, file)
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, typeof value === 'string' ? value : JSON.stringify(value))
  }
  const rust = ['objc2-web-kit', 'shared', 'intel-only', 'objc2', 'webkit2gtk', 'alloc-stdlib', 'transcribe-cpp-sys']
  const rows = rust.map(n => [n, '1.0.0', 'MIT'])
  rows[3][1] = '0.6.5'
  rows[5] = ['alloc-stdlib', '0.3.0', 'BSD-3-Clause']
  const ui = [['react', '2.0.0', 'MIT'], ['@fontsource-variable/geist', '3.0.0', 'OFL-1.1'], ['pdfjs-dist', '6.0.0', 'Apache-2.0']]
  function section(title, rows) {
    return ['### ' + title, '**In the Windows app: ' + rows.length + '**',
      ...rows.map(([n,v,l]) => '| [' + n + '](example) ' + v + ' | ' + l + ' |')].join('\n')
  }
  put('THIRD_PARTY.md', section('Rust', rows) + '\n### Ignored\n' + section('Interface', ui))
  const packages = {}
  for (const [name, version, license] of ui) {
    const location = 'node_modules/' + name
    packages[location] = { version, license, dev: name !== 'react' }
    put('ui/' + location + '/package.json', { name, version })
    put('ui/' + location + '/LICENSE', 'fixture ' + name)
  }
  // A tool that is only needed to build stays out.
  packages['node_modules/vite'] = { version: '1.0.0', license: 'MIT', dev: true }
  for (const file of ['cmaps/LICENSE', 'iccs/LICENSE', 'standard_fonts/LICENSE_FOXIT', 'standard_fonts/LICENSE_LIBERATION', 'wasm/LICENSE_QCMS', 'wasm/LICENSE_QUICKJS'])
    put('ui/node_modules/pdfjs-dist/' + file, 'fixture pdf ' + file)
  put('ui/package-lock.json', { packages })
  const ids = ['engine', 'savrion', 'dictation']
  const calls = []
  const edge = (pkg, kind = null) => ({ pkg, dep_kinds: [{ kind }] })
  function graph(target) {
    calls.push(target)
    const packages = [...ids.map(id => ({ id, name: id })), ...rows.map(([name, version, license]) =>
      ({ id: name, name, version, license, source: 'registry+https://github.com/rust-lang/crates.io-index',
        manifest_path: join(root, name, 'Cargo.toml') }))]
    const nodes = packages.map(({id}) => ({ id, deps: [] }))
    nodes[0].deps.push(edge('shared'), edge('test-only', 'dev'), edge('build-only', 'build'))
    nodes[1].deps.push(edge('objc2-web-kit'))
    nodes[2].deps.push(edge('transcribe-cpp-sys'))
    if (target === 'x86_64-apple-darwin') nodes[3].deps.push(edge('intel-only'))
    return { packages, workspace_members: ids, resolve: { nodes } }
  }
  for (const n of rust) put(n + '/Cargo.toml', '[package]')
  for (const n of rust.slice(0, 3)) put(n + '/LICENSE', 'fixture ' + n)
  for (const inside of ['', 'ggml/', 'src/third_party/miniz/', 'src/third_party/silero_vad/'])
    put('transcribe-cpp-sys/' + inside + 'LICENSE', 'fixture speech ' + inside)
  put('packaging/attribution/transcribe-cpp.txt', 'fixture speech credits')
  return { root, put, graph, calls, edge }
}

test('union uses the exact Darwin targets, shared dependencies once and embedded fonts', t => {
  const f = fixture(t)
  const arm = macNotices(f.root, ['arm64'], f.graph)
  assert.deepEqual(f.calls, ['aarch64-apple-darwin'])
  assert.doesNotMatch(arm, /intel-only|test-only|build-only/)
  const all = macNotices(f.root, ['arm64','x86_64'], f.graph)
  assert.equal(f.calls.at(-1), 'x86_64-apple-darwin')
  assert.match(all, /intel-only 1\.0\.0 MIT/)
  assert.equal(all.split('fixture shared').length, 2)
  assert.match(all, /fixture @fontsource-variable\/geist/)
  for (const part of ['cmaps/LICENSE', 'iccs/LICENSE', 'standard_fonts/LICENSE_FOXIT', 'wasm/LICENSE_QCMS']) assert.ok(all.includes('fixture pdf ' + part), part)
  assert.doesNotMatch(all, /LIBERATION|QUICKJS|vite/)
  assert.match(all, /https:\/\/crates.io\/crates\/objc2-web-kit\/1\.0\.0/)
  assert.match(all, /https:\/\/www.npmjs.com\/package\/react\/v\/2\.0\.0/)
})

test('the recogniser comes with the licences of what it brings along, and can\'t be left out', t => {
  const f = fixture(t), text = macNotices(f.root, ['arm64'], f.graph)
  for (const part of ['ggml/', 'src/third_party/miniz/', 'src/third_party/silero_vad/', 'credits'])
    assert.ok(text.includes('fixture speech ' + part), part)
  const g = f.graph('arm')
  g.resolve.nodes[2].deps = []
  assert.throws(() => macNotices(f.root, ['arm64'], () => g), /recogniser/)
  rmSync(join(f.root, 'transcribe-cpp-sys/ggml'), { recursive: true })
  assert.throws(() => macNotices(f.root, ['arm64'], f.graph))
})

test('missing objc2 attribution blocks the package even when the Rust source says copying.rs', t => {
  const f = fixture(t)
  f.put('objc2/src/copying.rs', 'fixture code')
  const g = f.graph('arm')
  g.resolve.nodes[1].deps.push(f.edge('objc2'))
  assert.throws(() => macNotices(f.root, ['arm64'], () => g), /Missing.*objc2 0.6.5 MIT/)
})

test('fallback text applies to the exact reviewed release only', t => {
  const f = fixture(t), g = f.graph('arm')
  f.put('packaging/attribution/alloc-stdlib.txt', 'fixture fallback')
  g.resolve.nodes[1].deps.push(f.edge('alloc-stdlib'))
  assert.match(macNotices(f.root, ['arm64'], () => g), /fixture fallback/)
  const p = g.packages.find(p => p.name === 'alloc-stdlib')
  p.version = '0.3.1'
  assert.throws(() => macNotices(f.root, ['arm64'], () => g), /Unreviewed/)
})

test('wrong graph, missing dependency, changed licence and changed UI stop generation', t => {
  const f = fixture(t), run = g => macNotices(f.root, ['arm64'], () => g)
  for (const name of ['webkit2gtk','absent']) {
    const g = f.graph('arm')
    g.resolve.nodes[1].deps.push(f.edge(name))
    assert.throws(() => run(g), /metadata|dependency/)
  }
  const g = f.graph('arm')
  g.packages[3].license = 'ISC'
  assert.throws(() => run(g), /Unreviewed/)
  f.put('ui/node_modules/react/package.json', { name: 'react', version: '2.0.1' })
  assert.throws(() => run(f.graph('arm')), /Wrong UI/)
})

test('verified objc2 terms accompany the matching release and altered text is rejected', t => {
  const f = fixture(t), g = f.graph('arm')
  g.resolve.nodes[1].deps.push(f.edge('objc2'))
  const run = () => macNotices(f.root, ['arm64'], () => g)
  for (const file of ['objc2.txt','objc2-mit.txt']) {
    const original = readFileSync(join(import.meta.dirname, '../attribution', file), 'utf8')
    f.put('packaging/attribution/' + file, original.replace(/\r?\n/g, '\r\n'))
  }
  const output = run()
  assert.match(output, /objc2 0\.6\.5 MIT/)
  assert.match(output, /d7d2fa23ceaa5e6096c923b081040e5d81b3b9df\/LICENSE\.md/)
  assert.ok(output.includes('## Apple SDKs') && output.includes('Permission is hereby granted'))
  for (const file of ['objc2.txt','objc2-mit.txt']) {
    const original = readFileSync(join(import.meta.dirname, '../attribution', file), 'utf8')
    f.put('packaging/attribution/' + file, original + 'changed')
    assert.throws(run, /Changed objc2 attribution/)
    f.put('packaging/attribution/' + file, original)
  }
})
