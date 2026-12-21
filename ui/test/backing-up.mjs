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
