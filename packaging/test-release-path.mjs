// Misleading names must fail before the password step.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const script = join(import.meta.dirname, 'release.mjs')
// The list that the copies of this checkout read.
const LIST = 'windows-x64' + /const LIST: &str = "([.\w]+)";/.exec(readFileSync(join(import.meta.dirname, '../apps/desktop/src/update/source.rs'), 'utf8'))[1]
for (const name of ['private-test.pem', '..private-test.pem', '..private-dir/test.pem']) {
  const result = spawnSync(process.execPath, [script, 'key', join(import.meta.dirname, '..', name)], {
    windowsHide: true, input: '', encoding: 'utf8', env: { ...process.env, SAVRION_KEY_PASSWORD: '' },
  })
  assert.equal(result.status, 1)
  assert.match(result.stderr, /outside of this repository/, name)
}
console.log('In-project signing key paths refused.')

// Like test-update, use a throwaway key. The 16-byte version stub isn't an executable.
const dir = mkdtempSync(join(tmpdir(), 'savrion-release-test-'))
try {
  const run = (...args) => spawnSync(process.execPath, [script, ...args], {
    windowsHide: true, input: '', encoding: 'utf8', env: { ...process.env, SAVRION_KEY_PASSWORD: 'only for this test' },
  })
  const key = join(dir, 'test.pem'), news = join(dir, 'news.txt'), stub = join(dir, 'stub.bin')
  const made = run('key', key)
  assert.equal(made.status, 0, made.stderr)
  const pub = made.stdout.trim().split('\n').at(-1).trim()
  const bytes = Buffer.from('bd04effe000001000200000000000000', 'hex')
  writeFileSync(stub, bytes)
  writeFileSync(news, 'For tests only')
  const release = (out) => run('sign', stub, key, news, '--public', pub, '--out', out)
  const shared = join(dir, 'shared'), mine = join(shared, 'notes.txt')
  mkdirSync(shared)
  writeFileSync(mine, 'keep this')
  const refused = release(shared)
  assert.deepEqual(readdirSync(shared), ['notes.txt'], 'unrelated files must stay untouched')
  assert.equal(readFileSync(mine, 'utf8'), 'keep this')
  assert.equal(refused.status, 1)
  const collision = join(dir, 'collision')
  mkdirSync(collision)
  for (const name of ['Savrion-0.2.0-setup.exe', LIST]) writeFileSync(join(collision, name), 'mine')
  assert.equal(release(collision).status, 1)
  assert.equal(readFileSync(join(collision, LIST), 'utf8'), 'mine')
  assert.equal(readFileSync(join(collision, 'Savrion-0.2.0-setup.exe'), 'utf8'), 'mine')

  const out = join(dir, 'web', 'good')
  for (let i = 0; i < 2; i++) {
    const result = release(out)
    assert.equal(result.status, 0, result.stderr)
    assert.deepEqual(readdirSync(out).sort(), ['Savrion-0.2.0-setup.exe', LIST])
    assert.deepEqual(readFileSync(join(out, 'Savrion-0.2.0-setup.exe')), bytes)
  }
  writeFileSync(news, 'Different release')
  assert.equal(release(out).status, 1)
  assert.ok(readFileSync(join(out, LIST), 'utf8').includes('For tests only'))
  console.log('Unrelated files preserved and repeated output checked.')
} finally {
  rmSync(dir, { recursive: true, force: true })
}

