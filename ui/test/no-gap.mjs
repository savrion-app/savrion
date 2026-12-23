// The message box, its buttons, the sidebar and the bar of the window never go away for a moment: not from Enter on a first
// message until the first word of the answer, and not when you go to another chat while an answer comes. Every frame is looked
// at. Longer than 100 ms is a fault, with a picture of that moment in the folder GAPS (or in the temporary folder).
// `npm run demo` first. A part of a name behind it runs only that.
import assert from 'node:assert/strict'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'
import { gaps, said } from './gaps.mjs'

const only = process.argv[2], folder = process.env.GAPS || join(tmpdir(), 'savrion-gaps'), failed = []

async function drive(p) {
  const { begin, end } = gaps(p, folder)
  const test = async (name, f) => {
    if (only && !name.includes(only)) return
    p.errors.length = 0; await p.size(1440, 900)
    try {
      await f(name); assert.deepEqual(p.errors, []); const r = await end(name)
      assert.equal(r.long.length, 0, said(r))
      console.log(`ok   ${name}: ${r.frames} frames in ${r.ms} ms, the longest something was away is ${r.most} ms`)
    } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message}`) } finally { p.slow() }
  }
  const box = `document.querySelector('.start:not(.leaving) .box textarea')`
  /// New task, with this folder, and the words in the box.
  const fresh = async (q, place) => {
    await p.open(q); await until(p, `document.querySelector('.box textarea, .side > .nav')`, 'the window')
    if (!(await p.run(`!!${box}`))) { await p.run(() => document.querySelector('.side > .nav').click()); await until(p, box, 'New task') }
    if (place) {
      const is = `document.querySelector('[aria-label="Folder: ${place}"]')`
      if (!(await p.run(`!!${is}`))) {
        await p.run(() => document.querySelector('[aria-label^="Folder:"]').click()); await until(p, `document.querySelector('.menu .mi')`, 'the folders')
        await p.run((w) => [...document.querySelectorAll('.menu .mi')].find((b) => b.innerText.trim().startsWith(w)).click(), place); await until(p, is, `the folder ${place}`)
      }
    }
    await p.run(`${box}.focus()`); await p.type('Make the payment safe to try again')
    await until(p, `${box}.value.startsWith('Make') && !document.querySelector('.menu')`, 'the words')
  }
  const firstWord = () => until(p, `[...document.querySelectorAll('[data-chat] .say')].some((e) => e.innerText.trim())`, 'the first word of the answer', 60_000)

  for (const [place, name] of [['tidepool', 'a first message in a project'], ['No folder', 'a first message without a folder']]) await test(`${name}, and the engine is slow`, async () => {
    await fresh('?full&slowstart', place); await begin(); await p.key('Enter'); await firstWord(); await wait(500)
  })
  await test('a first message on a new computer, and the disk is slow', async () => {
    // The files of a chat come 2 seconds after Enter. Nothing reads them before that.
    await p.cdp('Network.enable'); await p.cdp('Network.setCacheDisabled', { cacheDisabled: true })
    const { identifier } = await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: 'window.requestIdleCallback = () => 1' })
    try {
      p.slow(/[\\/]task-title-[\w-]+\.js$/); await fresh('?empty'); await begin(); await p.key('Enter')
      for (let i = 0; i < 400 && !p.held(); i++) await wait(25)
      assert.ok(p.held(), 'a file of the chat is held back'); await wait(2000); p.slow(); await firstWord(); await wait(500)
    } finally { await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier }); await p.cdp('Network.setCacheDisabled', { cacheDisabled: false }) }
  })

  const chat = async (t) => {
    await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t)
    await until(p, `document.querySelector('h1')?.title.startsWith(${JSON.stringify(t)}) && document.querySelector('.chat .box textarea')`, `the chat “${t}”`)
  }
  const writes = 'Where do we round', others = ['Upgrade to Vite 8', 'Old price table']
  await test('going to another chat while an answer comes', async () => {
    await p.open('?full'); await until(p, `document.querySelector('.nav.task')`, 'the chats'); await chat(writes); await begin()
    await p.run((t) => { window.wrote = false; void savrionDemo.stream(t, 'Every price is rounded once, to whole cents, right before it is saved. '.repeat(50), 6, 16).then(() => { window.wrote = true }) }, writes)
    let n = 0; for (let i = 0; i < 4; i++) for (const t of others) { await wait(300); await chat(t); await wait(300); await chat(writes); if (!(await p.run(() => window.wrote))) n++ }
    assert.ok(n >= 2, `the answer was still coming after ${n} visits`); await until(p, () => window.wrote, 'the end of the answer', 60_000); await wait(300)
  })

  // This test can be red: what is hidden for 300 ms is found, and only that.
  for (const [what, css, those] of [['the message box', '.box', /of the box$|^the message box$/], ['the sidebar', 'aside[aria-label=Tasks]', /sidebar$/]]) {
    const name = `${what} hidden on purpose`; if (only && !name.includes(only)) continue
    try {
      await p.size(1440, 900); await p.open('?full&still'); await until(p, `document.querySelector('.nav.task')`, 'the chats'); await chat(writes); await wait(300); await begin()
      await p.run((css) => new Promise((r) => { const e = document.querySelector(css); e.style.visibility = 'hidden'; setTimeout(() => { e.style.visibility = ''; r(1) }, 300) }), css); await wait(200)
      const r = await end(name); assert.ok(r.long.length, 'it was not found')
      assert.deepEqual(r.long.filter((x) => !those.test(x.what)), [], 'and nothing else'); assert.ok(r.long.every((x) => x.ms >= 250), JSON.stringify(r.long)); assert.equal(r.pictures.length, 1, 'one picture of one moment')
      console.log(`ok   ${name} is found: ${r.long.map((x) => `${x.what} ${x.ms} ms`).join(', ')}. ${r.pictures[0]}`)
    } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message}`) }
  }
}

await withEdge(async (p) => { await p.media({ 'prefers-reduced-motion': 'no-preference' }); await drive(p) })
if (failed.length) { console.log(`${failed.length} went wrong`); process.exit(1) }
