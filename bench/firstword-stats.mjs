// Old against new from the raw rows of firstword-turns.mjs: node firstword-stats.mjs <prefix, such as out/firstword-ci>
// Pairs: the k-th task of a round against the k-th of the other version in that same round. The first task in a fresh folder is apart.
import { existsSync, readFileSync } from 'node:fs'
const p = process.argv[2], at = (l, q) => { const s = [...l].sort((a, b) => a - b), i = (s.length - 1) * q, f = Math.floor(i); return s[f] + ((s[f + 1] ?? s[f]) - s[f]) * (i - f) }, r = Math.round
const read = (way, n) => { const f = `${p}-${way}-${n}.raw.json`; if (!existsSync(f)) return null; let round = -1, k = 0; return JSON.parse(readFileSync(f, 'utf8')).map((x) => { if (x.first) { round++; k = 0 } return { ...x, key: round + ':' + k++ } }) }
let seed = 1; const rnd = () => (seed = seed * 16807 % 2147483647) / 2147483647
for (const way of ['cold', 'claude']) { const b = read(way, 'before'), a = read(way, 'after'); if (!b || !a) { console.log(way, 'no rows'); continue }
  for (const [name, first] of [['later tasks', false], ['first task in a fresh folder', true]]) for (const what of first ? ['total'] : ['total', 'agent_begun', 'agent_has_it']) {
    const of = (l) => new Map(l.filter((x) => x.first === first && x[what] !== null).map((x) => [x.key, x[what]])), B = of(b), A = of(a); if (!B.size || !A.size) continue
    const bs = [...B.values()], as = [...A.values()], d = [...B].filter(([k]) => A.has(k)).map(([k, v]) => v - A.get(k)), boot = Array.from({ length: 4000 }, () => at(d.map(() => d[Math.floor(rnd() * d.length)]), .5))
    const line = (l) => `median ${r(at(l, .5))} p95 ${r(at(l, .95))} middle half ${r(at(l, .25))}-${r(at(l, .75))} n ${l.length}`
    console.log(`${way} | ${name} | ${what}\n  old ${line(bs)}\n  new ${line(as)}\n  faster in ${d.filter((x) => x > 0).length} of ${d.length} pairs, median gain ${r(at(d, .5))} ms (95% between ${r(at(boot, .025))} and ${r(at(boot, .975))})`) } }
