// The scripts that stand in a page of the browser tab where the page is one of WebKit (apps/desktop/src/browser/page.js and
// console.js), with a pretend window at the other end of the door. The real page is in test/e2e/browser.mjs.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { createContext, runInContext } from 'node:vm'

const script = (f) => readFileSync(new URL(`../../apps/desktop/src/browser/${f}`, import.meta.url), 'utf8')
class CustomEvent extends Event { constructor(name, { detail }) { super(name); this.detail = detail } }

/// A page with both scripts in it. `ask` gives the page a question and waits for what it says.
function page(agent = '(what, at, text) => ({ what, at, text })') {
  const target = new EventTarget(), answers = new Map(), scrolled = []; let next = null, n = 0, refuse = null
  const door = { postMessage: (m) => { m = JSON.parse(m); if (m.is === 'waits') return new Promise((ok, no) => { next = ok; refuse = no }); answers.get(m.id)?.(m.said); return Promise.resolve('') } }
  const quiet = { log() {}, error() {}, warn() {}, assert() {} }
  const world = (more) => { const w = createContext({ addEventListener: target.addEventListener.bind(target), dispatchEvent: target.dispatchEvent.bind(target), CustomEvent, console: { ...quiet }, scrollX: 3, scrollY: 40, scrollTo: (p) => { scrolled.push(p) }, scrollBy: (p) => { scrolled.push(p) }, ...more }); w.window = w; return w }
  const own = world({ webkit: { messageHandlers: { savrion: door } } }), theirs = world({})
  runInContext(`(${script('page.js')})(${agent}\n, 'test-console')`, own); runInContext(`(${script('console.js')})('test-console')`, theirs)
  const settle = () => new Promise((r) => setTimeout(r, 5))
  return {
    target, theirs, scrolled, settle, waits: () => !!next, leave: () => refuse(new Error('left')),
    ask: async (what, ...rest) => { await settle(); assert.ok(next, 'the page waits for a question'); const id = ++n, give = next; next = null; const said = new Promise((ok) => answers.set(id, ok)); give(JSON.stringify({ id, what, with: rest })); return said },
  }
}

test('it answers one question after the other', async () => {
  const p = page()
  assert.deepEqual(await p.ask('agent', 'click', '3 Go', ''), { what: 'click', at: '3 Go', text: '' })
  assert.deepEqual(await p.ask('spot'), [3, 40])
  assert.equal(await p.ask('to', 0, 500), null); assert.equal(await p.ask('by', 0, 80), null)
  assert.deepEqual(p.scrolled.map((s) => ({ ...s })), [{ left: 0, top: 500, behavior: 'instant' }, { left: 0, top: 80, behavior: 'instant' }])
})

test('a question that fails or that nobody knows says nothing, and the next one works', async () => {
  const p = page('() => { throw new Error("no") }')
  assert.equal(await p.ask('agent', 'read', '', ''), null); assert.equal(await p.ask('eval', '1 + 1'), null); assert.deepEqual(await p.ask('spot'), [3, 40])
})

test('it hears what goes wrong in the page', async () => {
  const p = page()
  runInContext(`console.error('total is', undefined, 3); console.warn('old'); console.assert(true, 'fine'); console.assert(false, 'not fine'); console.log('nothing wrong')`, p.theirs)
  p.target.dispatchEvent(Object.assign(new Event('unhandledrejection'), { reason: 'late' }))
  const all = await p.ask('errors'), called = all.filter(([k]) => k === 'Runtime.consoleAPICalled').map(([, v]) => [v.type, v.args.map((a) => a.value).join(' ')])
  assert.deepEqual(called, [['error', 'total is undefined 3'], ['warning', 'old'], ['assert', 'not fine']])
  assert.equal(all.at(-1)[1].exceptionDetails.exception.description, 'late')
})

test('what the page makes up itself does no harm', async () => {
  const p = page()
  for (const detail of ['not json', 5, null, '{"a":']) p.target.dispatchEvent(new CustomEvent('test-console', { detail }))
  assert.deepEqual(await p.ask('errors'), []); assert.equal(typeof p.theirs.webkit, 'undefined', 'the page has no door')
})

test('a page that is left stops, and goes on when it comes back', async () => {
  const p = page(); await p.settle(); p.leave(); await p.settle()
  p.target.dispatchEvent(Object.assign(new Event('pageshow'), { persisted: true })); assert.deepEqual(await p.ask('spot'), [3, 40])
})
