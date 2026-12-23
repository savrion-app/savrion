// Opens setup, takes a picture of its first page and reads it. See newcomer-setup.sh.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

if (process.env.GITHUB_ACTIONS !== 'true') throw new Error('Only on a machine of GitHub: a window opens')
const [setup, out] = process.argv.slice(2).map((f) => resolve(f)), py = (...a) => execFileSync('python', ['-I', join(import.meta.dirname, 'newcomer.py'), ...a.map(String)], { encoding: 'utf8', windowsHide: true })
const p = spawn(setup, [], { stdio: 'ignore' }), sleep = (ms) => new Promise((r) => setTimeout(r, ms))
try {
  let it; for (let i = 0; i < 60 && !it; i++) { await sleep(500); it = JSON.parse(py('list')).find((w) => w.pid === p.pid && w.class === '#32770') }
  assert.ok(it, 'setup opened'); await sleep(1500); py('shot', it.w, join(out, 'setup-page.png')); py('screen', join(out, 'setup-screen.png'))
  const words = JSON.parse(py('words', it.w)).map((x) => x.text).join('\n'); writeFileSync(join(out, 'setup-page.txt'), words); console.log(words)
  assert.match(words, /The suggested folder is fine/); assert.match(words, /Next/)
  assert.doesNotMatch(words, /Space required|Space available|0\.0 KB|Anyone who can write/)
  console.log('The first page of setup is right')
} finally { p.kill() }
