// Going back to a message, bringing the newer part back, a new chat from a message, and another agent or a pause at a limit, with the
// real mouse and the real keys of Edge. The recording answers; `window.said` has what the window asked the engine.
// Run one part with: node test/back.mjs hand      Pictures too: SHOTS=<folder> node test/back.mjs shots
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify, shots = process.env.SHOTS
await withEdge(async (p) => {
  const has = (t) => `document.body.innerText.includes(${str(t)})`, sees = (t, ms) => until(p, has(t), t, ms), gone = (t, ms) => until(p, `!${has(t)}`, 'not: ' + t, ms), there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms)
  const text = (s, i = 0) => p.run(`[...document.querySelectorAll(${str(s)})].at(${i})?.innerText.replace(/\\s+/g, ' ').trim() ?? null`)
  const click = async (s, i = 0) => {
    const [x, y] = await p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].at(${i}); if (!e) throw new Error('Not there: ' + ${str(s)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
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

  const T = 'Fix double', box = () => p.run(`document.querySelector('.box textarea').value`), hover = (s) => p.run(`document.querySelector(${str(s)}).scrollIntoView({ block: 'center' })`)
  const back = async () => { await hover('.r-me .bubble'); await wait(200); await click('.me [aria-label^="Go back to this message"]'); await there('.goback .go-c') }
  const menuOf = async (t, i = 0) => { await p.run(`(() => { const e = [...document.querySelectorAll(${str(t)})].at(${i}), r = e.getBoundingClientRect(); e.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 12, clientY: r.y + 8 })) })()`); await there('.menu'); await wait(250) }
  await part('back', async () => {
    await open('?full&still'); await toTask(T); const before = await p.run(`document.querySelectorAll('.r-say').length`), words = await text('.bubble')
    await back(); assert.match(await text('.go-o.on'), /^The chat and the files \d+ files go back/); assert.match(await text('.go-n'), /messages? leaves? the chat, with the answers\. You can bring all of it back/); assert.deepEqual(await asked('task.back'), [], 'nothing happens before you say so')
    await p.key('Escape'); await until(p, `!document.querySelector('.goback')`, 'closed')
    await back(); await press('Stop and go back', '.goback').catch(() => press('Go back', '.goback')); await until(p, `!document.querySelector('.goback')`, 'closed'); await sees('You went back')
    const r = (await asked('task.back'))[0].args; assert.ok(r.files && r.seen.length); assert.equal((await box()).replace(/\s+/g, ' ').trim(), words); assert.equal(await p.run(`document.querySelectorAll('.r-say').length`), 0)
    await press('Bring the newer part back', '.chat'); await sees('The newer part is back'); await until(p, `document.querySelectorAll('.r-say').length === ${before}`, 'the answers'); await gone('Bring the newer part back')
  })
  await part('odd', async () => {
    await open('?full&still&backodd'); await toTask(T); await back(); await sees('can’t forget a part of its own chat'); await sees('Another program has it open'); await sees('leave it out')
    const n = +(await text('.go-o.on small')).match(/\d+/)[0]; await click('.goback .com-l input'); assert.match(await text('.go-o.on small'), new RegExp(`^${n - 1} file`))
    await click('.go-o', 1); assert.equal(await p.run(`!!document.querySelector('.goback .com-l')`), false); await p.key('ArrowUp'); await there('.goback .com-l')
    await p.run(`document.querySelector('.goback .acts .pri').click()`); await until(p, `!document.querySelector('.goback')`, 'closed'); const r = (await asked('task.back'))[0].args; assert.equal(r.leave.length, 1); assert.ok(r.seen.includes(r.leave[0]))
  })
  await part('kept', async () => {
    await open('?full&still'); await toTask(T); await back(); await click('.go-o', 1); await p.run(`document.querySelector('.goback .acts .pri').click()`); await sees('You went back')
    await menuOf('.r-line .info', -1); await press('Earlier versions of this chat', '.menu'); await there('.go-k li'); assert.match(await text('.go-k li'), /without files, just now/); await press('Bring back', '.go-k'); await until(p, `!document.querySelector('.goback')`, 'closed'); await sees('The newer part is back')
  })
  await part('branch', async () => {
    await open('?full&still'); await toTask(T); const title = await text('.title h1, .title b, .title'), words = await text('.bubble')
    await menuOf('.bubble'); await press('New chat from here', '.menu'); await sees('Goes on from'); await sees('with the files from that moment'); assert.equal((await box()).replace(/\s+/g, ' ').trim(), words)
    await press('Open the old chat', '.chat'); await until(p, `document.querySelectorAll('.r-say').length > 0`, 'the old chat'); assert.equal(await text('.title h1, .title b, .title'), title)
  })
  await part('hand', async () => {
    await open('?full&still'); await toTask(T); await p.key('k', { ctrl: true }); await there('.find-w input, [role=dialog] input'); await wait(200); await p.type('Hand over'); await wait(300); await p.key('Enter'); await there('.go-h textarea')
    assert.match(await p.run(`document.querySelector('.go-h textarea').value`), /in their own words/); await click('.go-h textarea'); await p.key('End', { ctrl: true }); await p.type('Use tabs.'); await sees('Use the first version')
    await p.run(`document.querySelector('.hand .acts .pri').click()`); await until(p, `!document.querySelector('.goback')`, 'closed'); const r = (await asked('task.move'))[0].args; assert.match(r.handover, /Use tabs\./); assert.equal(r.agent, 'codex'); await sees('Moved from Claude to')
  })
  // The model menu of a running chat: its own agent first, then the others on this computer. One of those gets the chat, in the same window.
  await part('menu', async () => {
    const openMenu = async () => { await click('.box [data-shot=pick]'); await there('.menu.pk .pk-g'); await wait(200) }
    await open('?full&still'); await toTask(T); await click('.box textarea'); await p.type('And keep this draft'); await openMenu()
    const groups = await p.run(`[...document.querySelectorAll('.pk-g')].map((g) => [g.dataset.agent, /Takes over this chat/.test(g.innerText)])`)
    assert.deepEqual(groups[0], ['claude', false]); assert.ok(groups.length > 1 && groups.slice(1).every(([a, says]) => a !== 'fake' && a !== 'claude')); assert.ok(groups.find(([a]) => a === 'codex')[1], 'it says so')
    const name = await p.run(`(() => { const b = document.querySelector('.pk-g[data-agent=codex] [role=option]'); b.scrollIntoView({ block: 'center' }); return b.innerText.trim() })()`)
    await click('.pk-g[data-agent=codex] [role=option]'); await there('.hand .go-h textarea'); assert.equal(await p.run(`!!document.querySelector('.menu.pk')`), false, 'the menu is gone')
    assert.deepEqual(await asked('task.move'), [], 'nothing moves before you say so'); assert.ok((await text('.hand .go-to')).includes(name), 'with the model you chose'); await p.key('Escape'); await until(p, `!document.querySelector('.goback')`, 'closed'); assert.equal(await box(), 'And keep this draft')
    await openMenu(); await click('.pk-g[data-agent=codex] [role=option]'); await there('.hand .go-h textarea'); await click('.hand .acts .pri'); await until(p, `!document.querySelector('.goback')`, 'closed')
    const r = (await asked('task.move'))[0].args; assert.equal(r.agent, 'codex'); assert.ok(r.model); await sees('Moved from Claude to'); assert.equal(await box(), 'And keep this draft', 'the draft stays')
    // One that works: the same rule as from the menu of the chat.
    await open('?full&still'); await toTask('Upgrade to Vite'); await openMenu(); await click('.pk-g:not([data-agent=claude]) [role=option]'); await there('.hand .go-h textarea'); await sees('stops first, and'); assert.equal(await text('.hand .acts .pri'), 'Stop and hand over')
  })
  await part('limit', async () => {
    await open('?full&still'); await toTask(T); await p.run(`window.failed(${str(T)}, { kind: 'plan_limit', text: 'Your Claude plan is used up', detail: null })`); await sees('Go on when it starts again'); await wait(500)
    await press('Go on when it starts again', '.halt-r'); await sees('goes on by itself at'); await wait(300); await press('Don’t go on by itself', '.halt-r'); await sees('Go on when it starts again'); await wait(300); assert.deepEqual((await asked('task.goes_on')).map((r) => r.args.on), [true, false])
    await press('Hand over', '.halt-r'); await there('.go-h textarea'); await sees('goes on right away')
  })
  if (shots && (!only || only === 'shots')) for (const scheme of ['dark', 'light']) for (const [w, h] of [[1440, 900], [1000, 700], [480, 720]]) {
    const at = `${w}-${scheme}`
    await open('?full&still', [w, h], scheme); await toTask(T); await back(); await wait(300); await shot(`back-${at}`)
    await p.run(`document.querySelector('.goback .acts .pri').click()`); await sees('You went back'); await wait(400); await shot(`went-${at}`)
    await menuOf('.r-line .info', -1); await shot(`menu-${at}`); await press('Earlier versions of this chat', '.menu'); await there('.go-k li'); await shot(`kept-${at}`); await p.key('Escape')
    await open('?full&still&backodd', [w, h], scheme); await toTask(T); await back(); await shot(`odd-${at}`)
    await open('?full&still', [w, h], scheme); await toTask(T); await p.run(`window.failed(${str(T)}, { kind: 'plan_limit', text: 'Your Claude plan is used up', detail: null })`); await sees('Go on when it starts again'); await wait(400); await press('Go on when it starts again', '.halt-r'); await sees('goes on by itself at'); await shot(`limit-${at}`); await press('Hand over', '.halt-r'); await there('.go-h textarea'); await shot(`hand-${at}`)
  }
})
