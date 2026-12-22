import test from 'node:test'
import assert from 'node:assert/strict'
import { lineDiff, roomOf } from '../src/linediff.ts'

/// Does what the diff says, and checks every place and every line in it.
function apply(was, diff) {
  const a = was.split('\n'), out = []; let at = 0
  for (const l of diff ? diff.split('\n') : []) {
    const m = /^@@ -(\d+),(\d+) \+(\d+),(\d+) @@$/.exec(l)
    if (m) { while (at < +m[1] - 1) out.push(a[at++]); assert.equal(out.length, +m[3] - 1, 'where it begins'); continue }
    if (l[0] !== '+') assert.equal(a[at++], l.slice(1))
    if (l[0] !== '-') out.push(l.slice(1))
  }
  return [...out, ...a.slice(at)].join('\n')
}

test('two versions of a file: what the comparison says makes the one from the other', () => {
  assert.equal(lineDiff('a\nb', 'a\nb'), '')
  assert.equal(lineDiff('a\nb\nc\nd\ne\nf', 'a\nb\nX\nd\ne\nf'), '@@ -1,6 +1,6 @@\n a\n b\n-c\n+X\n d\n e\n f')
  // Far apart: two parts. The fewest lines, also when one is there twice.
  const long = Array.from({ length: 40 }, (_, i) => `line ${i}`), two = long.with(3, 'x').with(30, 'y')
  assert.equal(lineDiff(long.join('\n'), two.join('\n')).match(/^@@/gm).length, 2)
  assert.equal(lineDiff('{\n}\n{\n}', '{\n}\n{\n}\n{\n}').match(/^[+-]/gm).length, 2)
  let seed = 7; const r = (n) => (seed = (seed * 48271) % 2147483647) % n, some = () => Array.from({ length: r(14) }, () => 'abc'[r(3)]).join('\n')
  for (let i = 0; i < 3000; i++) { const a = some(), b = some(); assert.equal(apply(a, lineDiff(a, b)), b, JSON.stringify([a, b])) }
  // Too different to compare line by line: all of it, and still right.
  const a = Array.from({ length: 300 }, (_, i) => `a${i}`).join('\n'), b = Array.from({ length: 300 }, (_, i) => `b${i}`).join('\n')
  assert.equal(apply(a, lineDiff(a, b, 20)), b)
})

test('the Tab key makes room as the file does', () => {
  assert.equal(roomOf('a\n\tb\n\t\tc'), '\t')
  assert.equal(roomOf('a:\n    b\n    c\n        d\ne'), '    ')
  assert.equal(roomOf('{\n  "a": {\n    "b": 1\n  }\n}'), '  ')
  assert.equal(roomOf(''), '  ')
})
