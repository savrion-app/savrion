// What the agent thinks you say next, grey in the empty box, and questions on the side.
// --shots <folder> also saves pictures, dark and light.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, at = process.argv.indexOf('--shots'), shots = at > 0 ? process.argv[at + 1] : null
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const text = (s) => p.run(`document.querySelector(${str(s)})?.innerText ?? ''`), n = (s) => p.run(`document.querySelectorAll(${str(s)}).length`)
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
  const side = async (words) => { await p.run(() => document.querySelector('.dock .box textarea').focus()); await type(words); await click('#pmt [role=option]', 'Ask on the side') }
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
  const goes = '[role=switch][aria-label="Go on with work after a restart"]', state = (s) => p.run(`document.querySelector(${str(s)}).ariaChecked`)
  assert.equal(await state(goes), 'false', 'off until you want it'); await click(goes); await until(p, `document.querySelector(${str(goes)}).ariaChecked === 'true'`, 'on')
  assert.ok(await p.run(`window.asked.some((r) => r.cmd === 'again.set' && r.args.on)`)); await shot('restart-setting-light')
  await open('&guess'); await until(p, `document.querySelector('.offer')`, 'one more'); await settings()
  await click('[role=switch][aria-label="Show a suggested next message"]'); await wait(200); await key('Escape', 27); await until(p, `document.querySelector('.dock .box textarea')`, 'back in the chat'); assert.equal(await n('.offer'), 0, 'switched off')
  })

  // ---------- on the side
  await part('asked, asked on, and put in the chat', async () => {
  for (const mode of ['dark', 'light']) {
    await scheme(mode); await open()
    await side('/btw'); await until(p, `document.querySelector('.as-all')`, 'the questions on the side'); await until(p, `document.activeElement?.closest('.as-b')`, 'you can type at once')
    assert.equal(await box(), '', 'the command is gone from the box'); if (mode === 'dark') await shot('aside-empty-dark')
    await type('Why did the coupon count twice?'); await key('Enter', 13, '\r')
    await until(p, `document.querySelector('.as-w')?.innerText.includes('src/cart.js')`, 'what it reads'); assert.equal(await p.run(`document.querySelector('.as-b [aria-label^=Stop]') !== null`), true)
    await until(p, `document.querySelector('.as-f')`, 'the answer'); assert.ok((await text('.as-a')).includes('ran twice')); assert.equal(await sent(), 0, 'the chat doesn’t hear of it'); assert.ok(!(await text('.chat-mid')).includes('coupon count twice'))
    await type('Is that slower?'); await key('Enter', 13, '\r'); await until(p, `document.querySelectorAll('.as-f').length === 2`, 'the second'); await shot(`aside-${mode}`)
    const asked = await p.run(`window.asked.filter((r) => r.cmd === 'aside.ask').map((r) => r.args.before.length)`); assert.deepEqual(asked, [0, 1], 'what was asked before goes along')
  }
  await click('.as-f .b', 'Put it in the chat'); await until(p, `document.querySelector('.dock .box-f').innerText.includes('Asked on the side')`, 'above the message box'); assert.equal(await sent(), 0, 'you send it yourself')
  // While one is answered the next waits in the field, and what was used makes nothing unread.
  await p.run(() => document.querySelector('.as-b textarea').focus()); await type('And now?'); await key('Enter', 13, '\r'); await until(p, `document.querySelector('.as-b [aria-label^=Stop]')`, 'busy')
  await toChat('Old price table'); await wait(2600)
  assert.equal(await p.run((t) => !![...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).querySelector('.new'), title), false, 'not unread')
  await toChat(title); await until(p, `document.querySelectorAll('.as-f').length === 3`, 'the answer came meanwhile')
  await click('.as-all .b', 'Close'); await until(p, `!document.querySelector('.as-all')`, 'closed')
  })

  // With the question behind the command it is asked at once. Stop ends it, and so does a problem: then you can ask again.
  await part('stop, a problem and a small window', async () => {
  await open('&asidefails'); await side('/btw why twice?')
  await until(p, `document.querySelector('.as-w')?.innerText.includes('stopped before it answered')`, 'what went wrong'); assert.equal(await box(), '')
  await click('.as-f .b', 'Ask again'); await click('.as-b .b', 'Stop'); await until(p, `document.querySelector('.as-w')?.innerText.includes('You stopped this')`, 'stopped')
  // Asked behind the command while another one is busy: it stays in the field below, and isn't lost.
  await click('.as-f .b', 'Ask again'); await side('/btw and this?')
  await until(p, `document.querySelector('.as-b textarea').value === 'and this?'`, 'the next question waits')
  // A small window: it lies over the chat, inside the window.
  await p.size(700, 560); await wait(400); if (!await n('.as-all')) { await side('/side') }
  await until(p, `document.querySelector('.as-all')`, 'in a small window'); await wait(400)
  await until(p, `(() => { const r = document.querySelector('.as-b')?.getBoundingClientRect(); return !!r && r.right <= innerWidth && r.bottom <= innerHeight && r.width > 200 })()`, 'all of it inside the window'); await shot('aside-small')
  })

  // Where the panel lies over the chat you type in the question too. Once the words stayed in the chat behind it, and Enter sent them there.
  for (const [where, w, h, two] of [['a small window', 1050, 700], ['two chats next to each other', 1400, 860, true]]) for (const [how, go] of [
    ['the command', async (own) => { await p.run(`${own('.dock .box textarea')}.focus()`); await type('/btw'); await click('#pmt [role=option]', 'Ask on the side') }],
    ['the menu', async (own) => { await until(p, own('[aria-haspopup=menu][aria-label^=More], [aria-haspopup=menu][title^=More]'), 'the three dots'); await p.run(`${own('[aria-haspopup=menu][aria-label^=More], [aria-haspopup=menu][title^=More]')}.click()`); await click('[role=menuitem]', 'Ask on the side') }],
  ]) await part(`on the side in ${where}, by ${how}`, async () => {
    await open(); const own = (s) => `[...document.querySelectorAll(${str(s)})].find((e) => e.checkVisibility() && !e.closest('.side')${two ? ` && e.closest('.col.on')` : ''})`
    if (two) {
      await toChat('Faster photo upload'); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 150, clientY: 450 })), title)
      await click('[role=menuitem]', 'Open beside'); await until(p, `document.querySelectorAll('.col .dock .box textarea').length === 2`, 'two chats')
    }
    await p.size(w, h); await wait(500); await go(own); await until(p, `document.querySelector('.panel.over .as-all')`, 'over the chat'); await wait(600)
    await type('Why twice?'); await wait(150)
    assert.equal(await p.run(`document.querySelector('.as-b textarea').value`), 'Why twice?', 'the words are in the question'); assert.equal(await p.run(`${own('.dock .box textarea')}.value`), '', 'and not in the chat')
    await key('Enter', 13, '\r'); await until(p, `document.querySelector('.as-f')`, 'the answer'); assert.equal(await sent(), 0, 'the chat doesn’t hear of it')
    assert.deepEqual(await p.run(`window.asked.filter((r) => r.cmd === 'aside.ask').map((r) => r.args.text)`), ['Why twice?'])
  })
  if (bad) process.exitCode = 1
})
