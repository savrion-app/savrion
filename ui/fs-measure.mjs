// Scratch, never merged. node fs-measure.mjs <name> [map] [alone]: the real build, the size of the first script as the build prints it.
// alone: every import() stays outside, so what remains is only what the first script itself needs.
import { build, createLogger } from 'vite'
import { gzipSync } from 'node:zlib'
import { readdirSync, readFileSync, cpSync, writeFileSync, mkdirSync } from 'node:fs'
const [name, ...how] = process.argv.slice(2), map = how.includes('map'), alone = how.includes('alone'), out = '../out/' + name, said = [], quiet = createLogger('silent'); mkdirSync('../out', { recursive: true })
let mods
const see = { name: 'see', enforce: 'post', generateBundle(_, b) { const e = Object.values(b).find((c) => c.type === 'chunk' && c.isEntry && /index/.test(c.fileName)); mods = Object.entries(e.modules).map(([id, m]) => ({ id: id.replace(/\\/g, '/').replace(/^.*\/(ui|node_modules)\//, '$1/'), code: m.code, exports: m.renderedExports })) } }
const shut = { name: 'shut', enforce: 'pre', resolveId: { order: 'pre', handler(s, from, o) { if (o.kind === 'dynamic-import') return { id: 'later:' + s.replace(/^.*\//, ''), external: true } } } }
await build({ logLevel: 'info', customLogger: { ...quiet, info: (m) => { said.push(m) }, error: (m) => console.log(m) }, plugins: [see, ...(alone ? [shut] : [])], build: { outDir: 'node_modules/.fs', emptyOutDir: true, sourcemap: map ? 'hidden' : false } })
const dir = 'node_modules/.fs/assets/', f = readdirSync(dir).find((f) => /^index-.*\.js$/.test(f)), lines = said.join('\n').replace(/\x1b\[[0-9;]*m/g, '').split('\n')
console.log('SIZE', name, lines.filter((l) => l.includes(f)).map((l) => l.replace(/\s+/g, ' ')).join(' | '), 'node gzip', gzipSync(readFileSync(dir + f)).length)
writeFileSync(out + '.txt', lines.filter((l) => /\.js |\.css /.test(l)).join('\n')); writeFileSync(out + '.json', JSON.stringify({ modules: mods })); cpSync(dir + f, out + '.js')
if (map) cpSync(dir + f + '.map', out + '.js.map')
