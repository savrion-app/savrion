// Before and after in turns: node firstword-turns.mjs <before folder> <after folder> <out prefix> cold|claude [rounds] [each]
import { spawnSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
let failed = 0
const [, , a, b, out, way, rounds = '4', each = '6'] = process.argv, all = { before: a, after: b }, raw = (n) => `${out}-${way}-${n}.raw.json`
for (let i = 0; i < +rounds; i++) for (const n of i % 2 ? ['after', 'before'] : ['before', 'after']) { console.log('---', i + 1, n); spawnSync(process.execPath, [join(import.meta.dirname, 'firstword-measure.mjs'), all[n], raw(n), way, each], { stdio: 'inherit', windowsHide: true }).status && failed++ }
const med = (l) => [...l].sort((x, y) => x - y)[l.length >> 1], res = { way, at: new Date().toISOString(), before: a, after: b }
for (const n of ['before', 'after']) { const rows = JSON.parse(readFileSync(raw(n), 'utf8')), r = rows.filter((x) => !x.first), of = (k, l = r) => { const v = l.map((x) => x[k]).filter((x) => x !== null); return v.length ? { median: med(v), min: Math.min(...v), max: Math.max(...v), n: v.length } : null }
  res[n + '_ms'] = { enter_to_first_word: of('total'), enter_to_agent_process: of('agent_begun'), enter_to_agent_has_it: of('agent_has_it'), first_task_in_the_folder: of('total', rows.filter((x) => x.first)) } }
writeFileSync(`${out}-${way}.json`, JSON.stringify(res, null, 1)); console.log(JSON.stringify(res, null, 1))
if (failed) { console.log(failed + ' of the runs failed'); process.exit(1) }
