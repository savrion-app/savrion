// The branches of a project, on the line under the box: with the real keys of Edge. Pictures too: SHOTS=<folder> node test/branches.mjs
import assert from 'node:assert/strict'
import { readFileSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, shots = process.env.SHOTS, only = process.argv[2], failed = []
const axe = readFileSync(createRequire(import.meta.url).resolve('axe-core/axe.min.js'), 'utf8')
await withEdge(async (p) => {
  const sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t), there = (s) => until(p, `document.querySelector(${str(s)})`, s), away = (s) => until(p, `!document.querySelector(${str(s)})`, `no ${s}`)
  const shot = async (name) => { if (shots) { await wait(450); writeFileSync(join(shots, name + '.png'), Buffer.from((await p.cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64')) } }
  const one = (sel, t) => `[...document.querySelectorAll(${str(sel)})].filter((b) => b.checkVisibility()).find((b) => (b.innerText.trim() || b.getAttribute('aria-label') || '').startsWith(${str(t)}))`
  const press = async (sel, t = '') => { await until(p, one(sel, t), `${sel} ${t}`); await p.run(`${one(sel, t)}.click()`); await wait(80) }
  const text = (s) => p.run(`document.querySelector(${str(s)})?.innerText ?? ''`)
  const rows = () => p.run(`[...document.querySelectorAll('.menu.br [role=option]')].map((x) => x.querySelector('b').innerText)`)
  const said = () => p.run(`(window.said ??= []).splice(0)`), cmds = async (c) => (await said()).filter((r) => r.cmd === c).map((r) => r.args)
  const open = async (q) => { await p.open(q); await wait(300); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }) }
  /// A new task in a project with Git.
  const start = async (q, copy) => {
    await open(q); await p.key('n', { ctrl: true }); await there('.start .box'); await press('[data-folder]'); await press('.menu .mi', 'tidepool')
    if (copy) { await press('.where .pick', 'In the folder'); await press('.menu .mi', 'In its own copy') }
    await there('[data-pick-branch]')
  }
  /// The chat of the task that works in the folder.
  const chat = async (q) => { await open(q); await press('.nav.task', 'Charge an order'); await there('.chat .box [data-pick-branch], .chat .box-u [data-pick-branch]') }
  const menu = async () => { await press('[data-pick-branch]'); await there('.menu.br [role=option]') }
  const clean = async (what) => {
    // While it or the screen around it fades in, the words have less contrast.
    await until(p, `document.getAnimations().every((a) => a.playState !== 'running' || !Number.isFinite(a.effect.getComputedTiming().endTime))`, 'the screen stands still')
    await p.run(axe)
    const bad = await p.run(`axe.run('.menu.br', { resultTypes: ['violations'] }).then((r) => r.violations.map((v) => v.id + ': ' + v.nodes[0].html.slice(0, 160)))`)
    assert.deepEqual(bad, [], what)
    assert.ok(await p.run(() => { const r = document.querySelector('.menu.br').getBoundingClientRect(); return r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight }), `${what}: inside the window`)
  }
  const part = async (name, f) => {
    if (only && only !== name) return
    await p.size(1440, 900); await p.media({ 'prefers-color-scheme': 'dark' }); p.errors.length = 0
    try { await f(); assert.deepEqual(p.errors, []); console.log(`ok   ${name}`) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 500)}\n${/branches\.mjs:\d+/.exec(e.stack ?? '')?.[0]}\n     errors: ${p.errors.join(' | ').slice(0, 400)}`); await shot(`NOT-${name}`).catch(() => {}) }
  }

  await part('begin', async () => {
    await start('?full&folder&speed=8', true)
    assert.equal(await text('[data-pick-branch]'), 'from main'); await said()
    // As it always was: without a choice nothing about a branch is sent.
    await p.type('One'); await p.key('Enter'); await there('.chat .box:not(.waits)')
    assert.equal('from' in (await cmds('task.start'))[0], false)
    await until(p, `document.querySelector('.chat .box-u')?.innerText.includes('copy of main')`, 'the line says where it began')

    await p.key('n', { ctrl: true }); await there('.start [data-pick-branch]')
    // Ctrl N gives the message box the focus a moment later. No hand opens the menu before that.
    await p.run(() => new Promise((ok) => setTimeout(ok, 50))); await menu()
    await until(p, `document.activeElement.getAttribute('aria-label') === 'Find a branch'`, 'you can type at once')
    assert.deepEqual((await rows()).slice(0, 2), ['main', 'fix/double-charge']); assert.match(await text('.menu.br'), /The usual one/)
    // Another folder has it open, and a copy can begin there all the same.
    assert.equal(await p.run(`!!document.querySelector('.menu.br [aria-disabled]')`), false)
    await clean('begin'); await shot('begin-dark')
    await press('.menu.br .mi', 'release/2.3'); await away('.menu.br'); assert.equal(await text('[data-pick-branch]'), 'from release/2.3')
    await until(p, `document.activeElement.tagName === 'TEXTAREA'`, 'you go on typing')
    assert.deepEqual(await cmds('project.branch.open'), [], 'nothing opened in the folder')
    await p.type('Two'); await p.key('Enter'); await there('.chat .box:not(.waits)')
    assert.deepEqual((await cmds('task.start'))[0].from, { name: 'release/2.3' })
    await until(p, `document.querySelector('.chat .box-u').innerText.includes('copy of release/2.3')`, 'the line says where it began')
    // Only for that one task.
    await p.key('n', { ctrl: true }); await there('.start [data-pick-branch]'); assert.equal(await text('[data-pick-branch]'), 'from main')
    // One that is only on the remote, found with the keyboard.
    await menu(); await p.type('dark'); await until(p, `document.querySelectorAll('.menu.br [role=option]').length === 1`, 'one left'); await p.key('Enter'); await away('.menu.br')
    await wait(50); await p.type('Three'); await p.key('Enter'); await there('.chat .box:not(.waits)'); assert.deepEqual((await cmds('task.start'))[0].from, { name: 'noor/dark-mode', remote: 'origin' })
  })

  await part('open', async () => {
    await start('?full&folder&speed=8'); assert.equal(await text('[data-pick-branch]'), 'main'); await menu()
    assert.match(await text('.menu.br'), /Not on this computer yet/); assert.match(await text('.menu.br'), /Open in another folder/)
    assert.equal(await p.run(`document.querySelector('.menu.br [aria-selected=true] b').innerText`), 'main'); await clean('open'); await shot('open-dark')
    // One that is open elsewhere does nothing.
    await said(); await press('.menu.br .mi', 'new-checkout'); assert.deepEqual(await cmds('project.branch.open'), []); await there('.menu.br')
    await p.key('ArrowDown'); await p.key('ArrowDown'); assert.equal(await p.run(`document.activeElement.querySelector('b')?.innerText`), 'fix/double-charge'); await p.key('Enter')
    await sees('fix/double-charge is open in tidepool'); await away('.menu.br'); assert.equal(await text('[data-pick-branch]'), 'fix/double-charge')
    assert.deepEqual(await cmds('project.branch.open').then((l) => l.map((a) => a.branch)), [{ name: 'fix/double-charge' }])
    await menu(); await p.key('Escape'); await away('.menu.br')
  })

  await part('chat', async () => {
    await chat('?full&folder&speed=8'); assert.match(await text('.chat .box-u'), /tidepool\s+main/); await menu(); await clean('chat'); await press('.menu.br .mi', 'release/2.3')
    await until(p, `document.querySelector('.chat [data-pick-branch]').innerText === 'release/2.3'`, 'the line follows')
    await until(p, `document.querySelector('.title-l, .title')?.innerText.includes('release/2.3') || document.querySelector('.branch')?.innerText.includes('release/2.3')`, 'and the title')
  })

  await part('new', async () => {
    await start('?full&folder&speed=8'); await menu(); await p.type('my new  idea'); await sees('No branch has this in its name'); await press('.menu.br .mi', 'New branch my-new-idea')
    await sees('my-new-idea is open in tidepool. 2 files you didn’t commit came along'); assert.equal((await cmds('project.branch.new'))[0].name, 'my-new-idea')
    // Or first the button.
    await menu(); await press('.menu.br .mi', 'New branch'); assert.equal(await p.run(`document.activeElement.getAttribute('aria-label')`), 'Name of the new branch'); await sees('Starts from my-new-idea. Your files stay as they are.'); await clean('new'); await shot('new-dark')
    await p.type('-x'); await p.key('Enter'); await there('.menu.br [role=alert]'); assert.match(await text('.menu.br [role=alert]'), /can't be the name of a branch/)
    await p.key('Home'); await p.run(`document.querySelector('.menu.br input').select()`); await p.type('second'); assert.equal(await p.run(`!!document.querySelector('.menu.br [role=alert]')`), false, 'the words go when you change it'); await p.key('Enter'); await sees('second is open in tidepool')
  })

  await part('refused', async () => {
    await chat('?full&folder&unsaved&speed=8'); await menu(); await press('.menu.br .mi', 'release/2.3'); await there('.menu.br [role=alert]')
    assert.match(await text('.menu.br [role=alert]'), /would write over changes[\s\S]*Commit or undo them first/); await clean('refused'); await shot('refused-dark')
    assert.equal(await text('.chat [data-pick-branch]'), 'main', 'nothing changed')
    // The way out: a task of its own, that leaves the folder alone.
    await press('.menu.br .b', 'New task from release/2.3'); await there('.start [data-pick-branch]'); assert.match(await text('.where'), /In its own copy/); assert.equal(await text('[data-pick-branch]'), 'from release/2.3')
    // The same from the box of a new task.
    await start('?full&folder&halfway&speed=8'); await menu(); await press('.menu.br .mi', 'release/2.3'); await sees('A merge is half done'); await press('.menu.br .b', 'New task from'); await until(p, `document.querySelector('[data-pick-branch]').innerText === 'from release/2.3'`, 'its own copy')
    await chat('?full&folder&heldfile&speed=8'); await menu(); await press('.menu.br .mi', 'release/2.3'); await sees('Another program holds assets/film.mp4')
  })

  await part('names', async () => {
    await start('?full&folder&oddnames&speed=8'); await menu(); const l = await rows()
    for (const n of ['-f', '--orphan=x', '🚀/raket', 'שלום/עולם', 'login[U+202E]txt.b', 'a[U+00A0]b', '<b>bold</b>']) assert.ok(l.includes(n), `${n} in ${l}`)
    await clean('names'); await shot('names-dark')
    for (const n of ['-f', '🚀/raket', 'שלום/עולם']) { await press('.menu.br .mi', n); await until(p, `document.querySelector('[data-pick-branch]').innerText === ${str(n)}`, n); await menu() }
    await press('.menu.br .mi', 'team/a-very'); await away('.menu.br'); await wait(100)
    assert.ok(await p.run(() => { const b = document.querySelector('[data-pick-branch]').getBoundingClientRect(), w = document.querySelector('.start .box').getBoundingClientRect(); return b.right <= w.right + 1 && document.documentElement.scrollWidth <= innerWidth }), 'a long name gives way')
    await shot('long-dark')
  })

  await part('many', async () => {
    await start('?full&folder&manybranches&speed=8'); await menu(); assert.ok((await rows()).length <= 80); await sees('more branches. Type a part of the name.')
    const ms = await p.run(() => { const i = document.querySelector('.menu.br input'), t = performance.now(); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, 'work-2999'); i.dispatchEvent(new Event('input', { bubbles: true })); document.body.offsetHeight; return performance.now() - t })
    await until(p, `document.querySelectorAll('.menu.br [role=option]').length === 1`, 'found'); console.log(`     3,000 branches, one key: ${Math.round(ms)} ms`); assert.ok(ms < 200)
  })

  await part('without', async () => {
    // Without Git, without a folder, and in a copy: nothing to click.
    await open('?full&folder&nogit&speed=8'); await press('.side .nav', 'New task'); await there('.start .box'); assert.equal(await p.run(`!!document.querySelector('[data-pick-branch]')`), false)
    await press('[data-folder]'); await press('.menu .mi', 'tidepool'); await there('.where'); await wait(400); assert.equal(await p.run(`!!document.querySelector('[data-pick-branch]')`), false); assert.deepEqual(await cmds('project.branches'), [], 'and it isn’t even asked')
    await press('.nav.task', 'Charge an order'); await there('.chat .box'); await wait(300); assert.equal(await p.run(`!!document.querySelector('[data-pick-branch]')`), false)
    await open('?full&folder&detached&speed=8'); await press('.nav.task', 'Charge an order'); await there('.chat [data-pick-branch]'); assert.equal(await text('.chat [data-pick-branch]'), 'No branch')
  })

  await part('looks', async () => {
    for (const [w, h] of [[1440, 900], [720, 600], [420, 640]]) {
      await p.size(w, h); await p.media({ 'prefers-color-scheme': 'light' }); await start('?full&folder&speed=8'); await menu(); await clean(`light ${w}`); await shot(`open-light-${w}`)
      if (w === 1440) { await p.key('Escape'); await away('.menu.br'); await press('.where .pick', 'In the folder'); await press('.menu .mi', 'In its own copy'); await menu(); await shot('begin-light') }
    }
    await p.size(1440, 900); await chat('?full&folder&speed=8'); await menu(); await shot('chat-light')
  })
})
if (failed.length) { console.error(`Not right: ${failed.join(', ')}`); process.exit(1) }
