// The small everyday things of a chat, with the real mouse and keys of Edge on the recording: saving and copying a whole chat,
// editing an earlier message, opening a closed chat again, Ctrl 1 to 9, favourite models and what Enter does while an agent works.
// One part: node test/smallchat.mjs save      Pictures too: SHOTS=<folder> node test/smallchat.mjs
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify, shots = process.env.SHOTS
await withEdge(async (p) => {
  const there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms), sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t), gone = (s) => until(p, `!document.querySelector(${str(s)})`, 'gone: ' + s)
  const click = async (s, i = 0, button = 'left') => {
    // Only once it stands still and nothing lies over it: the list and the notices may still move for a moment.
    const at = () => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].at(${i}); if (!e) throw new Error('Not there: ' + ${str(s)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2, on = document.elementFromPoint(x, y); return [x, y, !!on && (e.contains(on) || on.contains(e))] })()`)
    let was = await at(), x, y
    for (let n = 0; ; n++) { await wait(60); const now = await at(); if (now[2] && now[0] === was[0] && now[1] === was[1]) { [x, y] = now; break } assert.ok(n < 100, 'It never stands still or something covers it: ' + s); was = now }
    const send = (type, more) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button, clickCount: 1, ...more })
    await send('mouseMoved', { button: 'none' }); await send('mousePressed'); await send('mouseReleased'); await wait(80)
  }
  const press = async (t, s) => { const q = `[...document.querySelectorAll(${str(s + ' button')})].find((b) => b.offsetParent && (b.innerText.trim() || b.getAttribute('aria-label') || '').startsWith(${str(t)}))`; await until(p, q, `the button ${t}`); await p.run(`${q}.setAttribute('data-press', '')`); await click('[data-press]'); await p.run(`document.querySelector('[data-press]')?.removeAttribute('data-press')`) }
  const open = async (q = '', [w, h] = [1440, 900], scheme = 'dark', keep = false) => {
    await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await p.size(w, h); await p.open('?full&still' + q, keep); await there('.nav.task'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'the screens')
    await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r); window.clips = []; navigator.clipboard.writeText = async (t) => { window.clips.push(t) } })
  }
  const asked = (cmd) => p.run(`window.said.filter((r) => r.cmd === ${str(cmd)}).map((r) => r.args)`), title = () => p.run(`document.querySelector('.title h1')?.innerText ?? ''`)
  const tasks = () => p.run(`[...document.querySelectorAll('.side-l .nav.task')].map((b) => b.title)`)
  const toTask = async (t) => { await p.run(`[...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(${str(t)})).click()`); await until(p, `document.querySelector('.title h1')?.innerText.startsWith(${str(t)})`, t); if (!(await p.run(`!!document.querySelector('.chat .box')`))) await p.run(`[...document.querySelectorAll('.review .bar .b')].find((b) => /^Chat/.test(b.innerText.trim() || b.getAttribute('aria-label'))).click()`); await there('.chat .box'); await wait(250) }
  const menuOf = async (t) => { await p.run(`[...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(${str(t)})).setAttribute('data-menu', '')`); await click('[data-menu]', 0, 'right'); await there('.menu .mi'); await p.run(`document.querySelector('[data-menu]').removeAttribute('data-menu')`) }
  const shot = async (name) => { if (shots) { await wait(450); writeFileSync(join(shots, name + '.png'), await p.shot()) } }
  const part = async (name, f) => { if (only && only !== name) return; const t = Date.now(); try { await f() } catch (e) { console.log(name, p.errors); throw e } assert.deepEqual(p.errors, [], name); console.log(`${name}: good, ${Math.round((Date.now() - t) / 100) / 10} s`) }
  const T = 'Fix double'

  await part('save', async () => {
    // From the sidebar, also when the chat was never opened.
    await open(); await menuOf(T); await shot('save-menu-dark'); await press('Save the chat as a file', '.menu'); await sees('Saved as Fix double')
    const [f] = await p.run(`window.savedTexts`); assert.match(f.name, /^Fix double.*\.md$/); assert.match(f.text, /^# Fix double/); assert.match(f.text, /\n## You, \d+ \w+ \d{4} at \d\d:\d\d\n/); assert.match(f.text, /\n## Claude\n/); assert.doesNotMatch(f.text, /Users[\\/]|undefined|\[object/)
    await menuOf(T); await press('Copy the whole chat', '.menu'); await sees('The whole chat is copied'); assert.equal(await p.run(`window.clips.at(-1)`), f.text)
    // The same behind / in the chat.
    await toTask(T); await click('.box textarea'); await p.type('/export'); await sees('To read or share it anywhere'); await wait(150); await p.key('Enter'); await until(p, `window.savedTexts.length === 2`, 'saved with /export')
    // Changed your mind in the window to save: nothing is said.
    await open('&nosave'); await menuOf(T); await press('Save the chat as a file', '.menu'); await wait(500); assert.equal(await p.run(`document.body.innerText.includes('Saved as') || document.body.innerText.includes('Couldn’t')`), false)
  })
})
