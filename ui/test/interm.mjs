// A chat in the agent's own terminal, and back. npm run demo first. With a folder behind it: pictures.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until as untilOf, wait, withEdge } from './edge.mjs'

const until = (p, is, what) => untilOf(p, `!!(${is})`, what), shots = process.argv[2]
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const did = (t) => console.log('ok', t), item = '.menu [role^=menuitem]'
  const snap = async (name) => { if (!shots) return; for (const scheme of ['dark', 'light']) { await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await wait(700); const { data } = await p.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(shots, `${name}-${scheme}.png`), Buffer.from(data, 'base64')) } }
  const named = async (s, t) => { await until(p, `[...document.querySelectorAll(${JSON.stringify(s)})].some((b) => b.innerText.trim().startsWith(${JSON.stringify(t)}))`, t); await p.run((s, t) => [...document.querySelectorAll(s)].find((b) => b.innerText.trim().startsWith(t)).click(), s, t); await wait(150) }
  const dots = `[...document.querySelectorAll('button[aria-haspopup=menu][aria-label^="More for"]')].find((b) => !b.closest('.side'))`
  const menu = async () => { await until(p, dots, 'the three dots'); await p.run(`${dots}.click()`); await until(p, `document.querySelector('${item}')`, 'the menu') }
  // It stands behind Open in, with the other places this chat can open.
  const offers = async () => { await named(item, 'Open in'); return p.run((s) => [...document.querySelectorAll(s)].some((b) => /in the terminal|in its terminal/.test(b.innerText)), item) }
  const shut = async () => { await p.key('Escape'); await until(p, `!document.querySelector('${item}')`, 'the menu goes') }
  const screen = (t) => until(p, `[...document.querySelectorAll('.interm .xterm-accessibility-tree, .interm .xterm-rows')].some((e) => e.innerText.includes(${JSON.stringify(t)})) || (window.shownThere ?? '').includes(${JSON.stringify(t)})`, t)
  const chat = async (title, q = '') => {
    await p.open(`?full&still${q}`); await until(p, `document.querySelector('.side')`, 'the app: is SAVRION_DEMO a folder with backslashes?')
    await p.run(() => { window.calls = []; window.heard = (r) => window.calls.push(r) })
    await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith(${JSON.stringify(title)}))`, title); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), title)
    await until(p, `document.querySelector('.chat .box textarea')`, 'the chat')
  }
  await p.size(1280, 820)
  await chat('Upgrade to Vite'); await menu(); assert.equal(await offers(), false); await p.key('Escape'); await shut()
  did('a chat whose agent works doesn’t offer it')
  await chat('Where do we round')
  await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.type('half a thought')
  await menu(); await snap('menu'); assert.equal(await offers(), true); await snap('menu-open')
  await named(item, 'Claude Code, in the terminal')
  await until(p, `document.querySelector('.interm .xterm')`, 'the terminal')
  assert.equal(await p.run(() => !!document.querySelector('.chat .box textarea')), false, 'nothing can be sent from here meanwhile')
  await until(p, `document.activeElement?.closest('.interm')`, 'the keyboard is in the terminal')
  await until(p, `/asks for permission by its own rules/.test(document.querySelector('.interm-f').innerText)`, 'who asks')
  await wait(500); await p.type('Also check the last page'); await p.key('Enter'); await wait(400)
  const typed = await p.run(() => window.calls.filter((c) => c.cmd === 'term.input').map((c) => c.args.data).join(''))
  assert.match(typed, /Also check the last page\r/)
  await snap('terminal')
  did('a chat opens in its terminal, in the place of the messages')
  const line = (re) => until(p, `${re}.test(document.querySelector('.interm-f').innerText)`, String(re))
  await line(/What you say here comes back in the chat/)
  await p.type('/clear'); await p.key('Enter'); await line(/This is another chat now, and it doesn’t come back/); await snap('other')
  assert.equal(await p.run(() => /comes back in the chat/.test(document.querySelector('.interm-f').innerText)), false)
  await p.type('/resume'); await p.key('Enter'); await line(/What you say here comes back in the chat/)
  did('the line says it when another chat is open there')

  await menu(); assert.equal(await offers(), false); await p.key('Escape'); await named(item, 'Back to the chat')
  await until(p, `document.querySelector('.chat .box textarea') && !document.querySelector('.interm')`, 'the chat is back')
  await until(p, `document.activeElement === document.querySelector('.chat .box textarea')`, 'you can type at once')
  assert.equal(await p.run(() => document.querySelector('.chat .box textarea').value), 'half a thought', 'what you were writing is still there')
  did('one press goes back, and you can type at once')

  await menu(); await named(item, 'Open in'); await named(item, 'Claude Code, in the terminal'); await until(p, `document.activeElement?.closest('.interm')`, 'open again')
  await wait(400); await p.type('busy'); await p.key('Enter'); await wait(1600)
  await named('.interm-f button', 'Back to the chat'); await until(p, `/may still be working/.test(document.querySelector('.dialog, [role=dialog]')?.innerText ?? '')`, 'the question'); await snap('busy')
  await named('[role=dialog] button', 'Stay here'); assert.equal(await p.run(() => !!document.querySelector('.interm .xterm')), true)
  await named('.interm-f button', 'Back to the chat'); await named('[role=dialog] button', 'Go back')
  await until(p, `document.querySelector('.chat .box textarea')`, 'back')
  did('going back while it works asks first')

  await menu(); await named(item, 'Open in'); await named(item, 'Claude Code, in the terminal'); await until(p, `document.activeElement?.closest('.interm')`, 'open again')
  await wait(400); await p.type('break'); await p.key('Enter')
  await until(p, `/stopped, with code 3/.test(document.querySelector('.interm-f')?.innerText ?? '')`, 'why it ended'); await snap('ended')
  await named('.interm-f button', 'Back to the chat'); await until(p, `document.querySelector('.chat .box textarea')`, 'back')
  await menu(); await named(item, 'Open in'); await named(item, 'Claude Code, in the terminal'); await until(p, `document.activeElement?.closest('.interm')`, 'open again')
  await wait(400); await p.type('/exit'); await p.key('Enter'); await until(p, `document.querySelector('.chat .box textarea')`, 'back by itself')
  did('an error stays until you read it, and leaving the program goes back by itself')

  // A finished task opens on its changes. The terminal comes in the chat, so that opens too.
  await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith('Fix double'))`, 'the other task'); await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Fix double')).click())
  await until(p, `document.querySelector('.review .sect')`, 'its changes'); await wait(300); await menu(); await named(item, 'Open in'); await named(item, 'Claude Code, in the terminal')
  await until(p, `document.querySelector('.interm .xterm') && !document.querySelector('.review:not(.leaving)')`, 'the terminal, not the changes'); await named('.interm-f button', 'Back to the chat')
  await until(p, `document.querySelector('.chat .box textarea')`, 'back')
  did('from the changes it opens in sight')

  await p.size(520, 700); await menu(); await named(item, 'Open in'); await named(item, 'Claude Code, in the terminal'); await until(p, `document.querySelector('.interm .xterm')`, 'narrow'); await wait(500)
  assert.equal(await p.run(() => document.documentElement.scrollWidth <= innerWidth), true)
  const b = await p.run(() => { const r = [...document.querySelectorAll('.interm-f button')].at(-1).getBoundingClientRect(); return r.right <= innerWidth && r.bottom <= innerHeight })
  assert.equal(b, true, 'the way back is on the screen'); await snap('narrow'); await p.size(1280, 820)
  did('it fits in a narrow window')

  await chat('Rewrite the hosting'); await menu(); await named(item, 'Open in'); await named(item, 'Codex, in the terminal'); await until(p, `document.querySelector('.interm .xterm')`, 'Codex')
  await line(/This chat comes back, but not another one that you open in it/); await wait(400); await snap('codex')
  did('Codex doesn’t say which chat is open, so the line doesn’t promise it')

  await chat('Where do we round', '&nointerm'); await menu(); await named(item, 'Open in'); await named(item, 'Claude Code, in the terminal')
  await until(p, `/couldn’t come back here/.test(document.body.innerText)`, 'why not'); assert.equal(await p.run(() => !!document.querySelector('.chat .box textarea')), true)
  did('when it can’t, the chat stays and says why')
})
