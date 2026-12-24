import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'

const source = readFileSync(new URL('../src/windows.tsx', import.meta.url), 'utf8')
function windowFor(save, flush = async () => {}, saved = () => true, write = () => null) {
  const calls = [], notices = []
  const body = source.slice(source.indexOf('const readyToMove'), source.indexOf('/// `mouse`'))
  const hear = new Function('saveBeforeMove', 'act', 'mine', 'shell', 'localStorage', 'say', 'editingQueue', 'editing', 'lastWords',
    stripTypeScriptTypes(body.replace('export function hear', 'function hear')) + '\nreturn hear')(
      save, { save: flush }, 'one', () => ({ windows: async message => { calls.push(message) } }),
      { length: 1, key: () => 'draft:one', getItem: () => '"previous text"' }, text => notices.push(text), () => false, { saved }, { write })
  return { close: () => hear({ is: 'close', attempt: 9 }), calls, notices }
}
const settle = () => new Promise(resolve => setImmediate(resolve))

for (const [label, save, flush, saved, write] of [
  ['blocked paste', async () => false],
  ['failed save', async () => { throw Error('save') }],
  ['failed flush', async () => true, async () => { throw Error('flush') }],
  ['changed message that didn’t fit', async () => true, undefined, () => false],
  ['failed text of a file', async () => true, undefined, undefined, async () => false],
]) test(label + ' must not close the window with old storage', async () => {
  const w = windowFor(save, flush, saved, write)
  w.close()
  await settle()
  assert.deepEqual(w.calls, [{ do: 'blocked', attempt: 9 }])
  assert.ok(w.notices.length)
})

test('handover waits for a pending attachment before reporting success', async () => {
  let complete
  const w = windowFor(() => new Promise(resolve => { complete = resolve }))
  w.close()
  await settle()
  assert.deepEqual(w.calls, [])
  complete(true)
  await settle()
  assert.deepEqual(w.calls, [{ do: 'done', attempt: 9, draft: { 'draft:one': '"previous text"' } }])
})

test('handover waits for the text of a file, and not for ever', async (t) => {
  let written; const asked = []
  const w = windowFor(async () => true, undefined, undefined, (every) => { asked.push(every); return new Promise(resolve => { written = resolve }) })
  w.close(); await settle()
  assert.deepEqual(w.calls, []); assert.deepEqual(asked, [true], 'also what was said before')
  written(true); await settle()
  assert.equal(w.calls[0].do, 'done')
  t.mock.timers.enable({ apis: ['setTimeout'] })
  w.close(); await settle(); assert.equal(w.calls.length, 1)
  t.mock.timers.tick(2000); await settle()
  assert.deepEqual(w.calls[1], { do: 'blocked', attempt: 9 })
})

test('a failed handover write keeps the complete draft in memory', () => {
  const code = readFileSync(new URL('../src/composer.tsx', import.meta.url), 'utf8')
  const body = code.slice(code.indexOf('export function takeBackDraft'), code.indexOf('const draft = (id:'))
  const pending = new Map([['one', {}]]), unsaved = new Map()
  const take = new Function('pending', 'unsaved', stripTypeScriptTypes(body.replace('export ', '')) +
    '\nreturn takeBackDraft')(pending, unsaved)
  take('one', { 'draft:one': '"unsent"', 'draft:one:files': '["file"]', 'draft:one:texts': '{"file":"text"}', 'draft:one:born': '"q"' })
  assert.equal(pending.has('one'), false)
  assert.deepEqual(unsaved.get('one'), { text: 'unsent', files: ['file'], texts: { file: 'text' }, born: 'q' })
  take('one')
  assert.equal(unsaved.has('one'), false)
})

// Run the actual wait logic with a fake file reader, no webview or disk storage.
function attachments() {
  const code = readFileSync(new URL('../src/composer.tsx', import.meta.url), 'utf8')
  const part = (from, to) => code.slice(code.indexOf(from), code.indexOf(to, code.indexOf(from)))
  const body = [
    part('const savingFiles =', 'export function takeBackDraft'),
    part('export function savingDraft', 'export function giveBack'),
    part('const later = (f:', 'const bring ='),
  ].join('\n').replaceAll('export ', '')
  return new Function(stripTypeScriptTypes(`
    const p = {id: 'one'}, where = {}, newTask = false, adding = {current: new Set()}
    const pending = new Map(), boxes = new Map(), paths = []
    const attach = path => paths.push(path), setComing = () => {}, say = () => {}, copiesSaved = () => true
    ${body}
  `) + '\nreturn {later, savePageNotes, saveBeforeMove, savingDraft, paths}')()
}

for (const kind of ['file', 'page notes']) test('handover notices a later failure while saving ' + kind, async () => {
  const a = attachments()
  const slow = Promise.withResolvers()
  a.later(slow.promise)
  const move = a.saveBeforeMove('one')
  if (kind === 'file') a.later(Promise.resolve(null))
  else a.savePageNotes('one', async () => false)
  await settle() // The failed save has left its wait list before the first one finishes.
  assert.equal(a.savingDraft(), true, 'restart must still wait for the slow attachment')
  assert.equal(await a.saveBeforeMove('other'), true)
  slow.resolve('pending.txt')
  assert.equal(await move, false)
  assert.deepEqual(a.paths, ['pending.txt'])
  assert.equal(a.savingDraft(), false)
  a.later(Promise.resolve('retry.txt'))
  assert.equal(await a.saveBeforeMove('one'), true)
  assert.deepEqual(a.paths, ['pending.txt', 'retry.txt'])
})

const linkSource = readFileSync(new URL('../src/link.ts', import.meta.url), 'utf8')
const watch = new Function(stripTypeScriptTypes(linkSource.slice(linkSource.indexOf('export function watchWindows')).replace('export ', '')) + '\nreturn watchWindows')()
for (const late of ['snapshot', 'module', 'none']) test('detached window startup, late ' + late, async () => {
  const events = [], snapshot = Promise.withResolvers(), module = Promise.withResolvers()
  const listen = { onWindows(f) { this.send = f }, windows() { return snapshot.promise } }
  const receive = { hear: event => events.push(event) }
  const current = { is: 'list', all: [{ task: 'new', narrow: false, top: false }] }
  let loads = 0
  watch(listen, () => ++loads === 1 && late === 'module' ? module.promise : Promise.resolve(receive))
  await settle()
  if (late === 'module') { snapshot.resolve([]); await settle() }
  if (late !== 'none') listen.send(current)
  else listen.send({ is: 'go', go: { search: true } })
  await settle()
  snapshot.resolve([])
  module.resolve(receive)
  await settle()
  assert.deepEqual(events.filter(e => e.is === 'list'), late === 'none' ? [{ is: 'list', all: [] }] : [current])
  if (late === 'none') assert.equal(events[0].is, 'go')
})
