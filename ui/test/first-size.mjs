// The first screen waits for the first script, so it stays under 150 KB compressed (AGENTS.md). What isn't needed right away
// comes later, see `part` and `pieces` in main.tsx and `reader` in md.tsx. Measured in the real app's build, not the recording's,
// in both ways: as the build prints it, and with Node's gzip as before.
import assert from 'node:assert/strict'
import { mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { gzipSync } from 'node:zlib'
import { build, createLogger } from 'vite'
import { more } from '../src/kit/icons-more.ts'

const BUDGET = 150

test(`the script of the first screen stays under ${BUDGET} KB compressed`, async () => {
  const built = mkdtempSync(join(tmpdir(), 'savrion-size-')), said = [], quiet = createLogger('silent'), first = []
  // The files of our own that the first script holds.
  const holds = { name: 'holds', generateBundle(_, all) { for (const c of Object.values(all)) if (c.isEntry && /^assets\/index-/.test(c.fileName)) first.push(...Object.keys(c.modules).filter((f) => /\/src\/[^?]*\.tsx?$/.test(f))) } }
  try {
    await build({ root: join(import.meta.dirname, '..'), plugins: [holds], logLevel: 'info', customLogger: { ...quiet, info: (m) => { said.push(m) } }, build: { outDir: built, emptyOutDir: true } })
    const main = readdirSync(join(built, 'assets')).find((f) => /^index-.*\.js$/.test(f))
    const kib = gzipSync(readFileSync(join(built, 'assets', main))).length / 1024
    const printed = +(said.join('\n').replace(/\x1b\[[0-9;]*m/g, '').match(new RegExp(`${main.replace('.', '\\.')}[^\\n]*gzip:\\s*([\\d.]+) kB`))?.[1] ?? NaN)
    assert.ok(Number.isFinite(printed), 'the build said how large the first script is')
    console.log(`first script: ${printed.toFixed(2)} kB as the build prints it, ${kib.toFixed(2)} KiB with Node's gzip`)
    assert.ok(printed < BUDGET, `the build prints ${printed.toFixed(2)} kB compressed for the first script, more than ${BUDGET}`)
    assert.ok(first.length > 20, 'the build said what is in the first script')
    // An icon that the first script draws is in the first script too (kit/icons.ts), or its place stays empty until the others are read.
    for (const f of first) for (const [, a, b] of readFileSync(f, 'utf8').matchAll(/\b(?:n|icon)=(?:"([\w-]+)"|\{([^}]*)\})/g)) for (const n of a ? [a] : [...b.matchAll(/'([\w-]+)'/g)].map((x) => x[1])) assert.ok(!(n in more), `${f} draws the icon ${n}: move it from kit/icons-more.ts to kit/icons.ts`)
    assert.ok(kib < BUDGET, `the script of the first screen is ${kib.toFixed(1)} KB compressed, more than ${BUDGET}`)
  } finally { rmSync(built, { recursive: true, force: true }) }
})
