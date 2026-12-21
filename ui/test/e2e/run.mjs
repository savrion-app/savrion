// All end-to-end flows against the real window and engine: `node test/e2e/run.mjs <folder with savrion.exe> [part of a name ...]`
import { flow } from './lib.mjs'

const words = process.argv.slice(3).map((w) => w.toLowerCase())
const all = []
for (const file of ['basics', 'asks', 'recovery', 'review', 'autos']) for (const f of (await import(`./${file}.mjs`)).default) all.push(f)
const chosen = all.filter(([name]) => !words.length || words.some((w) => name.toLowerCase().includes(w)))
if (!chosen.length) { console.log('No flow is called so. These are there:\n' + all.map(([n]) => '  ' + n).join('\n')); process.exit(1) }
let good = 0
for (const [name, body, options] of chosen) if (await flow(name, body, options)) good++
console.log(`\n${good} of ${chosen.length} flows went well`)
process.exit(good === chosen.length ? 0 : 1)
