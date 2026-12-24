import { readFileSync, writeFileSync } from 'node:fs'
import { gzipSync } from 'node:zlib'
import { minifySync } from 'rolldown/utils'
const b = JSON.parse(readFileSync(process.argv[2])), gz = (s) => gzipSync(s).length
const ms = b.modules.filter((m) => m.code).map((m) => ({ id: m.id, raw: m.code, min: minifySync('a.js', m.code, { module: false, mangle: { toplevel: true }, compress: { unused: false, treeshake: undefined } }).code }))
const all = ms.map((m) => m.min).join('\n'), G = gz(all); console.log('together', all.length, G)
for (const x of ms.map((m) => ({ id: m.id, min: m.min.length, saves: G - gz(ms.filter((x) => x !== m).map((x) => x.min).join('\n')) })).sort((a, b) => b.saves - a.saves)) console.log(String(x.saves).padStart(6), String(x.min).padStart(7), x.id)
