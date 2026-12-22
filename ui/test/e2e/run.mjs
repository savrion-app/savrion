// The end-to-end flows against the real window and engine: `node test/e2e/run.mjs <folder with savrion> [part of a name ...]`
// The features of the first update stand apart, because they need more programs beside it, and run on every system:
// `node test/e2e/run.mjs <folder> --only files,visuals`. See README.md.
import { flow } from './lib.mjs'

const rest = process.argv.slice(3), only = rest.indexOf('--only'), files = only < 0 ? ['basics', 'asks', 'recovery', 'review', 'autos'] : rest.splice(only, 2)[1].split(',')
const words = rest.map((w) => w.toLowerCase()), all = []
for (const file of files) for (const f of (await import(`./${file}.mjs`)).default) all.push(f)
const chosen = all.filter(([name]) => !words.length || words.some((w) => name.toLowerCase().includes(w)))
if (!chosen.length) { console.log('No flow is called so. These are there:\n' + all.map(([n]) => '  ' + n).join('\n')); process.exit(1) }
let good = 0
for (const [name, body, options] of chosen) if (await flow(name, body, options)) good++
console.log(`\n${good} of ${chosen.length} flows went well`)
process.exit(good === chosen.length ? 0 : 1)
