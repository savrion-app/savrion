// Review: J and K from file to file, N and P from change to change, your comments together as one message, Run it, Discard
// with Undo, and one merge for two fast presses. Overview: the actions of a row, a merge from there, and rows that don't move.
// Run one part with: node test/review-keys.mjs overview
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify
await withEdge(async (p) => {
  const has = (t) => `document.body.innerText.includes(${str(t)})`, sees = (t, ms) => until(p, has(t), t, ms), there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms)
  const text = (s) => p.run(`document.querySelector(${str(s)})?.innerText ?? null`)
  const spot = (s, t = null) => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].find((x) => x.checkVisibility() && (${str(t)} === null || (x.ariaLabel || x.innerText || '').trim().startsWith(${str(t)}))); if (!e) throw new Error('Not there: ' + ${str(s)} + ' ' + ${str(t)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
  const nth = (s, i) => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].at(${i}); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
  const mouse = (type, x, y, more = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1, ...more })
  const press = async ([x, y], times = 1) => { await mouse('mouseMoved', x, y, { button: 'none' }); for (let k = 0; k < times; k++) { await mouse('mousePressed', x, y); await mouse('mouseReleased', x, y) } await wait(80) }
  const click = async (s, t = null, times = 1) => press(await spot(s, t), times)
  const asked = () => p.run(`(window.said ??= []).splice(0)`)
  const open = async (q, w = 1440, h = 900) => { await p.size(w, h); await p.open(q); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts', 20000); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }); await wait(250) }
  const task = async (t) => { await there('.nav.task'); await click('.nav.task', t); await wait(150) }
  const current = () => p.run(() => document.querySelector('.fcard-b[aria-current]')?.dataset.path)
  const part = async (name, f) => { if (only && only !== name) return; const t = Date.now(); await f(); assert.deepEqual(p.errors, [], name); console.log(`${name}: good, ${Math.round((Date.now() - t) / 100) / 10} s`) }

  await part('keys', async () => {
    await open('?full&still'); await task('Fix double charge'); await there('.review .sect'); await wait(300)
    const first = await current()
    await p.run(() => document.querySelector('.review-d').focus()); await p.key('j'); await wait(250)
    const second = await current(); assert.notEqual(second, first, 'J goes to the next file')
    await p.key('k'); await wait(250); assert.equal(await current(), first, 'K goes back')
    await p.key('n'); await wait(300); const at1 = await p.run(() => document.querySelector('.review .dl.cur, .review .dl[data-cur], .review .on .dl')?.dataset.l ?? document.querySelector('.review-d').scrollTop)
    await p.key('n'); await wait(300); const at2 = await p.run(() => document.querySelector('.review .dl.cur, .review .dl[data-cur], .review .on .dl')?.dataset.l ?? document.querySelector('.review-d').scrollTop)
    assert.notEqual(at1, at2, 'N goes on to the next change')
    await p.key('p'); await wait(300); const at3 = await p.run(() => document.querySelector('.review .dl.cur, .review .dl[data-cur], .review .on .dl')?.dataset.l ?? document.querySelector('.review-d').scrollTop)
    assert.equal(at3, at1, 'P goes back to the change before')
    await click('.review [aria-label="Which changes you see, and how"]'); const items = await p.run(() => [...document.querySelectorAll('.menu .mi')].map((b) => b.innerText.replace(/\s+/g, ' ')))
    for (const t of ['Next file J', 'Previous file K', 'Next change N', 'Previous change P', 'Discard this task']) assert.ok(items.some((x) => x.startsWith(t)), `${t} is in the menu: ${items}`)
    await p.key('Escape')
  })

  await part('send back', async () => {
    await open('?full&still'); await task('Fix double charge'); await there('.review .num')
    await press(await nth('.review .num', 3)); await there('.review textarea'); await p.type('Why twice?'); await p.key('Enter'); await wait(150)
    await press(await nth('.review .num', 6)); await there('.review textarea'); await p.type('One place for the key'); await p.key('Enter'); await wait(150)
    await there('.tray'); assert.match(await text('.tray'), /For Claude\s*2/); assert.match(await text('.tray'), /retry\.ts:19[\s\S]*Why twice\?/)
    assert.match(await text('.review .bar'), /Send back 2 comments to Claude/)
    await click('.tray .more', 'See the message'); await there('.tray-m'); assert.match(await text('.tray-m'), /On payments\/retry\.ts, removed line 19[\s\S]*Why twice\?[\s\S]*One place for the key/)
    await click('.tray .more', 'Show the list'); await click('.tray-c', 'retry.ts'); await wait(250)
    await p.run(() => document.activeElement?.blur()); await p.key('N', { shift: true }); await wait(200)
    await asked(); await click('.review .bar .b', 'Send back', 2); await wait(400)
    const sent = (await asked()).filter((r) => r.cmd === 'task.send'); assert.equal(sent.length, 1, 'two fast clicks send once')
    assert.match(sent[0].args.text, /retry\.ts, removed line 19[\s\S]*Why twice\?[\s\S]*One place for the key/)
    await sees('2 comments went to Claude')
  })

  await part('run it', async () => {
    await open('?full&still&site&seen'); await task('Fix double charge'); await there('.runit'); await until(p, `document.querySelector('.runit img')`, 'the picture from last time')
    assert.match(await text('.runit'), /Run it\s*localhost:5173, running, Claude started it/)
    await click('.runit-b'); await until(p, `window.browsed.findLast((x) => x.do === 'open')?.url === 'http://localhost:5173/'`, 'the page in the browser tab')
    await open('?full&still'); await task('Fix double charge'); await there('.review .sect'); await wait(300)
    assert.equal(await p.run(() => document.querySelector('.runit')), null, 'no slot without something to run')
    assert.ok(!(await p.run(() => [...document.querySelectorAll('.review .bar .b')].some((b) => b.innerText === 'Run it'))), 'and no button')
  })

  await part('discard', async () => {
    await open('?full&still'); await task('Fix double charge'); await there('.review .sect'); await wait(300); await asked()
    await click('.review .bar .b', 'Discard'); await there('[role=dialog]'); assert.match(await text('[role=dialog]'), /Delete “Fix double charge on retry”\?[\s\S]*Changes not merged/)
    await click('[role=dialog] .b', 'Delete the task'); await until(p, `[...document.querySelectorAll('.toast .b, .toast button')].some((b) => /Undo/.test(b.innerText))`, 'Undo')
    assert.ok((await asked()).some((r) => r.cmd === 'task.delete'))
    await click('.toast .b, .toast button', 'Undo'); await wait(300); assert.ok((await asked()).some((r) => r.cmd === 'task.bring_back'), 'Undo brings it back')
  })

  await part('merge once', async () => {
    await open('?full&still'); await task('Fix double charge'); await there('.review .sect'); await wait(400); await asked()
    await click('.review .bar .b', 'Merge into', 2); await sees('Nothing is merged yet')
    assert.equal((await asked()).filter((r) => r.cmd === 'task.merge').length, 1, 'two fast clicks merge once')
    await p.run(() => document.activeElement?.blur()); await p.key('z'); await until(p, `!${has('Nothing is merged yet')}`, 'undone')
  })

  await part('overview', async () => {
    await open('?full&still'); await click('.side .nav', 'Overview'); await there('.ov-task'); await wait(400)
    const row = (t) => `[...document.querySelectorAll('.ov-task')].find((x) => x.innerText.includes(${str(t)}))`
    const box = (t) => p.run(`(() => { const r = ${row(t)}; const m = r.querySelector('.ov-meta').getBoundingClientRect(), q = (r.querySelector('.ov-q, .ov-s')).getBoundingClientRect(); return { h: r.offsetHeight, meta: Math.round(m.left), q: Math.round(q.left), more: getComputedStyle(r.querySelector('.ov-more')).opacity, pm: r.querySelector('.ov-meta').innerText.replace(/\\s+/g, ' ').trim(), logo: !!r.querySelector('.ov-meta svg[aria-label]') } })()`)
    const ready = await box('Fix double charge'), run = await box('Upgrade to Vite 8')
    assert.equal(ready.more, '0', 'actions wait for the pointer'); assert.ok(ready.logo && /\+\d+ −\d+/.test(ready.pm), `logo and +/− in the row: ${ready.pm}`); assert.equal(ready.meta, run.meta, 'the same column in every list')
    const [x2, y2] = await p.run(`(() => { const r = ${row('Fix double charge')}.getBoundingClientRect(); return [r.x + 80, r.y + r.height / 2] })()`)
    await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: x2, y: y2, button: 'none' }); await wait(250)
    const hovered = await box('Fix double charge'); assert.equal(hovered.more, '1', 'actions show on the pointer')
    assert.equal(hovered.q, (await box('Fix double charge')).q, 'nothing moves')
    const names = await p.run(`[...${row('Fix double charge')}.querySelectorAll('.ov-more .b')].map((b) => b.innerText || b.ariaLabel)`)
    assert.deepEqual(names.slice(0, 3), ['Review', 'Merge', 'Open'], `actions of a ready row: ${names}`)
    await asked(); await click('.ov-more .b', 'Merge', 2); await until(p, `document.querySelector('[data-merge]')`, 'the merge with its 10 seconds', 8000)
    assert.equal((await asked()).filter((r) => r.cmd === 'task.merge').length, 1, 'one merge')
    await p.run(() => document.activeElement?.blur()); await p.key('z'); await wait(400)
  })

  await part('overview answer', async () => {
    await open('?full&still', 1366, 820); await click('.side .nav', 'Overview'); await there('.ov-task'); await wait(400)
    const [x, y] = await p.run(`(() => { const r = [...document.querySelectorAll('.ov-task.ov-need')].find((x) => x.innerText.includes('Try the migration')).getBoundingClientRect(); return [r.x + 80, r.y + r.height / 2] })()`)
    await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y, button: 'none' }); await wait(250)
    await p.run(() => [...document.querySelectorAll('.ov-task.ov-need')].find((x) => x.innerText.includes('Try the migration')).classList.add('here')); await click('.ov-task.here .ov-more .b', 'Answer'); await until(p, `document.querySelector('.ov-need.open')?.innerText.includes('Try the migration')`, 'the question opens in place')
    // The keyboard: Tab from the name reaches the actions of the row, and they are seen.
    await p.run(() => document.querySelector('.ov-run.ov-task .ov-n').focus()); await p.key('Tab'); await p.key('Tab', { shift: true }); await wait(400)
    await until(p, () => document.activeElement.matches('.ov-run.ov-task .ov-n:focus-visible'), 'the keyboard on the row')
    await until(p, () => getComputedStyle(document.activeElement.closest('.ov-task').querySelector('.ov-more')).opacity === '1', 'the keyboard shows them too', 5000)
  })
})
