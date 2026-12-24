// Per top-level statement of every file in the first script: what the whole loses (packed) without it. Rough.
import { readFileSync } from 'node:fs'
import { gzipSync } from 'node:zlib'
import { minifySync, parseSync } from 'rolldown/utils'
const b = JSON.parse(readFileSync(process.argv[2])), gz = (s) => gzipSync(s).length
const min = (c) => { try { return minifySync('a.js', c, { module: false, mangle: { toplevel: true }, compress: false }).code } catch { return c } }
const parts = []
for (const m of b.modules) { if (!m.code || !m.id.startsWith('ui/src')) continue
  const p = parseSync('a.js', m.code), src = Buffer.from(m.code, 'utf8'), s16 = m.code
  for (const n of p.program.body) { const c = s16.slice(n.start, n.end); parts.push({ f: m.id.slice(7), name: c.slice(0, 200).replace(/\s+/g, ' ').replace(/^(async )?(function\*?|const|let|var|class) /, '').slice(0, 46), min: min(c) }) } }
const all = parts.map((p) => p.min).join('\n'), G = gz(all); console.log('own code together', all.length, G)
const big = parts.filter((p) => p.min.length > 250); for (const p of big) p.saves = G - gz(parts.filter((x) => x !== p).map((x) => x.min).join('\n'))
for (const p of big.sort((a, b) => b.saves - a.saves).filter((p) => p.saves > 110)) console.log(String(p.saves).padStart(5), String(p.min.length).padStart(6), p.f.padEnd(20), p.name)
