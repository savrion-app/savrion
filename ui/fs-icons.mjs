// Which icons do files of the first script name, and what do the others weigh?
import { readFileSync } from 'node:fs'
import { gzipSync } from 'node:zlib'
const b = JSON.parse(readFileSync(process.argv[2])), ids = b.modules.map((m) => m.id).filter((i) => i.startsWith('ui/src/') && /tsx?$/.test(i)), src = ids.filter((i) => !i.endsWith('icons.ts')).map((i) => [i, b.modules.find((m) => m.id === i).code ?? '']).filter((x) => x[1])
const text = readFileSync('src/kit/icons.ts', 'utf8'), all = [...text.matchAll(/^  "?([\w-]+)"?: ("<.*"),?$/gm)].map((m) => [m[1], m[2]])
const used = all.filter(([n]) => src.some(([, c]) => new RegExp(`["'\`]${n}["'\`]`).test(c)))
const rest = all.filter((x) => !used.includes(x)), gz = (l) => gzipSync(l.map((x) => x.join(':')).join(',')).length
console.log(all.length, 'icons', gz(all), '| named in the first script', used.length, gz(used), '| others', rest.length, gz(rest), '| lines of the file that are no icon', text.split('\n').length - all.length)
console.log('used:', used.map((x) => x[0]).join(' ')); console.log('others:', rest.map((x) => x[0]).join(' '))
