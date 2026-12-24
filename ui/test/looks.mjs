// Small parts of the frame that can break without anyone seeing it at once. Run with `node test/looks.mjs`.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createServer } from 'vite'

const any = new Proxy(function () {}, { get: (_, k) => (k === Symbol.toPrimitive ? () => 1 : k === Symbol.iterator ? undefined : any), apply: () => any, set: () => true })
Object.assign(globalThis, { document: any, matchMedia: any, getComputedStyle: any, addEventListener() {}, innerWidth: 1440, innerHeight: 900, requestAnimationFrame: (f) => setTimeout(f, 0), window: globalThis, localStorage: { getItem: () => null, setItem() {}, length: 0 } })
const vite = await createServer({ server: { middlewareMode: true, hmr: false, ws: false }, appType: 'custom', logLevel: 'error' })
test.after(() => vite.close())
const { shownText, shownName } = await vite.ssrLoadModule('/src/shown.tsx'), { placeOf } = await vite.ssrLoadModule('/src/md.tsx'), { Diff } = await vite.ssrLoadModule('/src/diff.tsx'), { fold } = await vite.ssrLoadModule('/src/nav.tsx')
// Everything is read before the first test: Vite closes as soon as the tests that are known by then are done.
const store = await vite.ssrLoadModule('/src/store.ts'), tasks = await vite.ssrLoadModule('/src/tasks.tsx'), ui = await vite.ssrLoadModule('/src/ui.ts')

test('emoji show as they are in text, and every hidden sign shows in names', () => {
  for (const s of ['I ❤️ this', 'family 👨‍👩‍👧 here', 'flag 🇳🇱', 'thumbs 👍🏽', 'keycap 1️⃣']) assert.equal(shownText(s), s)
  // The same joiner alone, or in a path, is something you would not see.
  assert.notEqual(shownText('pay‍ment'), 'pay‍ment'); assert.notEqual(shownName('a❤️.ts'), 'a❤️.ts')
  assert.notEqual(shownText('I ❤️ ‮txt.exe'), 'I ❤️ ‮txt.exe')
})
test('a place in a file is read from the text', () => {
  assert.deepEqual(placeOf('payments/retry.ts:19'), { path: 'payments/retry.ts', line: 19 })
  assert.deepEqual(placeOf('src/invoice.ts'), { path: 'src/invoice.ts', line: undefined })
})
test('a diff of several pieces after each other draws Git’s own lines as nothing', () => {
  const d = new Diff('--- a/x.ts\n+++ b/x.ts\n@@ -1,2 +1,2 @@\n-a\n+b\n c\n--- a/x.ts\n+++ b/x.ts\n@@ -9 +9,2 @@\n d\n+e', 'x.ts')
  assert.deepEqual(d.sign.join(''), '-+ @ +'); assert.equal(d.text[3], '6 unchanged lines')
  // Inside a piece, a line that only looks like a heading is code and stays.
  const e = new Diff('@@ -1,2 +1,2 @@\n--- a/x.ts\n+++ b/x.ts', 'x.ts')
  assert.deepEqual(e.text, ['-- a/x.ts', '++ b/x.ts'])
})
test('search letters keep their place', () => {
  assert.equal(fold('Crème'), 'creme'); assert.equal(fold('ÅB').length, 2)
})

const aTask = (o = {}) => ({ id: 't1', project: 'p1', title: 'Fix it', agent: 'claude', model: 'm1', effort: 'high', setting: 'automatic', state: 'working', since: '2026-12-15T00:00:00Z', created: '2026-12-15T00:00:00Z', lines: { files: 0, added: 0, removed: 0 }, question: null, problem: null, queue: [], context: { used: 0, max: 1 }, merge: null, seq: 1, chat: 'c1', deleted: null, now: null, ...o })
test('Stop and delete takes the task away at once, also while the engine still says that it stopped', async () => {
  store.world.projects.set('p1', { id: 'p1', name: 'notes', folder: 'C:\\notes', base: null, tasks: 1, used: '' }); store.world.tasks.set('t1', aTask())
  // The small messages are there, so there is a place for Undo.
  const off = ui.sToast.sub(() => {}); tasks.remove([store.world.tasks.get('t1')])
  assert.ok(store.world.tasks.get('t1').deleted, 'gone at once')
  store.receive({ t: 'changes', changes: [{ is: 'task', task: aTask({ state: 'stopped' }) }] }); await new Promise((r) => setTimeout(r, 400))
  assert.ok(store.world.tasks.get('t1').deleted, 'and the stop on the way doesn’t bring it back'); off()
})
test('a folder without Git is merged into the folder, by its name', () => {
  store.world.projects.set('p2', { id: 'p2', name: 'notes', folder: 'C:\\notes', base: null, tasks: 1, used: '' })
  assert.equal(tasks.intoOf(aTask({ id: 't2', project: 'p2' })), 'notes')
  assert.equal(tasks.intoOf(aTask({ id: 't3', project: 'p2', merge: { until: '', into: 'notes', started: false } })), 'notes')
})
test('before the engine knows its models, the last known name shows, never the bare id', () => {
  const saved = {}; Object.assign(globalThis.localStorage, { getItem: (k) => saved[k] ?? null, setItem: (k, v) => { saved[k] = v } })
  store.world.agents = [{ kind: 'fake', version: '1', signed_in: true, limits: [], models: [{ id: 'fake', name: 'Test model', efforts: [], default: true }] }]
  assert.equal(store.modelLabel('fake', 'fake', null), 'Test model')
  store.world.agents = []
  assert.equal(store.modelLabel('fake', 'fake', null), 'Test model'); assert.equal(store.modelLabel('claude', 'never-seen', 'high'), 'high')
})
test('after the 10 seconds a merge first says that it checks, then that it merges', () => {
  assert.equal(tasks.mergeNow(aTask({ project: 'p2', state: 'merging', merge: { until: '', into: 'notes', started: false } })), 'Checking…')
  assert.equal(tasks.mergeNow(aTask({ project: 'p2', state: 'merging', merge: { until: '', into: 'notes', started: true } })), 'Merging into notes…')
})
