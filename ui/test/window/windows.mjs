// Chats in windows of their own, in the real app (off screen, with the test agent): `node test/window/windows.mjs`.
// The windows have the place -6000,60 too, take no focus, and nothing of them comes on the screen.
import assert from 'node:assert/strict'
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { cdp, sleep, withWindow } from './kit.mjs'

const SHOTS = process.env.SHOTS; if (SHOTS) mkdirSync(SHOTS, { recursive: true })
const str = JSON.stringify
await withWindow((u) => `<!doctype html><title>Page</title><h1>A page ${u.pathname}</h1>`, async (w) => {
  const { data } = w; let { main } = w; const port = () => +readFileSync(join(data, 'webview/EBWebView/DevToolsActivePort'), 'utf8').split('\n')[0]
  // A page that is only just beginning can change its program, and then never answers the first one who asked.
  const chatPage = async (id) => { for (let n = 0; ; n++) { const p = await cdp(port, (t) => t.url.includes('?chat=' + id)); if (n < 5 && !(await Promise.race([p.run('1').catch(() => 0), sleep(1500).then(() => 0)]))) { p.close(); continue } await p.send('Emulation.setFocusEmulationEnabled', { enabled: true }); await p.until(`document.querySelector('.box textarea')`, 'the box in its own window'); return p } }
  const pages = async () => (await (await fetch(`http://127.0.0.1:${port()}/json`)).json()).filter((t) => t.type === 'page').map((t) => t.url)
  const key = async (p, key, m = {}) => { const modifiers = (m.alt ? 1 : 0) + (m.ctrl ? 2 : 0) + (m.shift ? 8 : 0), k = { key, modifiers, windowsVirtualKeyCode: key === 'Enter' ? 13 : key.toUpperCase().charCodeAt(0), text: key === 'Enter' ? '\r' : undefined }; const down = p.send('Input.dispatchKeyEvent', { type: 'keyDown', ...k }).catch(() => {}); p.send('Input.dispatchKeyEvent', { type: 'keyUp', ...k, text: undefined }).catch(() => {}); /* A key can close its own window, and then nobody answers. */ await Promise.race([down, sleep(400)]) }
  const type = async (p, text) => { await p.run(`document.querySelector('.box textarea, textarea').focus()`); await p.send('Input.insertText', { text }) }
  const say = async (p, text) => { await type(p, text); await key(p, 'Enter') }
  const box = (p) => p.run(`document.querySelector('.box textarea')?.value`)
  const events = () => { const dir = join(data, 'chats'); return existsSync(dir) ? readdirSync(dir).flatMap((c) => { try { return readFileSync(join(dir, c, 'events.jsonl'), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)) } catch { return [] } }) : [] }
  const title = (p) => p.run(`document.querySelector('.title h1')?.innerText`), kept = () => JSON.parse(readFileSync(join(data, 'windows.json'), 'utf8'))
  const wait = async (f, what, ms = 15_000) => { for (const t = Date.now(); ; await sleep(40)) { const v = await f(); if (v) return v; if (Date.now() - t > ms) throw new Error('Waited too long for: ' + what) } }
  const closed = (id) => wait(async () => !(await pages()).some((u) => u.includes('?chat=' + id)), 'the window is gone')
  const shot = async (p, name) => { if (SHOTS) writeFileSync(join(SHOTS, name + '.png'), Buffer.from((await p.send('Page.captureScreenshot', { format: 'png' })).result.data, 'base64')) }

  // ---------- two chats
  const start = async (text) => { await key(main, 'n', { ctrl: true }); await main.until(`!document.querySelector('.title h1') && document.querySelector('textarea')`, 'the start'); await say(main, text); await main.until(`document.querySelector('.title h1') && document.querySelector('.nav.task.on')`, 'the chat'); return main.run(`document.querySelector('.nav.task.on').dataset.key`) }
  const A = await start('say the first one'), B = await start('say the second one'); assert.notEqual(A, B)
  await sleep(2500); const one = w.memory('webview')

  // ---------- out: with what isn't sent yet, and only once
  await type(main, 'half a thought'); let t = Date.now(); await key(main, 'n', { ctrl: true, shift: true }); let b = await chatPage(B); await b.until(`document.querySelector('.r-me, .bubble')`, 'the chat in it'); const ms = Date.now() - t
  assert.equal(await box(b), 'half a thought'); assert.notEqual(await main.run(`document.querySelector('.nav.task.on')?.dataset.key`), B, 'the main window shows something else')
  await sleep(3000); const two = w.memory('webview'); console.log(`its own window: ${ms} ms, memory ${str(one)} -> ${str(two)}, ${two.mb - one.mb} MB more`)
  assert.ok(two.processes <= one.processes + 1, 'the same programs of WebView2')
  await main.run(`document.querySelector('[data-key="${B}"]').click()`); await sleep(400); assert.equal((await pages()).filter((u) => u.includes('chat=')).length, 1); assert.match(w.outside(), /front chat-1/)
  const heads = await b.run(`[!!document.querySelector('.side'), document.title]`); assert.equal(heads[0], false); await shot(b, 'own')
  // It has no way to things that the main window doesn't have, and a name that is no task opens nothing.
  for (const bad of ['../x', 'a b', '']) await assert.rejects(b.run(`window.__TAURI_INTERNALS__.invoke('windows', { what: { do: 'open', task: ${str(bad)} } })`))
  await assert.rejects(b.run(`window.__TAURI_INTERNALS__.invoke('plugin:window|create', { options: {} })`)); await assert.rejects(b.run(`window.__TAURI_INTERNALS__.invoke('plugin:window|destroy', { label: 'main' })`))

  // Out of sight it draws nothing. (The kit says that the page has the focus, so it looks at the frames themselves.)
  await b.send('Emulation.setFocusEmulationEnabled', { enabled: false }); const frames = () => b.run(`new Promise((r) => { let n = 0; const f = () => { n++; requestAnimationFrame(f) }; requestAnimationFrame(f); setTimeout(() => r(n), 1200) })`)
  const seenFrames = await frames(); await b.run(`window.__TAURI_INTERNALS__.invoke('plugin:window|minimize', { label: window.__TAURI_INTERNALS__.metadata.currentWindow.label })`); await sleep(700); const hiddenFrames = await frames(), state = await b.run('document.visibilityState')
  console.log(`frames in 1.2 s: ${seenFrames} in sight, ${hiddenFrames} minimised (${state})`); assert.ok(seenFrames > 10); assert.ok(hiddenFrames <= 2); assert.equal(state, 'hidden')
  await main.run(`document.querySelector('[data-key="${B}"]').click()`); await b.until(`document.visibilityState === 'visible'`, 'it comes back by a click in the sidebar'); await b.send('Emulation.setFocusEmulationEnabled', { enabled: true })

  // ---------- a message goes once, also when both windows listen
  await b.run(`(() => { const t = document.querySelector('.box textarea'); t.select() })()`); await say(b, 'say from its own window'); await wait(() => events().some((e) => e.type === 'message.user' && e.data.text === 'say from its own window'), 'the message'); await sleep(1500)
  assert.equal(events().filter((e) => e.type === 'message.user' && e.data.text === 'say from its own window').length, 1)
  // ---------- closing never stops an agent, and what was typed is in the box when the chat opens here
  await say(b, 'long'); await sleep(500); await type(b, 'left behind'); await key(b, 'w', { ctrl: true }); await closed(B)
  assert.equal(events().some((e) => e.type === 'turn.stopped'), false); await main.run(`document.querySelector('[data-key="${B}"]').click()`); await main.until(`document.querySelector('.title h1') && document.querySelector('.box textarea')?.value === 'left behind'`, 'what was typed')
  // And back by its key, with what was typed.
  await key(main, 'n', { ctrl: true, shift: true }); b = await chatPage(B); await type(b, ' and more'); await key(b, 'n', { ctrl: true, shift: true }); await closed(B)
  await main.until(`document.querySelector('.nav.task.on')?.dataset.key === ${str(B)} && document.querySelector('.box textarea')?.value === 'left behind and more'`, 'back with its words')

  // ---------- the page in the browser tab goes along
  // Both in windows, narrow and on top, and then Savrion starts again.
  await key(main, 'n', { ctrl: true, shift: true }); b = await chatPage(B); await main.run(`document.querySelector('[data-key="${A}"]').click()`); await sleep(300); await key(main, 'n', { ctrl: true, shift: true }); const a = await chatPage(A)
  const ask = (p, what) => p.run(`window.__TAURI_INTERNALS__.invoke('windows', { what: ${str(what)} })`)
  await ask(a, { do: 'narrow', on: true }); await a.until(`innerWidth >= 478 && innerWidth <= 482`, 'narrow'); await ask(a, { do: 'top', on: true }); await wait(() => kept().some((x) => x.task === A && x.top && x.wide > 600), 'kept'); await shot(a, 'narrow')
  assert.deepEqual(kept().map((x) => x.task).sort(), [A, B].sort()); await ask(a, { do: 'narrow', on: false }); await a.until(`innerWidth > 600`, 'wide again')
  // ---------- two windows answer the same question at the same moment: the first one counts
  await key(main, 'n', { ctrl: true }); await sleep(300); const D = await start('question please'); await key(main, 'n', { ctrl: true, shift: true }); const d = await chatPage(D)
  const q = await wait(() => events().find((e) => e.type === 'question.asked'), 'a question', 40_000); await d.until(`document.querySelector('.card')`, 'the question'); await sleep(900)
  const given = q.data.question.parts.map((x) => ({ answers: [x.answers[0].id], text: null }))
  await Promise.all([(async () => { for (const _ of given) await key(d, '1', { alt: true }) })(), main.run(`window.__TAURI_INTERNALS__.invoke('send', { m: JSON.stringify({ id: 900001, cmd: 'task.answer', args: { task: ${str(D)}, question: ${str(q.data.question.id)}, given: ${str(given)} } }) })`)])
  await wait(() => events().some((e) => e.type === 'question.answered'), 'the answer'); await sleep(800); assert.equal(events().filter((e) => e.type === 'question.answered' && e.data.question === q.data.question.id).length, 1)
  const told = w.outside().split('\n').filter((l) => l.startsWith('tell') && l.includes(D)); assert.equal(new Set(told).size, told.length, 'one notification for each thing')

  // ---------- a page in the browser tab goes along with its chat
  const web = (p, what) => p.run(`window.__TAURI_INTERNALS__.invoke('browser', { task: ${str(D)}, project: 'p', what: ${str(what)} })`)
  await web(d, { do: 'open', url: w.at + '/along', path: null, at: { x: 420, y: 80, width: 400, height: 500 } }); const page = await w.page((t) => t.url.includes('/along')); await page.until(`document.querySelector('h1')`, 'the page'); await page.run('window.mark = 7'); await sleep(400); assert.equal(await page.run('window.mark'), 7, 'before'); if (SHOTS) w.shot(join(SHOTS, 'web.png'))
  for (const n of ['__TAURI_INTERNALS__', '__TAURI__', 'ipc']) assert.equal(await page.run(`typeof window[${str(n)}]`), 'undefined', 'a page has nothing of ours')
  // The agent uses the page of a chat in its own window, also while a newer window is open.
  await say(d, 'page: ' + str({ do: 'read' })); const used = await wait(() => events().find((e) => e.type === 'step.done' && e.data.step.kind === 'page'), 'the agent reads the page', 60_000); assert.ok(used.data.ok, str(used.data)); assert.match(used.data.output, /A page/)
  await type(d, 'x'); await key(d, 'n', { ctrl: true, shift: true }); await closed(D); await main.until(`document.querySelector('.nav.task.on')?.dataset.key === ${str(D)}`, 'back'); assert.equal((await web(main, { do: 'now' }))?.url, w.at + '/along'); assert.equal(await page.run('window.mark'), 7, 'the same page, not a new one'); page.close()

  // ---------- after a restart
  await type(b, ' still here'); await sleep(700); assert.deepEqual(main.errors, []); assert.deepEqual(b.errors, []); assert.deepEqual(d.errors, [])
  const was = kept(); main = await w.again(); b = await chatPage(B); const a2 = await chatPage(A); assert.deepEqual(kept().map((x) => x.task), was.map((x) => x.task)); await b.until(`document.querySelector('.r-me, .bubble')`, 'the chat'); assert.match(await box(b), / still here/)
  await main.until(`document.querySelectorAll('[aria-label="In its own window"]').length === 2`, 'the sidebar says so'); assert.ok(kept().find((x) => x.task === A).top, 'it stays on top')
  // Next to the main chat.
  await main.run(`document.querySelector('[data-key="${D}"]').click()`); await main.until(`document.querySelector('.box textarea')`, 'a chat'); await ask(a2, { do: 'leave', then: 'beside' }); await closed(A); await main.until(`document.querySelectorAll('.col').length === 2`, 'next to each other'); await main.until(`document.querySelectorAll('[data-col-x]').length === 2`, 'a way to close each side'); await shot(main, 'beside')
  // All of them hidden in a moment: nothing keeps drawing. And a chat that is deleted closes its window.
  await main.run(`window.__TAURI_INTERNALS__.invoke('send', { m: JSON.stringify({ id: 900002, cmd: 'task.delete', args: { task: ${str(B)} } }) })`); await closed(B); await main.until(`document.body.innerText.includes('is deleted')`, 'it says so'); assert.deepEqual(main.errors, [])
})
console.log('Good: chats in windows of their own')
