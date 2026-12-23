// The top left corner on a Mac: AppKit draws three buttons there, so the page keeps it free on every screen, and has none of its
// own. The buttons are drawn here where mac_window.rs puts them. SHOTS=<folder> keeps pictures. Also: on Windows nothing changed.
import assert from 'node:assert/strict'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

/// What the window gives each page on a Mac.
const PAGE = readFileSync(join(import.meta.dirname, '../../apps/desktop/src/mac_window.rs'), 'utf8').match(/const PAGE: &str = r#"([\s\S]*?)"#;/)[1]
const shots = process.env.SHOTS; if (shots) mkdirSync(shots, { recursive: true })
/// As `arrange` in mac_window.rs: 13 from the left, 20 apart, in the middle of the bar, and never larger with the text or the zoom.
const draw = () => {
  document.querySelectorAll('.test-light').forEach((e) => e.remove())
  const bar = document.querySelector('.lights')?.getBoundingClientRect(); if (!bar) return []
  const zoom = Number(document.documentElement.style.zoom || 1)
  return ['#FF5F57', '#FEBC2E', '#28C840'].map((c, i) => {
    const d = 14, x = 13 + 20 * i, y = (bar.height - d) / 2, e = document.createElement('i'), px = (n) => `${n / zoom}px`
    e.className = 'test-light'; e.style.cssText = `position:fixed;z-index:999;pointer-events:none;border-radius:50%;background:${c};left:${px(x)};top:${px(y)};width:${px(d)};height:${px(d)}`
    document.body.append(e); return [x, y, d]
  })
}
await withEdge(async (p) => {
  const agent = await p.run('navigator.userAgent'), as = (platform) => p.cdp('Emulation.setUserAgentOverride', { userAgent: agent, platform })
  // The pretend window is full screen when it is as large as the screen.
  const size = (width, height, more = 200) => p.cdp('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false, screenWidth: width + more, screenHeight: height + more })
  const open = async (q, w, h) => { await size(w, h); await p.open(q); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts', 20_000); await wait(300) }
  const say = (settings) => p.run((s) => { localStorage.setItem('settings', JSON.stringify({ ...JSON.parse(localStorage.getItem('settings') ?? '{}'), ...s })); dispatchEvent(new StorageEvent('storage', { key: 'settings' })) }, settings)
  /// Cmd with a key, as on a Mac.
  const cmd = async (key) => { const code = { ',': 188, '-': 189, '+': 187 }[key] ?? key.toUpperCase().charCodeAt(0), e = { key, modifiers: 4, windowsVirtualKeyCode: code }; await p.cdp('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...e }); await p.cdp('Input.dispatchKeyEvent', { type: 'keyUp', ...e }) }
  const free = async (name) => {
    // A sidebar slides in, and a busy computer takes longer for it than a fixed wait.
    await wait(350); await until(p, `document.getAnimations().every((a) => a.playState !== 'running' || a.effect.getComputedTiming().endTime === Infinity)`, `${name}: everything stands still`, 10_000)
    const at = await p.run(draw); assert.equal(at.length, 3, `${name}: a bar keeps the corner free`)
    const under = await p.run((at) => {
      const hit = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom, last = at.at(-1), corner = { left: 0, top: at[0][1], right: last[0] + last[2] + 4, bottom: at[0][1] + last[2] }
      const seen = (e) => { const r = e.getBoundingClientRect(), t = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return e.checkVisibility() && r.width > 0 && t && (e.contains(t) || t.contains(e)) }
      return [...document.querySelectorAll('button, a, input, svg, h1, h2, b, small, img')].filter((e) => seen(e) && hit(e.getBoundingClientRect(), corner)).map((e) => e.outerHTML.slice(0, 100))
    }, at)
    if (shots) writeFileSync(join(shots, `${name.replace(/\W+/g, '-')}.png`), await p.shot())
    assert.deepEqual(under, [], `${name}: nothing under the buttons`)
    assert.equal(await p.run(`[...document.querySelectorAll('.win')].filter((e) => e.checkVisibility()).length`), 0, `${name}: no buttons of our own`)
    // What stands in the bar fits in it.
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.side-t, .title')].filter((e) => e.checkVisibility() && e.scrollWidth > e.clientWidth + 1).map((e) => e.className)), [], `${name}: the bar holds what is in it`)
  }

  await as('MacIntel')
  for (const [w, h] of [[1366, 820], [820, 700], [600, 640]]) {
    await open('?full&still', w, h); await free(`${w} start`)
    await cmd('b'); await free(`${w} the sidebar the other way`)
    await open('?full&still', w, h); await cmd(','); await until(p, `document.querySelector('.set-page')`, 'settings', 10_000); await free(`${w} settings`)
  }
  await open('?full&still', 1366, 820); await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Fix double charge')).click()); await free('a chat')
  await say({ text: 18 }); await free('a chat with large text'); await say({ text: 13 })
  await cmd('b'); await free('a chat without the sidebar')
  await cmd('b'); await say({ sidebar: 'right' }); await free('a chat with the sidebar on the right')
  await open('?full&still', 900, 700); for (let i = 0; i < 3; i++) await cmd('-'); await free('zoomed out'); for (let i = 0; i < 6; i++) await cmd('+'); await free('zoomed in')
  // In full screen the Mac takes its buttons away, and the bar gets the room.
  await open('?full&still', 1366, 820); await size(1600, 900, 0); await until(p, `!document.querySelector('.lights, .lit')`, 'no free corner in full screen', 5000)
  await size(1366, 820); await until(p, `!!document.querySelector('.lights')`, 'and after it again', 5000)

  // A press on the free bar goes to the window (mac_drag.rs), one on a button doesn't. Tauri's own way stays quiet, and the page hears both.
  await open('?full&still', 1366, 820)
  await p.run((page) => {
    window.told = []; window.page = 0; window.__TAURI_INTERNALS__ = { invoke: async (what, args) => { told.push(what); if (args) window.place = args } }; new Function(page)()
    document.addEventListener('mousedown', () => told.push('Tauri')); document.addEventListener('mousedown', () => { window.page++ }, true)
  }, PAGE)
  const press = async (x, y, clickCount = 1) => { for (const type of ['mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount }); await wait(50); return p.run(`(() => { const t = told.filter((x) => x !== 'title_bar'); told.length = 0; return t })()`) }
  assert.deepEqual(await press(700, 20), ['title_taken'], 'the free bar'); assert.deepEqual(await p.run('[place.x * innerWidth, place.y * innerWidth].map(Math.round)'), [700, 20], 'and where'); assert.deepEqual(await press(180, 20), ['title_taken'], 'the bar of the sidebar')
  const hide = await p.run(`(() => { const r = [...document.querySelectorAll('.side-t button')].at(-1).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
  assert.deepEqual(await press(...hide), ['Tauri'], 'a button of the bar'); assert.equal(await p.run('window.page'), 3, 'the page heard every press')
  // In a window behind another one it only looks what is there.
  const behind = (x, y) => p.run(([x, y]) => { told.length = 0; dispatchEvent(new CustomEvent('savrion:behind', { detail: [x / innerWidth, y / innerWidth] })); return told.splice(0) }, [x, y])
  assert.deepEqual(await behind(700, 20), ['title_taken'], 'behind, the free bar'); assert.deepEqual(await behind(...await p.run(`(() => { const r = [...document.querySelectorAll('.title button')].find((b) => b.checkVisibility()).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)), [], 'behind, a button'); assert.deepEqual(await behind(700, 400), [], 'behind, the page'); assert.equal(await p.run('window.page'), 3, 'and the page heard no press')
  await press(700, 20); assert.deepEqual(await press(700, 20, 2), ['Tauri', 'title_pressed'], 'and a double click is its own thing')

  await as('Win32'); await open('?full&still', 1366, 820)
  assert.equal(await p.run(`document.querySelectorAll('.lights, .lit').length`), 0, 'Windows has no free corner'); assert.equal(await p.run(`[...document.querySelectorAll('.win')].filter((e) => e.checkVisibility()).length`), 3, 'and its own three buttons')
  assert.deepEqual(p.errors, [])
  console.log('The corner of a Mac is free on every screen, and Windows is as it was')
})
