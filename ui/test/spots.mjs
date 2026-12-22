import test from 'node:test'
import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'

// spots.ts only needs these few things of the store, and the real one wants a window.
const asked = []
globalThis.spotTest = { asked, answer: null }
registerHooks({
  resolve(name, from, next) {
    if (name === './store' && from.parentURL?.endsWith('/spots.ts')) return { url: 'test:store', shortCircuit: true }
    return next(name, from)
  },
  load(url, from, next) {
    if (url !== 'test:store') return next(url, from)
    return { format: 'module', shortCircuit: true, source: `
      const kept = {}
      export class Signal { v = 0; fire() { this.v++ } }
      export const keep = { get: (k, or) => kept[k] ?? or, set: (k, v) => { kept[k] = v } }
      export const world = { projects: new Map([['p', { folder: 'C:\\\\code\\\\shop' }]]) }
      export const ask = (c) => { globalThis.spotTest.asked.push(c); return Promise.resolve(globalThis.spotTest.answer) }` }
  },
})
const { canGo, inCloud, lastPart, readSpots, remember, remembered, spotCall, spotName, spots, startsAt } = await import('../src/spots.ts')

const args = { project: 'p', text: 'Fix it', files: ['a.txt'], agent: 'codex', model: 'm', effort: 'high', setting: 'automatic', works: 'folder', account: 'work', send: 's1' }
const studio = { id: 'ssh:me@studio', kind: 'ssh', name: 'Studio', address: 'me@studio', folders: ['/home/me/a'], seen: null, problem: null }
const list = (all, cloud = []) => ({ is: 'computers', computers: { all, linuxes: [], ssh: true, cloud } })

test('a task is for this computer until you choose something else', () => {
  assert.equal(spotCall(args), null)
  assert.equal(canGo('codex'), false)
})

test('it only asks once, and never tells the engine to look around', async () => {
  globalThis.spotTest.answer = list([studio], ['codex'])
  readSpots(); readSpots()
  await new Promise((ok) => setTimeout(ok))
  assert.deepEqual(asked, [{ cmd: 'computers.read', args: { look: false } }])
  assert.equal(canGo('claude'), true)
  assert.equal(inCloud('claude'), false)
  assert.equal(inCloud('codex'), true)
})

test('on another computer the folder there counts, and nothing of here goes along', () => {
  spots.go({ on: studio.id, kind: 'ssh', folder: '/home/me/a' })
  const call = spotCall(args)
  assert.equal(call.cmd, 'task.start_at')
  assert.equal(call.args.folder, '/home/me/a')
  assert.equal(call.args.account, null)
  assert(!('project' in call.args) && !('works' in call.args))
  assert(!JSON.stringify(call).includes('C:'))
})

test('the cloud gets the project and the account of here', () => {
  spots.go({ on: '', kind: 'cloud', folder: '' })
  const { args: a } = spotCall(args)
  assert.deepEqual([a.on, a.folder, a.account, a.send], ['', 'C:\\code\\shop', 'work', 's1'])
  assert.equal(spotCall({ ...args, project: '' }).args.folder, '')
})

test('a computer that is removed is not chosen anymore, and a new name shows at once', () => {
  spots.go({ on: studio.id, kind: 'ssh', folder: '/home/me/a' })
  spots.got(list([{ ...studio, name: 'Mac' }]))
  assert.equal(spotName({ on: studio.id, kind: 'ssh', name: 'Studio' }), 'Mac')
  assert.equal(startsAt({ spot: { on: studio.id, kind: 'ssh', name: 'Studio', folder: '/x' } }), 'Connecting to Mac')
  assert.equal(startsAt({}), null)
  spots.got(list([]))
  assert.equal(spots.to, null)
  assert.equal(spotName({ on: studio.id, kind: 'ssh', name: 'Studio' }), 'Studio')
})

test('the last folder of a computer comes back', () => {
  assert.equal(remembered(studio.id), '')
  remember(studio.id, '/home/me/b')
  assert.equal(remembered(studio.id), '/home/me/b')
  assert.equal(lastPart('/home/me/b/'), 'b')
  assert.equal(lastPart('/'), '/')
})
