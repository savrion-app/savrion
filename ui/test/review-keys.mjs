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
    await click('.tray .more', 'See the message'); await there('.tray-p'); assert.match(await text('.tray-p'), /retry\.ts\s*line 19, removed[\s\S]*Why twice\?[\s\S]*One place for the key/)
    assert.doesNotMatch(await text('.tray-p'), /```|^> /m, 'the message is drawn, not shown as raw text'); assert.ok(await p.run(() => !!document.querySelector('.tray-p .codebox pre')), 'the code there in the style of code')
    await click('.tray .more', 'Show the list'); await click('.tray-c', 'retry.ts'); await wait(250)
    await p.run(() => document.activeElement?.blur()); await p.key('N', { shift: true }); await wait(200)
    await asked(); await click('.review .bar .b', 'Send back', 2); await wait(400)
    const sent = (await asked()).filter((r) => r.cmd === 'task.send'); assert.equal(sent.length, 1, 'two fast clicks send once')
    assert.match(sent[0].args.text, /retry\.ts, removed line 19[\s\S]*Why twice\?[\s\S]*One place for the key/)
    await sees('2 comments went to Claude')
  })

  await part('a comment while the agent writes', async () => {
    // It counts before Enter too, as soon as the agent writes its next words.
    await open('?full&still'); await task('Fix double charge'); await there('.review .num')
    await p.run(() => { void savrionDemo.stream('Fix double charge', 'Words that go on. '.repeat(400), 6, 30) }); await wait(500)
    await press(await nth('.review .num', 3)); await there('.review textarea'); assert.equal(await p.run(() => !!document.querySelector('.tray')), false, 'an empty comment is none')
    await p.type('Why'); await until(p, `/Why/.test(document.querySelector('.tray')?.innerText)`, 'the comment beside the code, before Enter', 5000)
    await p.type(' twice?'); await until(p, `/Why twice\\?/.test(document.querySelector('.tray')?.innerText)`, 'all of its words', 5000)
    assert.equal(await p.run(() => document.activeElement?.value), 'Why twice?', 'you go on typing'); assert.match(await text('.review .bar'), /1 comment/)
  })

  await part('comments beside', async () => {
    // Many comments: the list scrolls inside its own place, and the files and checks above keep theirs.
    await open('?full&still&site&seen', 1366, 820); await task('Fix double charge'); await there('.review .num')
    for (const [i, t] of [[3, 'One'], [6, 'Two'], [9, 'Three'], [11, 'Four'], [13, 'Five']]) { await press(await nth('.review .num', i)); await there('.review textarea'); await p.type(t); await p.key('Enter'); await wait(120) }
    await there('.review-dock .tray'); await p.run(() => document.activeElement?.blur())
    const lay = await p.run(() => { const l = document.querySelector('.review-l .scroll').getBoundingClientRect(), d = document.querySelector('.review-dock').getBoundingClientRect(), o = document.querySelector('.tray ol'); return { apart: l.bottom <= d.top + 1, files: l.height, scrolls: o.scrollHeight > o.clientHeight, run: !!document.querySelector('.review-dock .runit'), pic: !!document.querySelector('.review-dock .runit-pic') } })
    assert.ok(lay.apart && lay.files > 200 && lay.run && !lay.pic, `the files keep their room above the comments, Run it stays as a line: ${JSON.stringify(lay)}`)
    assert.ok(await p.run(() => document.querySelector('.checks') && document.querySelector('.review-l .scroll').contains(document.querySelector('.checks'))), 'the checks stay in the list')
    // A small window: the comments stand under the code, as one line that opens. 860: the sidebar of claude/sidebar gets
    // narrower with the window, so at 900 the code still has its room.
    await p.size(860, 820); await wait(400); await there('.review-dock.small .tray')
    assert.match(await text('.review-dock.small .tray'), /For Claude\s*5\s*retry\.ts:19/)
    assert.equal(await p.run(() => document.querySelector('.review-dock.small .tray ol')), null, 'folded at first')
    await click('.tray-t'); await there('.review-dock.small .tray ol'); assert.match(await text('.review-dock.small .tray ol'), /One[\s\S]*Five/)
    await click('.tray-c', 'retry.ts'); await wait(250); assert.ok(await p.run(() => !!document.querySelector('.review .dl.on, .review .comment')), 'a click shows it in the code')
  })

  await part('run it', async () => {
    await open('?full&still&site&seen'); await task('Fix double charge'); await there('.runit'); await until(p, `document.querySelector('.runit img')`, 'the picture from last time')
    assert.match(await text('.runit'), /Run it\s*localhost:5173\s*Running/)
    await click('.runit-b'); await until(p, `window.browsed.findLast((x) => x.do === 'open')?.url === 'http://localhost:5173/'`, 'the page in the browser tab')
    await open('?full&still'); await task('Fix double charge'); await there('.review .sect'); await wait(300)
    assert.equal(await p.run(() => document.querySelector('.runit')), null, 'no slot without something to run')
    assert.ok(!(await p.run(() => [...document.querySelectorAll('.review .bar .b')].some((b) => b.innerText === 'Run it'))), 'and no button')
  })

  await part('discard', async () => {
    await open('?full&still'); await task('Fix double charge'); await there('.review .sect'); await wait(300); await asked()
    // Discard is in the menu at the top of the files, out of the way of Merge.
    await click('.review [aria-label="Which changes you see, and how"]'); await click('.menu .mi', 'Discard this task'); await there('[role=dialog]'); assert.match(await text('[role=dialog]'), /Delete “Fix double charge on retry”\?[\s\S]*Changes not merged/)
    await click('[role=dialog] .b', 'Delete the task'); await until(p, `[...document.querySelectorAll('.toast .b, .toast button')].some((b) => /Undo/.test(b.innerText))`, 'Undo')
    assert.ok((await asked()).some((r) => r.cmd === 'task.delete'))
    await click('.toast .b, .toast button', 'Undo'); await wait(300); assert.ok((await asked()).some((r) => r.cmd === 'task.bring_back'), 'Undo brings it back')
  })

  await part('merge once', async () => {
    await open('?full&still'); await task('Fix double charge'); await there('.review .sect'); await wait(400); await asked()
    // A real double click: the second click counts as the second, so it doesn't land on Undo where Merge was.
    { const [x, y] = await spot('.review .bar .b', 'Merge into'); await mouse('mouseMoved', x, y, { button: 'none' }); for (const n of [1, 2]) { await mouse('mousePressed', x, y, { clickCount: n }); await mouse('mouseReleased', x, y, { clickCount: n }) } }
    await sees('Nothing is merged yet')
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
    assert.deepEqual(names.slice(0, 3), ['Read the changes', 'Merge', 'Open'], `actions of a ready row: ${names}`)
    await asked(); await click('.ov-more .b', 'Merge', 2); await until(p, `document.querySelector('[data-merge]')`, 'the merge with its 10 seconds', 8000)
    assert.equal((await asked()).filter((r) => r.cmd === 'task.merge').length, 1, 'one merge')
    await p.run(() => document.activeElement?.blur()); await p.key('z'); await wait(400)
  })

  // The engine says the task has something to look at first: files that changed after the agent was done, or no Git name.
  const withProblem = (problem) => p.run((problem) => {
    window.ready = false
    const copy = window.structuredClone
    window.structuredClone = (value, options) => {
      const reply = copy(value, options)
      if (reply.t === 'snapshot') { reply.snapshot.tasks.find((t) => t.title.startsWith('Fix double')).problem = problem; window.structuredClone = copy; window.ready = true }
      return reply
    }
    window.restart()
  }, problem)

  await part('open comment', async () => {
    const box = '.review .comment textarea'
    // One is kept, and one still stands open in its box. They go together, and the open one doesn't stay behind to go again.
    await open('?full&still'); await task('Fix double charge'); await there('.review .num')
    await press(await nth('.review .num', 3)); await there(box); await p.type('Why twice?'); await p.key('Enter'); await wait(150)
    await press(await nth('.review .num', 6)); await there(box); await p.type('One place for the key')
    // Something else is drawn, and with it the button.
    await p.run(() => { const e = document.querySelector('.review-d'); e.scrollTop = 40 }); await wait(400); await p.size(1430, 900); await wait(300)
    await asked(); await click('.review .bar .b', 'Send back 2'); await sees('2 comments went to Claude'); const sent = (await asked()).filter((r) => r.cmd === 'task.send')
    assert.equal(sent.length, 1); assert.match(sent[0].args.text, /Why twice\?[\s\S]*One place for the key/)
    await task('Fix double charge'); await until(p, () => !!document.querySelector('.review .num, .chat'), 'the task'); await wait(300)
    assert.deepEqual(await p.run(() => Object.keys(localStorage).filter((k) => k.startsWith('review:')).map((k) => JSON.parse(localStorage[k]).comments.map((c) => c.text)).flat()), [], 'nothing is left to send again')
    // A merge that is refused because files changed keeps the words that are still being typed.
    await open('?full&still&keep'); await task('Fix double charge'); await there('.review .num'); await wait(300)
    await press(await nth('.review .num', 3)); await there(box); await p.type('Half a comm')
    await withProblem({ kind: 'other', text: '1 file changed since you looked. Look at the changes again, then merge.', detail: 'payments/keys.ts' }); await until(p, 'window.ready', 'the changed files'); await sees('1 file changed since you looked'); await wait(300)
    await p.run(() => { window.old = true; location.reload() }); await until(p, () => !window.old, 'the window again'); await there('.nav.task'); if (!(await p.run(() => !!document.querySelector('.review')))) await task('Fix double charge'); await there(box)
    assert.equal(await p.run((s) => document.querySelector(s).value, box), 'Half a comm')
    // The answer comes after you left and wrote more in the same comment. The screen that is gone doesn't put its older words back.
    await open('?full&still&holdsend'); await task('Fix double charge'); await there('.review .num')
    await press(await nth('.review .num', 3)); await there(box); await p.type('Why twice?'); await p.key('Enter'); await wait(150)
    await press(await nth('.review .num', 6)); await there(box); await p.type('First words')
    // A small window and back: everything is drawn again, and with it the button.
    await p.size(800, 900); await wait(300); await p.size(1440, 900); await until(p, `[...document.querySelectorAll('.review .bar .b')].some((b) => b.innerText.startsWith('Send back 2'))`, 'both in the button'); await wait(400)
    await click('.review .bar .b', 'Send back 2'); await until(p, 'window.letGo', 'the message is on its way')
    await click('.side .nav', 'Overview'); await there('.ov-task'); await until(p, `!document.querySelector('.review')`, 'another screen'); await p.key('ArrowLeft', { alt: true }); await there(box)
    await p.run((s) => { const e = document.querySelector(s); e.focus(); e.setSelectionRange(e.value.length, e.value.length) }, box); await p.type(' and more'); await p.key('Enter'); await wait(150)
    const kept = () => p.run(() => Object.keys(localStorage).filter((k) => k.startsWith('review:')).flatMap((k) => JSON.parse(localStorage[k]).comments.map((c) => c.text)))
    assert.deepEqual(await kept(), ['Why twice?', 'First words and more'], 'both are there until the answer comes')
    await p.run(() => window.letGo()); for (let i = 0; i < 100 && (await kept()).length > 1; i++) await wait(100)
    assert.deepEqual(await kept(), ['First words and more'])
  })

  await part('overview merge waits for review', async () => {
    await open('?full&still'); await until(p, 'window.savrionDemo && document.querySelector(".nav.task")', 'the demo')
    await withProblem({ kind: 'other', text: '1 file changed since you looked. Look at the changes again, then merge.', detail: 'payments/keys.ts' }); await until(p, 'window.ready', 'the changed files')
    await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) })
    await click('.side .nav', 'Overview'); await there('.ov-task'); await wait(400)
    const row = `[...document.querySelectorAll('.ov-task')].find((x) => x.innerText.includes('Fix double charge'))`
    const [x, y] = await p.run(`(() => { const r = ${row}.getBoundingClientRect(); return [r.x + 80, r.y + r.height / 2] })()`)
    await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y, button: 'none' }); await wait(250)
    const names = await p.run(`[...${row}.querySelectorAll('.ov-more .b')].map((b) => b.innerText || b.ariaLabel)`)
    assert.ok(names.includes('Read the changes') && !names.includes('Merge'), `no Merge without reading what changed: ${names}`)
    assert.equal((await asked()).filter((r) => r.cmd === 'task.merge').length, 0)
  })

  await part('merge after the git name window', async () => {
    // Git only finds out at the merge that it has no name. Closing that window leaves Merge working.
    await open('?full&still&nameless'); await task('Fix double charge'); await there('.review .sect'); await wait(400); await asked()
    await click('.review .bar .b', 'Merge into'); await until(p, 'document.querySelector(".com-w")', 'the name window')
    await p.key('Escape'); await until(p, '!document.querySelector(".com-w")', 'closed')
    await click('.review .bar .b', 'Merge into'); await until(p, 'document.querySelector(".com-w")', 'the name window again')
    assert.equal((await asked()).filter((r) => r.cmd === 'task.merge').length, 2, 'the second press asks again')
    await p.key('Escape')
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
