// The message box, its buttons, the sidebar and the bar of the window never go away for a moment: not from Enter on a first
// message until the first word of the answer, and not when you go to another chat while an answer comes. Every frame is looked
// at. Longer than 100 ms is a fault, with a picture of that moment in the folder GAPS (or in the temporary folder).
// `npm run demo` first. A part of a name behind it runs only that.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], folder = process.env.GAPS || join(tmpdir(), 'savrion-gaps'), MOST = 100, failed = []

/// In the page: what has to be there, looked at right before every frame is drawn.
function watch() {
  const seen = (e) => {
    const r = e.getBoundingClientRect(); if (r.width < 4 || r.height < 4 || r.right <= 0 || r.bottom <= 0 || r.left >= innerWidth || r.top >= innerHeight) return false
    if (getComputedStyle(e).visibility !== 'visible') return false
    let o = 1; for (let x = e; x; x = x.parentElement) { const s = getComputedStyle(x); if (s.display === 'none') return false; o *= +s.opacity } return o >= 0.1
  }
  const any = (s, full) => [...document.querySelectorAll(s)].some((e) => seen(e) && (!full || full(e))), sign = (e) => !!e.querySelector('svg, img'), words = (re) => (e) => re.test(e.textContent.trim())
  const need = {
    'the message box': () => any('.box textarea'),
    'the plus of the box': () => any('.box-r [data-plus]', sign),
    'the model button of the box': () => any('.box-r .pick', words(/\S/)),
    'the send button of the box': () => any('.box-r .send', sign),
    'New task in the sidebar': () => any('aside[aria-label=Tasks] .nav', words(/^New task/)),
    'Settings in the sidebar': () => any('aside[aria-label=Tasks] .nav', words(/^Settings/)),
    'the buttons of the window': () => any('header.title button', sign),
  }
  // At a very first start there is no chat yet.
  if (document.querySelector('.nav.task')) need['the chats in the sidebar'] = () => any('aside[aria-label=Tasks] .nav.task', words(/\S/))
  const began = performance.now(), away = {}, all = []; let on = true, frames = 0
  const back = (what, now) => { const a = away[what]; delete away[what]; all.push({ what, ms: Math.round(now - a.since), at: Math.round(a.since - began), html: a.html, root: a.root }) }
  const look = () => {
    const now = performance.now(); frames++; let html
    for (const [what, there] of Object.entries(need)) {
      if (there()) { if (away[what]) back(what, now) }
      else away[what] ??= { since: now, html: html ??= document.body.innerHTML, root: Object.fromEntries([...document.documentElement.attributes].map((x) => [x.name, x.value])) }
    }
  }
  const step = () => { if (!on) return; look(); requestAnimationFrame(step) }
  look(); window.gaps = {
    all, missing: Object.keys(away),
    end() { look(); on = false; const now = performance.now(); for (const what of Object.keys(away)) back(what, now); return { frames, ms: Math.round(now - began), all: all.map(({ what, ms, at }) => ({ what, ms, at })) } },
    /// The page as it was at that moment, for the picture. The app itself is gone after this.
    show(i) { const x = all[i]; for (const [k, v] of Object.entries(x.root)) document.documentElement.setAttribute(k, v); document.body.innerHTML = x.html },
  }
  requestAnimationFrame(step)
  return window.gaps.missing
}

async function drive(p) {
  const begin = async () => assert.deepEqual(await p.run(watch), [], 'everything is there before it begins')
  const end = async (name) => {
    const r = await p.run(() => window.gaps.end()), long = r.all.map((x, i) => ({ ...x, i })).filter((x) => x.ms > MOST), pictures = []
    assert.ok(r.frames > 10, `${name}: only ${r.frames} frames were looked at`)
    for (const x of long.filter((x, n) => long.findIndex((y) => y.at === x.at) === n)) {
      mkdirSync(folder, { recursive: true }); await p.run((i) => window.gaps.show(i), x.i); await wait(100)
      const f = join(folder, `${name.replace(/\W+/g, '-')}-${x.at}ms.png`); writeFileSync(f, await p.shot()); pictures.push(f)
    }
    return { ...r, long, pictures, most: Math.max(0, ...r.all.map((x) => x.ms)) }
  }
  const test = async (name, f) => {
    if (only && !name.includes(only)) return
    p.errors.length = 0; await p.size(1440, 900)
    try {
      await f(name); assert.deepEqual(p.errors, []); const r = await end(name)
      assert.equal(r.long.length, 0, `${r.long.map((x) => `${x.what} was away for ${x.ms} ms, ${x.at} ms after the start`).join('\n     ')}\n     ${r.pictures.join('\n     ')}`)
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
