import test from 'node:test'
import assert from 'node:assert/strict'
import { afterStart, firstPicture } from '../src/after-start.ts'

// The UI starts without a root child. WebView can be idle before the engine answers.
function timeline(t) {
  const idle = [], frames = [], icons = []
  let observer = null, calls = 0, page = 'new', content = ''
  const root = { querySelector: selectors => !!content && selectors.split(', ').includes(content) }
  globalThis.MutationObserver = class {
    constructor(f) { observer = f }
    observe(target, options) { assert.equal(target, root); assert.deepEqual(options, { childList: true, subtree: true }) }
    disconnect() { observer = null }
  }
  globalThis.requestIdleCallback = (f, options) => {
    if (f === refresh) assert.equal(options.timeout, 3000)
    else assert.equal(options.timeout, 1000)
    idle.push(f)
  }
  const refresh = () => icons.push(content)
  globalThis.requestAnimationFrame = f => frames.push(f)
  t.after(() => { delete globalThis.requestIdleCallback; delete globalThis.requestAnimationFrame; delete globalThis.MutationObserver })
  return {
    start: (main = false) => afterStart(root, () => page === 'new', () => { calls++ }, main ? refresh : undefined),
    icons,
    navigate: next => { page = next; observer?.() },
    draw: next => { content = next; observer?.() },
    idle: () => { for (const f of idle.splice(0)) f(); return calls },
    frame: () => { for (const f of frames.splice(0)) f() },
    watching: () => !!observer,
  }
}

for (const screen of ['.start .box textarea', '.hello-in button']) {
  test('bulk modules stay out of the way until a frame of ' + screen, t => {
    const sim = timeline(t)
    sim.start()
    // At 400 ms Welcome renders .hello-in with progress text but no buttons.
    for (const content of ['.first-app', '.hello', '.hello-in']) {
      sim.draw(content)
      sim.frame()
      assert.equal(sim.idle(), 0)
    }
    sim.draw(screen)
    assert.equal(sim.watching(), false)
    sim.draw(screen)
    assert.equal(sim.idle(), 0)
    sim.frame()
    assert.equal(sim.idle(), 1)
    sim.frame()
    assert.equal(sim.idle(), 1)
  })
}
test('switching screens before the first task loads still schedules preloading', t => {
  const sim = timeline(t)
  sim.start()
  sim.navigate('settings')
  assert.equal(sim.watching(), false)
  sim.frame()
  assert.equal(sim.idle(), 1)
})
test('a restored chat keeps its existing idle preload', t => {
  const sim = timeline(t)
  sim.navigate('chat')
  sim.start()
  assert.equal(sim.watching(), false)
  assert.equal(sim.idle(), 1)
})

for (const screen of ['.start .box textarea', '.hello-in button']) {
  test('taskbar icon rendering waits for the first usable frame of ' + screen, t => {
    const sim = timeline(t)
    sim.start(true)
    sim.draw('.first-app')
    sim.frame()
    sim.idle()
    assert.deepEqual(sim.icons, [])
    sim.draw('.hello-in')
    sim.frame()
    sim.idle()
    assert.deepEqual(sim.icons, [])
    sim.draw(screen)
    sim.idle()
    assert.deepEqual(sim.icons, [])
    sim.frame()
    sim.idle()
    sim.draw(screen)
    sim.frame()
    sim.idle()
    assert.deepEqual(sim.icons, [screen])
  })
}

test('the engine hears once of the first picture, also of one from before, and nothing where the browser cannot say it', t => {
  let tell = null, stopped = 0, told = 0
  globalThis.PerformanceObserver = class {
    constructor(f) { tell = (...names) => f({ getEntriesByName: (n) => names.filter((x) => x === n) }, this) }
    observe(o) { assert.deepEqual(o, { type: 'paint', buffered: true }) }
    disconnect() { stopped++ }
  }
  t.after(() => { delete globalThis.PerformanceObserver })
  firstPicture(() => { told++ })
  tell('first-paint')
  assert.equal(told, 0)
  tell('first-paint', 'first-contentful-paint')
  assert.deepEqual([told, stopped], [1, 1])
  globalThis.PerformanceObserver = class { observe() { throw new TypeError('paint') } }
  firstPicture(() => { told++ })
  assert.equal(told, 1)
})

test('restored main chat refreshes its icon on idle, detached chat leaves it alone', t => {
  const sim = timeline(t)
  sim.navigate('chat')
  sim.draw('.chat')
  sim.start(true)
  sim.idle()
  assert.deepEqual(sim.icons, ['.chat'])
  sim.start()
  sim.idle()
  assert.deepEqual(sim.icons, ['.chat'])
})
