import assert from 'node:assert/strict'
import test from 'node:test'
import { buildPrivacy } from './build-privacy.mjs'

// In-memory fragments only. No local profile, files or build tools.
const home = 'Z:\\People\\Zoë', root = home + '\\Projects\\Example', target = 'W:\\Custom Output'
const privacy = buildPrivacy(home, root, target)
test('Rust gets native and slash paths with the more specific path last', () => {
  const flag = (path, to) => '--remap-path-prefix=' + path + '=' + to
  for (const [path, to] of [[home, '~'], [root, '/workspace'], [target, '/build']]) {
    assert(privacy.flags.includes(flag(path, to)))
    assert(privacy.flags.includes(flag(path.replaceAll('\\', '/'), to)))
  }
  assert(privacy.flags.indexOf(flag(home, '~')) < privacy.flags.indexOf(flag(root, '/workspace')))
})
test('reject local paths regardless of case, slash style, escaping or alignment without logging the path', () => {
  for (const path of [home, root, target, 'w:/custom output', 'Z:/PEOPLE\\ZOË', home.replaceAll('\\', '\\\\')]) {
    for (const encoding of ['utf8', 'utf16le']) {
      for (const length of [0, 1, 65533]) {
        const bytes = Buffer.concat([Buffer.alloc(length, 255), Buffer.from(path + '\\lib.rs', encoding)])
        assert.equal(privacy.problem(bytes), 'contains a local build path')
      }
    }
  }
})
test('check a separate workspace, prebuilt source directory and remapped paths', () => {
  const separate = buildPrivacy(home, 'D:\\Source', target, 'X:\\Prebuilt')
  for (const path of ['d:/source/code', 'x:\\prebuilt\\debug.pdb'])
    assert.equal(separate.problem(Buffer.from(path)), 'contains a local build path')
  assert.equal(separate.problem(Buffer.from('~/lib.rs /workspace/main.rs /build/deps/')), null)
})
