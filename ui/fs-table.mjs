import { readFileSync } from 'node:fs'
import { gzipSync } from 'node:zlib'
import { SourceMapConsumer } from 'source-map-js'
const [file, n, only] = process.argv.slice(2), code = readFileSync(file + '.js', 'utf8'), gz = (s) => gzipSync(s).length, G = gz(code)
const c = new SourceMapConsumer(JSON.parse(readFileSync(file + '.js.map', 'utf8'))), lines = code.split('\n'), starts = []; let o = 0; for (const l of lines) { starts.push(o); o += l.length + 1 }
const marks = []; c.eachMapping((m) => marks.push([starts[m.generatedLine - 1] + m.generatedColumn, m.source, m.originalLine]))
marks.sort((a, b) => a[0] - b[0])
const key = (m) => { const s = (m[1] ?? '-').replace(/^.*\/(node_modules|src)\//, '$1/'); return only ? (s.endsWith(only) ? m[2] : null) : s }
const owner = new Array(code.length).fill('-'); for (let i = 0; i < marks.length; i++) owner.fill(key(marks[i]), marks[i][0], marks[i + 1]?.[0] ?? code.length)
const size = new Map(); for (const k of owner) size.set(k, (size.get(k) ?? 0) + 1)
const without = (k) => { let s = '', from = 0; for (let i = 0; i <= code.length; i++) if (i === code.length || owner[i] === k) { if (from < i) s += code.slice(from, i); from = i + 1 } return s }
console.log('all', code.length, G); const t = [...size].filter(([k, v]) => k !== null && v > 60).map(([k, v]) => [k, v, G - gz(without(k))]).sort((a, b) => b[2] - a[2])
for (const [k, v, s] of t.slice(0, +n)) console.log(String(s).padStart(6), String(v).padStart(7), k)
