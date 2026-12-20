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

const BUDGET = 150

test(`the script of the first screen stays under ${BUDGET} KB compressed`, async () => {
  const built = mkdtempSync(join(tmpdir(), 'savrion-size-')), said = [], quiet = createLogger('silent')
  try {
    await build({ root: join(import.meta.dirname, '..'), logLevel: 'info', customLogger: { ...quiet, info: (m) => { said.push(m) } }, build: { outDir: built, emptyOutDir: true } })
    const main = readdirSync(join(built, 'assets')).find((f) => /^index-.*\.js$/.test(f))
    const kib = gzipSync(readFileSync(join(built, 'assets', main))).length / 1024
    const printed = +(said.join('\n').replace(/\x1b\[[0-9;]*m/g, '').match(new RegExp(`${main.replace('.', '\\.')}[^\\n]*gzip:\\s*([\\d.]+) kB`))?.[1] ?? NaN)
    assert.ok(Number.isFinite(printed), 'the build said how large the first script is')
    console.log(`first script: ${printed.toFixed(2)} kB as the build prints it, ${kib.toFixed(2)} KiB with Node's gzip`)
    assert.ok(printed < BUDGET, `the build prints ${printed.toFixed(2)} kB compressed for the first script, more than ${BUDGET}`)
    assert.ok(kib < BUDGET, `the script of the first screen is ${kib.toFixed(1)} KB compressed, more than ${BUDGET}`)
  } finally { rmSync(built, { recursive: true, force: true }) }
})
