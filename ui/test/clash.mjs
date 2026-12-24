// Work that doesn't fit together anymore, with the real mouse and the real keys of Edge: a task and main, a pull request, two tasks, and
// what is new on GitHub for your own folder. The recording answers; `window.said` has what the window asked the engine.
// Run one part with: node test/clash.mjs pair      Pictures too: SHOTS=<folder> node test/clash.mjs
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify, shots = process.env.SHOTS
await withEdge(async (p) => {
  const has = (t) => `document.body.innerText.includes(${str(t)})`, sees = (t, ms) => until(p, has(t), t, ms), gone = (t, ms) => until(p, `!${has(t)}`, 'not: ' + t, ms), there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms)
  const text = (s, i = 0) => p.run(`[...document.querySelectorAll(${str(s)})].at(${i})?.innerText.replace(/\\s+/g, ' ').trim() ?? null`)
  // SLOW=0.2: everything that glides takes five times as long, as on a computer that has too much to do.
  if (process.env.SLOW) { await p.cdp('Animation.enable'); await p.cdp('Animation.setPlaybackRate', { playbackRate: +process.env.SLOW }) }
  /// Presses it once it stands still: a row that opens takes its button along, and on a busy computer that lasts longer than any wait here.
  const click = async (s, i = 0) => {
    const at = () => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].at(${i}); if (!e) throw new Error('Not there: ' + ${str(s)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
    const glides = () => p.run(`document.getAnimations().some((a) => (a.pending || a.playState === 'running') && Number.isFinite(a.effect.getComputedTiming().endTime))`)
    let [x, y] = await at(); for (let n = 0, still = false; n < 60 && !still; n++) { const busy = await glides(); await wait(60); await p.run('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok())))'); const [a, b] = await at(); still = !busy && a === x && b === y; [x, y] = [a, b] }
    const send = (type, more) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1, ...more })
    await send('mouseMoved', { button: 'none' }); await send('mousePressed'); await send('mouseReleased'); await wait(80)
  }
  const press = async (t, s = 'main, .dialog, .menu') => { const q = `[...document.querySelectorAll(${str(s)})].flatMap((e) => [...e.querySelectorAll('button')]).findIndex((b) => b.offsetParent && b.innerText.trim().startsWith(${str(t)}))`; await until(p, `${q} >= 0`, `the button ${t}`); await wait(60); await p.run(`(() => { const b = [...document.querySelectorAll(${str(s)})].flatMap((e) => [...e.querySelectorAll('button')]).find((b) => b.offsetParent && b.innerText.trim().startsWith(${str(t)})); b.setAttribute('data-press', '') })()`); await click('[data-press]'); await p.run(`document.querySelector('[data-press]')?.removeAttribute('data-press')`) }
  const asked = (cmd) => p.run(`window.said.filter((r) => r.cmd === ${str(cmd)})`)
  const open = async (q, [w, h] = [1440, 900], scheme = 'dark') => { await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await p.size(w, h); await p.open(q); await there('.app > main'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'the screens'); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }) }
  const side = async () => { if (!(await p.run(`!!document.querySelector('.side')`))) { await p.run(`document.querySelector('.show-side').click()`); await there('.side') } }
  const toTask = async (t) => { await side(); await until(p, `[...document.querySelectorAll('.nav.task')].some((x) => x.title.startsWith(${str(t)}))`, t); await p.run(`(() => { const b = [...document.querySelectorAll('.nav.task')].find((x) => x.title.startsWith(${str(t)})); b.click() })()`); await until(p, `document.querySelector('.chat .box') || document.querySelector('.review .bar')`, 'the task'); await wait(300); if (!(await p.run(`!!document.querySelector('.chat .box')`))) { await p.run(`[...document.querySelectorAll('.review .bar .b')].find((b) => /^Chat/.test(b.innerText.trim() || b.getAttribute('aria-label'))).click()`); await there('.chat .box') } }
  const shot = async (name) => { if (shots) { await wait(500); writeFileSync(join(shots, name + '.png'), Buffer.from((await p.cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64')) } }
  const part = async (name, f) => { if (only && only !== name) return; const t = Date.now(); await f(); assert.deepEqual(p.errors, [], name); console.log(`${name}: good, ${Math.round((Date.now() - t) / 100) / 10} s`) }

  await part('main', async () => {
    await open('?full&clash&speed=4'); await toTask('Fix double'); await sees('Let Claude combine both changes?')
    const card = await text('.card'); assert.match(card, /Mira, on main Wait longer before every retry/); assert.match(card, /payments\/ retry\.ts both changed the same lines/); assert.equal(await p.run(`!!document.querySelector('.cl-f button[aria-label="payments/retry.ts"]')`), true); assert.match(card, /old-keys\.ts main deleted it, this task changed it/); assert.match(card, /pnpm-lock\.yaml made again/)
    // Nothing can be merged now, not with the keys either.
    assert.equal(await p.run(`[...document.querySelectorAll('.b')].filter((b) => b.offsetParent && /^Merge/.test(b.innerText)).length`), 0)
    await p.key('M', { ctrl: true, shift: true }); await wait(150); assert.deepEqual(await asked('task.merge'), [])
    await press('Details', '.card'); await sees('The bank blocks us for a minute'); await wait(700)
    await press('Let Claude combine them', '.card'); await sees('Putting 3 files together with main'); assert.deepEqual((await asked('task.solve')).map((r) => r.args.text), [null])
    await sees('It fits on main again', 9000); const done = await text('.card'); assert.match(done, /Put together.*every order keeps its own key/); assert.match(done, /As in main It stays deleted/); assert.match(done, /Nothing is merged yet/)
    assert.equal(await p.run(`[...document.querySelectorAll('.b')].filter((b) => b.offsetParent && /^Merge/.test(b.innerText)).length`), 1, 'one Merge')
    assert.deepEqual(await asked('task.merge'), [], 'nothing merges by itself')
    // Back, and then with your own words.
    await press('Put it back', '.card'); await sees('Let Claude combine both changes?'); await wait(700); await press('Say how', '.card'); await p.type('Keep the waiting of Mira'); await p.key('Enter'); await sees('Putting 3 files')
    assert.equal((await asked('task.solve')).at(-1).args.text, 'Keep the waiting of Mira'); await sees('It fits on main again', 9000); await until(p, `[...document.querySelectorAll('.b.to-main')].some((b) => b.getAttribute('aria-disabled') !== 'true')`, 'Merge')
    await p.run(`document.querySelector('.b.to-main').click()`); await sees('Nothing is merged yet'); await press('Undo', '.app'); await sees('It fits on main again'); /* After Undo it rests at first, see second-press.mjs. */ await wait(700); await p.run(`document.querySelector('.b.to-main').click()`); await press('Merge now', '.app'); await sees('Go on here whenever you like')
  })
  await part('left', async () => {
    await open('?full&clash&unfinished&speed=4'); await toTask('Fix double'); await sees('Let Claude combine both'); await wait(700); await p.key('1', { alt: true }); await sees('Not everything is put together yet', 9000)
    assert.match(await text('.card'), /Two places still have both versions/); await wait(700); await press('Let Claude finish it', '.card'); await sees('It fits on main again', 9000)
    // Beside the changes the button says why there is no merge, and brings you to the card.
    await open('?full&clash&still'); await toTask('Fix double'); await press('Read the changes', '.app'); await there('.review .bar .b.pri'); assert.equal(await text('.review .bar .b.pri'), 'Clashes with main'); await click('.review .bar .b.pri'); await sees('Let Claude combine both changes?')
  })
  await part('stop', async () => {
    await open('?full&clash&speed=2'); await toTask('Fix double'); await sees('Let Claude combine both'); await wait(700); await press('Let Claude combine them', '.card'); await sees('Putting 3 files')
    await p.run(`document.activeElement.blur()`); await p.run(`[...document.querySelectorAll('.box .b, .box button')].find((b) => /^Stop/.test(b.getAttribute('aria-label') ?? '')).click()`); await sees('they aren’t put together yet'); await press('Put it back', '.strip'); await sees('Let Claude combine both')
  })
  await part('pull', async () => {
    // From a task: someone pushed to the same lines.
    await open('?full&clash&onpull&solved&still'); await toTask('Fix double'); await sees('It fits on main again'); await sees('Nothing is on GitHub yet'); await press('Push to #412', '.card'); await there('.gh-send'); assert.deepEqual(await asked('task.push'), [], 'only the page')
    // From the pull request itself, without a task.
    await open('?full&still&ghfits'); await side(); await p.run(`document.querySelectorAll('.side > .nav')[2].click()`); await there('.views button'); await click('.views button', 1); await sees('Clashes with main'); assert.ok(!(await p.run(has('on GitHub, or with Git'))))
    await p.run(`[...document.querySelectorAll('.ov-line')].find((b) => b.innerText.includes('Clashes with main'))?.click()`); await wait(500); await press('Let Claude solve it'); await there('.gh-s'); assert.match(await text('.gh-s'), /Solve the clash in #/); await wait(300); await p.run(`document.querySelector('.gh-s .box textarea').focus()`); await p.key('Enter'); await there('[data-chat]'); const [t] = await asked('github.task'); assert.equal(t.args.solve, true)
  })
  await part('pair', async () => {
    await open('?full&pair&still'); await there('.side .cl-nav[title]'); assert.match(await text('.side .cl-nav'), /^Both change the same lines$/); assert.match(await p.run(`document.querySelector('.side .cl-nav').title`), /Fix double[\s\S]*Upgrade to Vite 8/)
    // Both tasks stand right under it, moved in.
    assert.deepEqual(await p.run(`[...document.querySelectorAll('.side-l [data-line]')].slice(1, 4).map((l) => l.dataset.line + (l.querySelector('.sub') ? ' sub' : ''))`), ['clash', 'task sub', 'task sub']); await click('.side .cl-nav'); await sees('Which of these goes first?'); assert.equal(await p.run(`document.querySelectorAll('.cl-q').length`), 1, 'one question')
    await wait(500); await press('Something else', '.cl-q'); await p.type('Split the file in two'); await p.key('Enter'); await sees('You told both agents'); assert.deepEqual((await asked('clash.answer')).map((r) => [r.args.first, r.args.text]), [[null, 'Split the file in two']])
    await wait(400); await press('Fix double', '.cl-q .acts'); await sees('goes first'); assert.deepEqual(await asked('task.merge'), [], 'nothing merges by itself'); assert.equal(await p.run(`document.querySelectorAll('.side .cl-nav').length`), 0)
    await wait(500); await press('Change', '.cl-p'); await sees('Which of these goes first?')
  })
  await part('folder', async () => {
    const more = '.side-l h2 [aria-label^="More for tidepool"]'
    const get = async () => { await side(); await there(more); await p.run(`document.querySelector(${str(more)}).click()`); await press('Get what’s new', '.menu') }
    await open('?full&still'); await get(); await sees('3 commits from origin/main are in your folder now')
    await open('?full&still&newclash'); await get(); await there('.dialog'); assert.match(await text('.dialog'), /Nothing changed in your folder.*retry\.ts.*profile\.tsx.*try again/i); await shot('folder'); await press('Close', '.dialog')
  })
  if (shots && (!only || only === 'shots')) for (const scheme of ['dark', 'light']) for (const [w, h] of [[1440, 900], [1000, 700], [480, 720]]) {
    const at = `${w}-${scheme}`
    await open('?full&clash&still', [w, h], scheme); await toTask('Fix double'); await sees('Let Claude combine'); await shot(`found-${at}`)
    await open('?full&clash&solved&still', [w, h], scheme); await toTask('Fix double'); await sees('It fits on main'); await shot(`solved-${at}`)
    await open('?full&pair&still', [w, h], scheme); await side(); await there('.side .cl-nav'); await click('.side .cl-nav'); await sees('Which of these'); await p.key('Escape'); await shot(`pair-${at}`)
  }
})
