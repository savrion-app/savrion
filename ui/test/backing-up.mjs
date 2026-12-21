import test from 'node:test'
import assert from 'node:assert/strict'
import { backupNote } from '../src/backing-up.ts'

test('the start screen says that a backup runs and how far it is', () => {
  assert.equal(backupNote(null), null)
  assert.equal(backupNote({ on: false, done: [3, 4] }), null, 'it ended')
  const counting = backupNote({ on: true, done: null })
  assert.equal(counting.title, 'Making a backup of your chats')
  assert.match(counting.text, /once/)
  assert.equal(counting.percent, null)
  assert.equal(counting.detail, 'Counting your files')
  assert.equal(backupNote({ on: true, done: [1, 3] }).percent, 33)
  assert.equal(backupNote({ on: true, done: [1, 3] }).detail, '33%')
  assert.equal(backupNote({ on: true, done: [5, 4] }).percent, 100)
})

test('App calls every hook before it can return the backup screen', async () => {
  // A return before a hook crashed the whole page when the backup began: React saw fewer hooks than on the render before.
  const { readFileSync } = await import('node:fs')
  const main = readFileSync(new URL('../src/main.tsx', import.meta.url), 'utf8')
  const body = main.slice(main.indexOf('function App() {'), main.indexOf('\n}\n', main.indexOf('function App() {')))
  const firstReturn = body.indexOf('return ')
  const hooks = [...body.matchAll(/\buse[A-Z]\w*\(/g)].map((m) => m.index)
  assert(firstReturn > 0 && hooks.length >= 5, 'found App and its hooks')
  assert(hooks.every((at) => at < firstReturn), 'every hook comes before the first return')
  assert(body.indexOf('backingUp?.on') > Math.max(...hooks), 'the backup screen comes after the hooks')
})

test('the pretend backup is only in the recording, which the real app leaves out', async () => {
  const { readdirSync, readFileSync } = await import('node:fs')
  const at = new URL('../src/', import.meta.url), uses = readdirSync(at).filter((f) => /\.tsx?$/.test(f) && /demo-backup'|fromBackup/.test(readFileSync(new URL(f, at), 'utf8')))
  assert.deepEqual(uses.sort(), ['demo-backup.ts', 'demo.ts'])
  assert.match(readFileSync(new URL('link.ts', at), 'utf8'), /import\.meta\.env\.MODE === 'demo' \? import\('\.\/demo'\)/)
})
