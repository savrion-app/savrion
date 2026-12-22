// WebView2 gives the start scripts of a window to every frame in it. In a frame, which can hold a web page of a stranger, ours do nothing.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { test } from 'node:test'
import { createContext, runInContext } from 'node:vm'

const SNAP = /const SNAP: &str = r#"([\s\S]*?)"#;/.exec(readFileSync(join(import.meta.dirname, '../../apps/desktop/src/main.rs'), 'utf8'))[1]
/// A page that writes down what is asked of it.
const page = (framed) => {
  const did = [], w = { devicePixelRatio: 1, addEventListener: (k) => did.push(k), matchMedia: () => ({ addEventListener() {} }), requestAnimationFrame() {}, document: { querySelector: () => null } }
  w.window = w; w.top = framed ? {} : w; runInContext(SNAP, createContext(w)); return did
}
test('the start script of the window does nothing in a frame', () => {
  assert.ok(page(false).includes('savrion-snap'), 'in the page itself it works')
  assert.deepEqual(page(true), [])
})
