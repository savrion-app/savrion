// After a UI build: node test/math-font.mjs [output folder]
import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const assets = join(process.argv[2] ?? 'dist', 'assets')
const font = readFileSync(new URL('../node_modules/temml/dist/Temml.woff2', import.meta.url))
let css = ''
for (const name of readdirSync(assets)) {
  const file = readFileSync(join(assets, name))
  assert.ok(!file.includes(font) && !file.includes(font.toString('base64')), `Temml font bundled in ${name}`)
  if (name.endsWith('.css')) css += file
}
assert.doesNotMatch(css, /font-family:\s*["']?Temml\b/i)
assert.match(css, /Cambria Math/)
assert.match(css, /\.tml-sml-pad\b/)
