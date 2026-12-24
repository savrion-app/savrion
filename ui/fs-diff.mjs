// What stands in the first script only because later parts use it.
import { readFileSync } from 'node:fs'
import { gzipSync } from 'node:zlib'
import { minifySync, parseSync } from 'rolldown/utils'
const [a, b] = process.argv.slice(2).map((f) => JSON.parse(readFileSync(f)).modules), gz = (s) => gzipSync(s).length
const min = (c) => { try { return minifySync('a.js', c, { module: false, mangle: { toplevel: true }, compress: false }).code } catch { return c } }
const tops = (m) => !m?.code ? [] : parseSync('a.js', m.code).program.body.map((n) => { const c = m.code.slice(n.start, n.end); return { name: c.replace(/^(async )?(function\*?|const|let|var|class) /, '').match(/^[\w$]+/)?.[0].replace(/\$\d+$/, '') ?? c.slice(0, 40), c } })
const A = a.flatMap((m) => tops(m).map((t) => ({ ...t, f: m.id, min: min(t.c) }))), all = A.map((x) => x.min).join('\n'), G = gz(all)
let extra = []
for (const m of a) { const o = b.find((x) => x.id === m.id), has = new Map(); for (const t of tops(o)) has.set(t.name, (has.get(t.name) ?? 0) + 1); for (const t of A.filter((x) => x.f === m.id)) { const n = has.get(t.name) ?? 0; if (n) has.set(t.name, n - 1); else { t.extra = true; extra.push(t) } } }
console.log('without all of it', G - gz(A.filter((x) => !x.extra).map((x) => x.min).join('\n')))
const by = new Map(); for (const t of extra) by.set(t.f, [...(by.get(t.f) ?? []), t])
for (const [f, l] of [...by].map(([f, l]) => [f, l, G - gz(A.filter((x) => !(x.extra && x.f === f)).map((x) => x.min).join('\n'))]).sort((x, y) => y[2] - x[2]).map(([f, l, s]) => [f + ' ' + s + (b.some((x) => x.id === f && x.code) ? '' : ' WHOLE FILE'), l])) console.log(f, '|', l.sort((x, y) => y.min.length - x.min.length).map((t) => t.name + ' ' + t.min.length).join(', ').slice(0, 420))
