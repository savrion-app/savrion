import assert from 'node:assert/strict'
import { test } from 'node:test'
import { command, toComposer } from '../src/command.ts'

function press(key, overrides = {}, platform = 'MacIntel') {
  const e = { key, code: '', ctrlKey: false, altKey: false, shiftKey: false, metaKey: false,
    isComposing: false, getModifierState: () => false, ...overrides }
  command(e, platform)
  return e
}

test('Command reaches existing Ctrl handlers, including search, interrupt and custom shortcuts', () => {
  for (const key of ['k', 'Enter', 'p', 'f', 'т', '/', '0', 'z', 'M']) {
    const e = press(key, { metaKey: true, shiftKey: key === 'M' })
    assert.equal(e.ctrlKey, true, key)
    assert.equal(e.metaKey, true)
    assert.equal(e.key, key)
    assert.equal(e.shiftKey, key === 'M')
    assert.equal(toComposer(e), false)
  }
  const panel = press('∫', { metaKey: true, altKey: true, code: 'KeyB' })
  assert.equal(panel.ctrlKey, true)
  assert.equal(panel.key, 'b')
})

test('letters, dead keys, AltGr and paste still reach the composer', () => {
  for (const k of ['a', 'т', 'Dead', 'Process', 'é']) assert.equal(toComposer(press(k)), true)
  assert.equal(toComposer(press(' ')), false)
  assert.equal(toComposer(press('@', { ctrlKey: true, altKey: true, getModifierState: k => k === 'AltGraph' })), true)
  assert.equal(toComposer(press('v', { metaKey: true })), true)
  assert.equal(toComposer(press('Insert', { shiftKey: true })), true)
  assert.equal(toComposer(press('c', { metaKey: true })), false)
  assert.equal(toComposer(press('v', { metaKey: true, shiftKey: true })), false)
})

test('other platforms keep Ctrl and ignore the system key', () => {
  for (const os of ['Win32', 'Linux x86_64']) {
    assert.equal(press('k', { ctrlKey: true }, os).ctrlKey, true)
    assert.equal(toComposer(press('v', { ctrlKey: true }, os), os), true)
    const system = press('k', { metaKey: true }, os)
    assert.equal(system.ctrlKey, false)
    assert.equal(toComposer(system, os), false)
  }
})

test('composition, AltGr and terminal copies do not become Ctrl commands', () => {
  for (const extra of [{ isComposing: true }, { getModifierState: k => k === 'AltGraph' },
    { target: { closest: s => s === '.sh-b' } }]) {
    assert.equal(press('c', { metaKey: true, ...extra }).ctrlKey, false)
  }
})

test('a read-only modifier can be mapped without cancelling or replacing the key event', () => {
  class Key extends Event {
    get ctrlKey() { return false }
    get metaKey() { return true }
    get key() { return 'v' }
    getModifierState() { return false }
  }
  const target = new EventTarget()
  const key = new Key('keydown', { cancelable: true })
  target.addEventListener('keydown', e => command(e, 'MacIntel'))
  let paste = false
  target.addEventListener('keydown', e => { paste = e === key && toComposer(e) })
  assert.equal(target.dispatchEvent(key), true)
  assert.equal(paste, true)
  assert.equal(new Key('keydown').ctrlKey, false)
})
