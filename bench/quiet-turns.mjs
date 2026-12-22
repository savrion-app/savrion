// Several versions of the programs in turns, each time in a fresh window: node quiet-turns.mjs <out folder> <what> <seconds> <rounds> old=<folder> new=<folder> ...
// Every second round goes the other way round. A turn that failed is tried once more, and named.
import { spawnSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
const [, , out, what, secs, rounds, ...given] = process.argv, bins = Object.fromEntries(given.map((x) => x.split(/=(.*)/s))), names = Object.keys(bins), all = Object.fromEntries(names.map((n) => [n, []])); let failed = 0; mkdirSync(out, { recursive: true })
for (let i = 0; i < +rounds; i++) for (const n of i % 2 ? [...names].reverse() : names) for (let go = 0; go < 2; go++) {
  const file = join(out, `${what}-${i + 1}-${n}.json`), r = spawnSync(process.execPath, [join(import.meta.dirname, 'quiet-measure.mjs'), bins[n], file, what, secs, 'own'], { encoding: 'utf8', windowsHide: true, env: { ...process.env, SETTLE: what === 'rest' ? '60000' : '6000' } })
  process.stdout.write(`--- ${what} ${i + 1} ${n}\n${r.stdout.slice(0, 1500)}${r.stderr.slice(-800)}`)
  const t = r.status === 0 ? JSON.parse(readFileSync(file, 'utf8')).turns[0] : null
  if (t) { all[n].push(t); break } else { failed++; console.log(`FAILED ${what} ${i + 1} ${n}`) }
}
const med = (l) => { const s = [...l].sort((x, y) => x - y), m = s.length >> 1; return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2 }, say = (l) => { const v = l.filter(Number.isFinite); return v.length ? `${+med(v).toFixed(2)} (${Math.min(...v)} to ${Math.max(...v)})` : '-' }
const part = (p) => (t) => t.parts?.[p]?.mcyc, rows = what === 'start' ? { 'first picture, ms': (t) => t.first_picture_ms, 'the box takes a letter, ms': (t) => t.takes_a_letter_ms }
  : { 'processor, % of one core': (t) => t.cpu, 'million cycles a second': (t) => t.mcyc, '  drawing process': part('gpu-process'), '  page': part('renderer'), '  browser': part('main'), '  engine': part('savrion-engine.exe'), '  window': part('savrion.exe'), 'memory of its own, MB': (t) => t.mb, 'page: work, ms a second': (t) => t.page.task_ms, 'page: script, ms a second': (t) => t.page.script_ms, 'page: styles, times a second': (t) => t.page.styles, 'page: layouts a second': (t) => t.page.layouts, 'engine writes, kB a second': (t) => t.parts['savrion-engine.exe']?.write_kb, 'browser storage writes, kB a second': (t) => t.parts['utility storage']?.write_kb, 'whole computer busy, %': (t) => t.pc_busy }
const text = [`## ${what}: median (lowest to highest), ${names.map((n) => all[n].length + ' ' + n).join(', ')} windows, in turns`, '', `| | ${names.join(' | ')} |`, `| --- |${' --- |'.repeat(names.length)}`, ...Object.entries(rows).map(([k, f]) => `| ${k} | ${names.map((n) => say(all[n].map(f))).join(' | ')} |`), ''].join('\n')
writeFileSync(join(out, what + '.md'), text); console.log(text); if (failed) console.log(failed + ' turns failed'); if (names.some((n) => all[n].length < +rounds)) process.exit(1)
