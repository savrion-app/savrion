import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { confirmed, reviewedPull } from '../src/pull-guard.ts'

// Exercise the actual preflight callback. No React mount, provider, clipboard or browser.
const source = readFileSync(new URL('../src/pull-change.tsx', import.meta.url), 'utf8')
const logic = source.slice(source.indexOf('type Review ='), source.indexOf('  return <Dialog'))
assert.ok(logic.includes("cmd: 'github.pull'"))
const body = stripTypeScriptTypes(logic.replaceAll('export ', '') + '\nreturn {open,back}\n}\n')
function fixture(action) {
  const page = { text: 'Original', pull: { number: 7, author: 'sam', mine: true, state: 'open',
    head: 'a'.repeat(40), branch: 'fix', into: 'main', fork: null, title: 'Reviewed', merging: null,
    url: 'https://github.com/tide/pool/pull/7' } }
  const g = { project: 'p', repo: 'tide/pool', me: 'sam', pulls: [page.pull], merged: [] }
  const hubs = new Map([['p', g]]), listeners = new Set(), cleanups = []
  const sHub = { sub(f) { listeners.add(f); return () => listeners.delete(f) } }
  const route = { at: 'pull', project: 'p', number: 7 }
  let here = route, revision = 1, closed = 0
  const calls = [], opened = [], errors = [], result = Promise.withResolvers()
  const env = {
    confirmed, reviewedPull, hubs, sHub,
    view: () => here, sView: { get: () => revision },
    useLayoutEffect: f => cleanups.push(f()), useRef: current => ({ current }),
    useState: initial => [typeof initial === 'function' ? initial() : initial, v => errors.push(v)],
    useOnce: () => [false, f => f()], readDraft: () => undefined,
    ask: req => { calls.push(req); return result.promise },
    shell: () => ({ openUrl: (...args) => { opened.push(args); return true } }),
  }
  const api = new Function(...Object.keys(env), body + 'return { reviewTarget, PullChange }')(...Object.values(env))
  const reviewed = api.reviewTarget(g, page)
  const { open, back } = api.PullChange({ change: { reviewed, action, revision }, close: () => closed++, refresh() {} })
  const waiting = open()
  assert.deepEqual(calls, [{ cmd: 'github.pull', args: { project: 'p', number: 7, age: 'again' } }])
  return {
    back, opened, errors,
    leave: () => cleanups.forEach(f => f?.()),
    go(next = route) { here = next; revision++ },
    signal(patch = {}) {
      hubs.set('p', { ...g, ...patch })
      for (const f of listeners) f()
    },
    branch() { this.signal({ pulls: [{ ...page.pull, branch: 'other' }] }) },
    async finish(patch = {}) {
      result.resolve({ is: 'pull', page: { ...page, pull: { ...page.pull, ...patch } } })
      await waiting
      return closed
    },
  }
}

for (const action of ['edit', 'close']) {
  test(action + ' can open the same pull after an unrelated list update', async () => {
    const f = fixture(action)
    f.signal({ issues: [] })
    assert.equal(await f.finish(), Number(action === 'close'))
    assert.deepEqual(f.opened, [['https://github.com/tide/pool/pull/7', 'inline']])
    f.leave()
  })
  for (const [label, interrupt] of [
    ['another task', f => f.go({ at: 'chat', task: 'other' })],
    ['different pull', f => f.go({ at: 'pull', project: 'p', number: 8 })],
    ['different project', f => f.go({ at: 'pull', project: 'other', number: 7 })],
    ['return after task switch', f => { f.go({ at: 'chat', task: 'other' }); f.go() }],
    ['repository replaced', f => f.signal({ repo: 'tide/other' })],
    ['unmount', f => f.leave()],
    ['cancel before unmount', f => f.back()],
    ['repository switched back', f => { f.signal({ repo: 'tide/other' }); f.signal() }],
    ['account switched back', f => { f.signal({ me: 'kim' }); f.signal() }],
    ['branch changed then restored', f => { f.branch(); f.signal() }],
  ]) test(action + ' ignores a delayed reply after ' + label, async () => {
    const f = fixture(action)
    interrupt(f)
    await f.finish()
    assert.deepEqual(f.opened, [])
    f.leave()
  })
  for (const patch of [{ number: 8 }, { head: 'b'.repeat(40) }, { branch: 'next' }, { into: 'release' },
    { fork: 'other/pool' }, { url: 'https://github.com/tide/other/pull/7' }]) {
    test(action + ' rejects a delayed change to ' + Object.keys(patch)[0], async () => {
      const f = fixture(action)
      await f.finish(patch)
      assert.deepEqual(f.opened, [])
      f.leave()
    })
  }
}
