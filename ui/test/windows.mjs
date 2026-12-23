// Chats next to each other and in a window of their own, with the real mouse and the real keys of Edge. What only the desktop window can
// do is in test/window/windows.mjs; here `asked` has what it was asked, and `fromWindow` says what it would say.
// Run one part with: node test/windows.mjs drag      Pictures too: SHOTS=<folder> node test/windows.mjs shots
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

let seen = []
process.on('exit', (c) => { if (c && seen.length) console.error('The page said:', seen.slice(0, 3).join('\n')) })
const only = process.argv[2], str = JSON.stringify, shots = process.env.SHOTS
await withEdge(async (p) => {
  seen = p.errors
  const there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms), away = (s, ms) => until(p, `!document.querySelector(${str(s)})`, 'not: ' + s, ms), has = (t, ms) => until(p, `document.body.innerText.includes(${str(t)})`, t, ms)
  const mouse = (type, x, y, more = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' && !more.buttons ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1, ...more })
  const mid = async (s, i = 0, fx = 0.5) => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].at(${i}); if (!e) throw new Error('Not there: ' + ${str(s)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width * ${fx}, r.y + r.height / 2] })()`)
  const click = async (s, i = 0) => { const [x, y] = await mid(s, i); await mouse('mouseMoved', x, y); await mouse('mousePressed', x, y); await mouse('mouseReleased', x, y); await wait(80) }
  const press = async (t, s = '.menu') => { const q = `[...document.querySelectorAll(${str(s)})].flatMap((e) => [...e.querySelectorAll('button')]).find((b) => b.offsetParent && b.innerText.trim().startsWith(${str(t)}))`; await until(p, `!!${q}`, `the button ${t}`); await p.run(`${q}.click()`); await wait(80) }
  const open = async (q, [w, h] = [1440, 900], scheme = 'dark') => { await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await p.size(w, h); await p.open(q); await there('.app > main'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'all parts', 20_000); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }) }
  const task = (t) => `.nav.task[title^=${str(t)}]`, toTask = async (t) => { await p.run(`document.querySelector(${str(task(t))}).click()`); await there('.box textarea'); await until(p, `document.querySelector('.title h1')?.innerText.startsWith(${str(t)}) || [...document.querySelectorAll('.col.on h1')].some((x) => x.innerText.startsWith(${str(t)}))`, t) }
  const menuOf = async (s, i = 0) => { const [x, y] = await mid(s, i); await mouse('mouseMoved', x, y); await mouse('mousePressed', x, y, { button: 'right' }); await mouse('mouseReleased', x, y, { button: 'right' }); await there('.menu') }
  const titles = () => p.run(`[...document.querySelectorAll('.col .title h1')].map((x) => x.innerText.slice(0, 10))`), on = () => p.run(`document.querySelector('.col.on h1')?.innerText.slice(0, 10) ?? null`)
  const idOf = (t) => p.run(`document.querySelector(${str(task(t))}).dataset.key`), asked = (d) => p.run(`window.asked.filter((x) => x.do === ${str(d)})`)
  /// Drags from the middle of `s` to a place, in steps, and leaves the button down.
  const drag = async (s, to, i = 0) => { const [x, y] = await mid(s, i); await mouse('mouseMoved', x, y); await mouse('mousePressed', x, y); await wait(60); for (let n = 1; n <= 8; n++) { await mouse('mouseMoved', x + ((to[0] - x) * n) / 8, y + ((to[1] - y) * n) / 8, { buttons: 1 }); await wait(25) } return to }
  const drop = async ([x, y]) => { await mouse('mouseReleased', x, y); await wait(120) }
  const shot = async (name) => { if (shots) { await wait(600); writeFileSync(join(shots, name + '.png'), Buffer.from((await p.cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64')) } }
  const part = async (name, f) => { if (only && only !== name) return; const t = Date.now(); await f(); assert.deepEqual(p.errors, [], name); console.log(`${name}: good, ${Math.round((Date.now() - t) / 100) / 10} s`) }
  // Four tasks of the recording, by how their titles begin.
  let A, B, C
  const names = async () => { [A, B, C] = await p.run(`[...document.querySelectorAll('.nav.task')].map((x) => x.title).filter((t, i, l) => l.indexOf(t) === i && savrionDemo.state(t) !== 'ready').slice(0, 3)`) }

  await part('beside', async () => {
    await open('?full&still'); await names(); await toTask(A)
    await menuOf(task(B)); await press('Open beside'); await there('.col.on'); assert.deepEqual(await titles(), [A, B].map((t) => t.slice(0, 10))); assert.equal(await on(), B.slice(0, 10))
    // What you type goes to the one that is on, and each box keeps its own words.
    await p.type('for the second'); await click('.col:not(.on) textarea'); assert.equal(await on(), A.slice(0, 10)); await p.type('for the first')
    assert.deepEqual(await p.run(`[...document.querySelectorAll('.col textarea')].map((x) => x.value)`), ['for the first', 'for the second'])
    // Enter sends only from there.
    await p.run(`window.said.length = 0`); await p.key('Enter'); await wait(300); const sent = await p.run(`window.said.filter((r) => /^task\\.(send|answer|solve)/.test(r.cmd))`); assert.ok(sent.length <= 1); for (const s of sent) assert.equal(s.args.task, await idOf(A))
    // A click in the sidebar goes to a chat that is there already, and another one takes the place of the one you work in.
    await toTask(B); assert.equal((await titles()).length, 2); assert.equal(await on(), B.slice(0, 10)); await toTask(C); assert.deepEqual(await titles(), [A, C].map((t) => t.slice(0, 10)))
    // Ctrl W closes this side, and what was typed stays with its chat.
    await p.key('w', { ctrl: true }); await away('.col'); await until(p, `document.querySelector('.title h1').innerText.startsWith(${str(A)})`, 'the first chat'); await toTask(B); assert.equal(await p.run(`document.querySelector('.box textarea').value`), 'for the second')
  })
  await part('keys', async () => {
    await open('?full&still'); await names(); await toTask(A); await menuOf(task(B)); await press('Open beside'); await there('.col.on')
    // The changes lie over their own chat.
    await p.key('b', { ctrl: true, alt: true }); await there('.col.on .panel.over'); const [l, r] = await p.run(`[...document.querySelectorAll('.col.on, .col.on .panel')].map((e) => Math.round(e.getBoundingClientRect().left))`); assert.ok(r >= l, 'the panel stays in its own chat'); assert.equal(await p.run(`document.querySelectorAll('.panel').length`), 1)
    await p.key('w', { ctrl: true }); await away('.panel'); assert.equal((await titles()).length, 2)
    await p.key('F2'); await there('.col.on .rename'); assert.equal(await p.run(`document.querySelectorAll('.rename').length`), 1); await p.key('Escape'); await away('.rename')
    await p.key('f', { ctrl: true }); await there('.col.on .finder'); assert.equal(await p.run(`document.querySelectorAll('.finder').length`), 1); await p.key('Escape'); await away('.finder')
    // After a look at another screen they stand there again. Too small a window shows only the one you work in, and then both come back.
    await p.key(',', { ctrl: true }); await there('.set-page'); await p.key('Escape'); await until(p, `document.querySelectorAll('.col').length === 2`, 'both again')
    await p.size(1000, 700); await away('.col'); await p.size(1440, 900); await until(p, `document.querySelectorAll('.col').length === 2`, 'both again')
  })
  await part('drag', async () => {
    await open('?full&still'); await names(); await toTask(A); const main = await p.run(`(() => { const r = document.querySelector('.app > main').getBoundingClientRect(); return [r.left, r.top, r.width, r.height] })()`), at = (f) => [main[0] + main[2] * f, main[1] + main[3] / 2]
    // Esc leaves everything as it was, and letting go of a click is still a click.
    await drag(task(B), at(0.2)); await there('.dc-to'); assert.equal(await p.run(`document.querySelector('.dc-to').innerText`), 'Open beside'); assert.ok(await p.run(`document.querySelector('.dc-to').offsetWidth < ${main[2] * 0.55}`), 'only that half lights up'); await shot('drag-dark')
    await p.key('Escape'); await away('.dc-held')
    // Keep the button down after Escape. The release used to become a click after 50 ms.
    await wait(150); await drop(at(0.2)); assert.equal(await p.run(`document.querySelectorAll('.col').length`), 0)
    assert.equal(await p.run(() => document.querySelector('.title h1').innerText), A, 'a late release must not open the cancelled chat')
    await click(task(B)); assert.equal(await p.run(() => document.querySelector('.title h1').innerText), B, 'a fresh click still opens it')
    await toTask(A)
    await drop(await drag(task(B), at(0.2))); await there('.col.on'); assert.deepEqual(await titles(), [B, A].map((t) => t.slice(0, 10))); await away('.dc-to')
    // A cancelled touch has no trailing click. Leave no overlay and take the next real click.
    const [tx, ty] = await mid('.col .title h1'), [dx, dy] = at(0.9)
    const touch = (type, x, y) => p.cdp('Input.dispatchTouchEvent', { type, touchPoints: x === undefined ? [] : [{ x, y, id: 1 }] })
    await p.cdp('Emulation.setTouchEmulationEnabled', { enabled: true })
    await touch('touchStart', tx, ty); await touch('touchMove', tx + 25, ty); await touch('touchMove', dx, dy); await there('.dc-to')
    await touch('touchCancel'); await away('.dc-held,.dc-to,.dc-on')
    await p.cdp('Emulation.setTouchEmulationEnabled', { enabled: false })
    assert.deepEqual(await titles(), [B, A].map((t) => t.slice(0, 10)))
    await click(task(A)); assert.equal(await on(), A.slice(0, 10))
    // By its title to the other side.
    await drop(await drag('.col .title h1', at(0.9))); assert.deepEqual(await titles(), [A, B].map((t) => t.slice(0, 10)))
    // No room for a third one, so it takes the place of the chat under it.
    await drag(task(C), at(0.2)); assert.equal(await p.run(`document.querySelector('.dc-to').innerText`), 'In the place of this chat'); await drop(at(0.2)); assert.deepEqual(await titles(), [C, B].map((t) => t.slice(0, 10)))
    // A file goes to the chat it's held over, also when you worked in the other one.
    for (const [x, t] of [[0.2, C], [0.9, B], [0.2, C]]) { const [a, b] = at(x); await p.run(`window.holdFiles(${a}, ${b})`); await until(p, `document.querySelector('.col.on h1')?.innerText.slice(0, 10) === ${str(t.slice(0, 10))}`, 'the chat under the file'); assert.equal(await p.run(`document.querySelectorAll('.box.over, .box .over').length`) <= 1, true) }
    await p.run(`window.dropFiles(['C:\\\\Users\\\\sam\\\\Pictures\\\\held.png'])`); await there('.col.on .box .chip'); assert.equal(await p.run(`document.querySelectorAll('.col:not(.on) .box .chip').length`), 0)
    // Out of the window: one of its own, where the mouse is.
    await p.run(`window.asked.length = 0`); const id = await idOf(C); await drop(await drag(task(C), [400, -30])); assert.deepEqual(await asked('open'), [{ do: 'open', task: id, mouse: true }]); await away('.col'); assert.equal(await p.run(`document.querySelector('.title h1').innerText`), B)
    // Wide enough for three.
    await p.size(1920, 1000); await menuOf(task(A)); await press('Open beside'); await wait(100); const [D] = await p.run(`[...document.querySelectorAll('.nav.task')].map((x) => x.title).filter((t) => ![${[0, 1, 2].map((i) => str([A, B, C][i])).join()}].includes(t))`); await menuOf(task(D)); await press('Open beside'); assert.equal((await titles()).length, 3)
    assert.ok(await p.run(`[...document.querySelectorAll('.col')].every((e) => e.offsetWidth >= 476)`))
  })
  await part('own', async () => {
    await open('?full&still'); await names(); await toTask(B); await toTask(A); const id = await idOf(A); await p.type('not sent yet'); await p.run(`window.asked.length = 0`)
    await p.key('n', { ctrl: true, shift: true }); await until(p, `document.querySelector('.title h1')?.innerText === ${str(B)}`, 'the chat from before'); assert.deepEqual(await asked('open'), [{ do: 'open', task: id, mouse: false }])
    assert.equal(await p.run(`JSON.parse(localStorage.getItem('draft:${id}'))`), 'not sent yet'); await there(task(A) + ' [aria-label="In its own window"]')
    // Opening it again only brings its window forward.
    await p.run(`document.querySelector(${str(task(A))}).click()`); await wait(150); assert.equal((await asked('go'))[0].task, id); assert.equal(await p.run(`document.querySelector('.title h1').innerText`), B)
    // A message that wasn't read comes back in that window, not here.
    await p.run(`window.unsent(${str(A)}, 'come back')`); await wait(200); assert.equal(await p.run(`JSON.parse(localStorage.getItem('draft:${id}'))`), 'not sent yet')
    // Back, with what was typed there.
    await p.run(`window.fromWindow({ is: 'list', all: [] }); window.fromWindow({ is: 'left', task: ${str(id)}, draft: { ['draft:${id}']: JSON.stringify('typed over there') }, then: 'open' })`); await until(p, `document.querySelector('.title h1').innerText === ${str(A)}`, 'back'); assert.equal(await p.run(`document.querySelector('.box textarea').value`), 'typed over there')
    // Next to the main chat. The desktop says its list once more when it has the window, and what comes back must come after that.
    await p.run(`window.asked.length = 0`); await p.key('n', { ctrl: true, shift: true }); await until(p, `document.querySelector('.title h1').innerText === ${str(B)} && window.asked.some((w) => w.do === 'open')`, 'the chat from before'); await p.run(`window.fromWindow({ is: 'list', all: [] }); window.fromWindow({ is: 'left', task: ${str(id)}, draft: null, then: 'beside' })`); await until(p, `document.querySelectorAll('.col').length === 2`, 'next to each other')
  })
  await part('chat', async () => {
    await open('?full&still'); await names(); const id = await idOf(A), other = await idOf(B)
    await open(`?full&still&chat=${id}`, [900, 780]); await until(p, `document.querySelector('.title h1').innerText === ${str(A)}`, 'its chat'); assert.equal(await p.run(`!!document.querySelector('.side, .show-side')`), false); await until(p, `document.title === ${str(A + ' - Savrion')}`, 'its name in the taskbar')
    await click('[aria-label="More for this task"]'); await there('.menu'); assert.deepEqual(await p.run(`[...document.querySelectorAll('.menu .mi b')].map((x) => x.innerText)`), ['Back to the main window', 'Put beside the main chat', 'Stay on top', 'Make narrow', 'Next that needs you', 'This task…', 'Close window'])
    await press('Stay on top'); assert.deepEqual(await asked('top'), [{ do: 'top', on: true }]); await click('[aria-label="More for this task"]'); await press('Make narrow'); await click('[aria-label="More for this task"]'); await press('Make wide'); assert.deepEqual((await asked('narrow')).map((x) => x.on), [true, false])
    await click('[aria-label="More for this task"]'); await press('This task'); await there('.menu[aria-label="This task"]'); assert.equal(await p.run(`/own window|Open in(?! )/.test(document.querySelector('.menu').innerText)`), false); await p.key('Escape')
    // Everything else opens in another window.
    await p.run(`window.asked.length = 0`); await p.key('n', { ctrl: true }); await p.key('k', { ctrl: true }); await p.key(',', { ctrl: true }); await p.key('b', { ctrl: true }); await p.key('j', { ctrl: true }); await wait(150)
    const g = await asked('go'); assert.deepEqual(g[0], { do: 'go', task: null, go: { view: { at: 'new' } } }); assert.deepEqual(g[1], { do: 'go', task: null, go: { search: true } }); assert.equal(g[2].go.view.at, 'settings'); assert.notEqual(g[3].task, id); assert.equal(g.length, 4); assert.equal(await p.run(`document.querySelector('.title h1').innerText`), A)
    // It asks for what isn't sent before it closes.
    await click('.box textarea'); await p.type('half a thought'); await p.run(`window.fromWindow({ is: 'close' })`); await wait(100); const d = (await asked('done'))[0].draft; assert.equal(JSON.parse(d[`draft:${id}`]), 'half a thought'); assert.ok(Object.keys(d).every((k) => k.startsWith('draft:' + id)))
    // The panel lies over the chat, Ctrl W closes it first and then the window.
    await p.key('b', { ctrl: true, alt: true }); await there('.panel.over'); await p.key('w', { ctrl: true }); await away('.panel'); assert.equal((await asked('leave')).length, 0); await p.key('w', { ctrl: true }); await wait(150); assert.deepEqual(await asked('leave'), [{ do: 'leave', then: 'nothing' }]); await p.key('n', { ctrl: true, shift: true }); await wait(100); assert.deepEqual((await asked('leave'))[1], { do: 'leave', then: 'open' })
    assert.equal(await p.run(`localStorage.getItem('view')`), null); void other
  })
  if (shots) await part('shots', async () => {
    for (const [look, scheme] of [['dark', 'dark'], ['light', 'light']]) {
      for (const w of [1440, 1920]) { await open('?full&still', [w, 900], scheme); await names(); await toTask(A); for (const t of w > 1500 ? [B, C] : [B]) { await menuOf(task(t)); await press('Open beside') } await shot(`beside-${look}-${w}`) }
      const id = await idOf(A); for (const [w, h] of [[1000, 780], [900, 780], [480, 700], [480, 400]]) { await open(`?full&still&chat=${id}`, [w, h], scheme); await there('.box'); await shot(`own-${look}-${w}x${h}`) }
      await click('[aria-label="More for this task"]'); await shot(`own-menu-${look}`)
    }
  })
})
console.log('Good: chats next to each other and in windows of their own')
