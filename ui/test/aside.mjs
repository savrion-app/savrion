// What the agent thinks you say next, grey in the empty box.
// --shots <folder> also saves pictures, dark and light.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, at = process.argv.indexOf('--shots'), shots = at > 0 ? process.argv[at + 1] : null
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
n = (s) => p.run(`document.querySelectorAll(${str(s)}).length`)
  const box = () => p.run(`document.querySelector('.dock .box textarea').value`)
  const find = (s, t) => `[...document.querySelectorAll(${str(s)})].find((e) => e.checkVisibility() && (e.ariaLabel || e.innerText || '').trim().startsWith(${str(t)}))`
  const click = async (s, t = '') => {
    await until(p, find(s, t), `${s} ${t}`); await wait(350)
    const [x, y] = await p.run(`(() => { const r = ${find(s, t)}.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: 1 })
  }
  const key = async (k, code = 0, t) => { for (const type of ['keyDown', 'keyUp']) await p.cdp('Input.dispatchKeyEvent', { type, key: k, code: k, windowsVirtualKeyCode: code, ...(type === 'keyDown' && t ? { text: t } : {}) }) }
  const type = (t) => p.cdp('Input.insertText', { text: t })
  const shot = async (name) => { if (!shots) return; await wait(500); writeFileSync(join(shots, name + '.png'), Buffer.from((await p.cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64')) }
  const scheme = (v) => p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: v }] })
  // Every part runs, also after one that failed, and a failure leaves a picture.
  let bad = 0
  const part = async (name, f) => {
    try { await f(); assert.deepEqual(p.errors, []); console.log(`ok  ${name}`) }
    catch (e) { bad++; p.errors.length = 0; console.log(`NOT ok  ${name}\n${e.stack.split('\n').slice(0, 6).join('\n')}`); await shot(`failed-${bad}`).catch(() => {}) }
  }
  const row = (t) => `[...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(${str(t)}))`
  const toChat = async (t) => { await until(p, row(t), t); await p.run(`${row(t)}.click()`); await until(p, `document.querySelector('.dock .box textarea')`, 'the box') }
  const title = 'Where do we round', open = async (q = '') => {
    await p.size(1440, 900); await p.open(`?full&still${q}`); await p.run(() => { window.asked = []; window.heard = (r) => window.asked.push(r) })
    await toChat(title); await wait(300)
  }
  const sent = () => p.run(`window.asked.filter((r) => r.cmd === 'task.send').length`)

  // ---------- what the agent thinks you say next
  await part('a suggested next message', async () => {
  await scheme('dark'); await open('&guess')
  const guess = 'Now add a test for the empty cart'
  await until(p, `document.querySelector('.offer')?.innerText.startsWith(${str(guess)})`, 'the suggestion'); await shot('suggest-dark')
  assert.equal(await box(), '', 'it isn’t in the box'); assert.equal(await sent(), 0)
  await key('Enter', 13, '\r'); await wait(150); assert.equal(await sent(), 0, 'Enter in the empty box doesn’t send it')
  await key('Tab', 9); await until(p, `document.querySelector('.dock .box textarea').value === ${str(guess)}`, 'Tab puts it in the box'); assert.equal(await n('.offer'), 0); assert.equal(await sent(), 0, 'and nothing sends it')
  await scheme('light'); await open('&guess'); await until(p, `document.querySelector('.offer')`, 'again'); await shot('suggest-light')
  await click('.offer'); await until(p, `document.querySelector('.dock .box textarea').value === ${str(guess)}`, 'a click does the same'); assert.equal(await sent(), 0)
  await open('&guess'); await until(p, `document.querySelector('.offer')`, 'again'); await type('N'); await until(p, `!document.querySelector('.offer')`, 'typing takes it away')
  await key('Backspace', 8); await wait(200); assert.equal(await box(), ''); assert.equal(await n('.offer'), 0, 'and it stays away')
  await open('&guess&long'); await until(p, `document.querySelector('.offer')`, 'a long one')
  assert.ok(await p.run(`(() => { const o = document.querySelector('.offer').getBoundingClientRect(), b = document.querySelector('.box-f').getBoundingClientRect(); return o.right <= b.right && o.height < 40 })()`), 'a long one stays in its line')
  await open(); assert.equal(await n('.offer'), 0, 'nothing is made up')
  })

  // The switch is there once one came, and turns it off.
  await part('the two switches', async () => {
  const settings = async () => { await click('.side-b .nav', 'Settings'); await click('.side-l .nav', 'General'); await until(p, `document.querySelector('[role=switch][aria-label="Stay awake while an agent works"]')`, 'General'); await wait(300) }
  await settings(); assert.equal(await n('[role=switch][aria-label="Show a suggested next message"]'), 0)
  await open('&guess'); await until(p, `document.querySelector('.offer')`, 'one more'); await settings()
  await click('[role=switch][aria-label="Show a suggested next message"]'); await wait(200); await key('Escape', 27); await until(p, `document.querySelector('.dock .box textarea')`, 'back in the chat'); assert.equal(await n('.offer'), 0, 'switched off')
  })

  if (bad) process.exitCode = 1
})
